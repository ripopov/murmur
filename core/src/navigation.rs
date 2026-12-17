//! Each encrypted account workspace owns one set of navigation targets.
//!
//! A tab is a destination, never a second transport, composer or history.
//! The existing slot store owns drafts, pending posts and viewport anchors.
use crate::{Collection, quote::safe_id};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, sync::Arc};

mod panes;
pub use panes::{Frame, Surface};
use panes::{Panes, Visit};

const HISTORY: usize = 96;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    Chat,
    Threads,
    Drafts,
    Scheduled,
    Results(Collection),
}

/// A collection remembers the chat it overlays. Returning to that collection
/// restores Escape's destination even when the previous tab was on another team.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub team: String,
    pub channel: String,
    pub root: String,
    pub title: String,
    pub page: Page,
}
impl Place {
    #[must_use]
    pub fn valid(&self) -> bool {
        let optional = |id: &str| id.is_empty() || safe_id(id);
        if !safe_id(&self.team) || !safe_id(&self.channel) || !optional(&self.root) {
            return false;
        }
        match &self.page {
            Page::Results(Collection::Pinned(id)) => id == &self.channel,
            Page::Results(Collection::Thread(id)) => safe_id(id),
            Page::Results(Collection::Search(team, _) | Collection::Files(team, _, _)) => {
                optional(team)
            }
            Page::Results(Collection::Mentions(filters)) => {
                optional(&filters.team) && filters.channels.iter().all(|id| safe_id(id))
            }
            _ => true,
        }
    }

    /// Channel and root IDs are unique within an account. A DM may occur in
    /// multiple teams. Changing the search text updates a single Search tab.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        match (&self.page, &other.page) {
            (Page::Chat, Page::Chat) => self.channel == other.channel && self.root == other.root,
            (Page::Results(a), Page::Results(b)) => match (a, b) {
                (Collection::Pinned(a), Collection::Pinned(b))
                | (Collection::Thread(a), Collection::Thread(b)) => a == b,
                _ => std::mem::discriminant(a) == std::mem::discriminant(b),
            },
            _ => self.team == other.team && self.page == other.page,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tab {
    pub place: Place,
    pub pinned: bool,
    #[serde(default)]
    independent: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Book {
    items: Vec<Tab>,
    active: usize,
    #[serde(default)]
    overlay: Option<Place>,
    #[serde(default)]
    panes: Panes,
    back: VecDeque<Visit>,
    forward: VecDeque<Visit>,
    closed: VecDeque<Tab>,
}
/// Most workspace saves only update a draft or an anchor. Share the tab
/// history until a navigation operation actually changes it.
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Tabs(Arc<Book>);

fn push<T>(queue: &mut VecDeque<T>, value: T) {
    if queue.len() >= HISTORY {
        queue.pop_front();
    }
    queue.push_back(value);
}

#[derive(Clone, Copy)]
pub enum Action {
    Select(usize),
    Cycle { previous: bool },
    Pin(usize),
    Move(usize, usize),
    Close(usize),
    CloseOthers(usize),
    CloseRight(usize),
    Reopen,
    Back,
    Forward,
}

impl Book {
    fn current(&self) -> Option<&Place> {
        self.overlay
            .as_ref()
            .or_else(|| self.items.get(self.active).map(|t| &t.place))
    }
    fn remember(&mut self) {
        if let Some(place) = self.location() {
            push(&mut self.back, place);
        }
        self.forward.clear();
    }
    fn reusable(&self) -> Option<usize> {
        let active = self.items.get(self.active)?;
        if active.pinned {
            None
        } else if active.independent {
            self.items
                .iter()
                .position(|t| !t.pinned && t.place.page == Page::Chat && t.place.root.is_empty())
        } else {
            Some(self.active)
        }
    }

    fn choose(&mut self, place: Place, append: bool) {
        self.overlay = None;
        if let Some(i) = self.items.iter().position(|t| t.place.same(&place)) {
            self.items[i].place = place;
            self.active = i;
        } else if !append && place.page != Page::Chat && !self.items.is_empty() {
            // Collections opened in place are temporary. Keep the underlying
            // chat and its pin intact while Saved, Search or Drafts is open.
            self.overlay = Some(place);
        } else if !append && let Some(i) = self.reusable() {
            self.items[i].place = place;
            self.active = i;
        } else {
            self.active = self.items.len();
            self.items.push(Tab {
                independent: place.page != Page::Chat || !place.root.is_empty(),
                place,
                pinned: false,
            });
        }
        self.adjust();
    }
    fn select(&mut self, index: usize) {
        if index < self.items.len() && (index != self.active || self.overlay.is_some()) {
            self.remember();
            self.overlay = None;
            self.active = index;
        }
    }
    fn close(&mut self, index: usize) {
        if self.items.len() <= 1 || index >= self.items.len() {
            return;
        }
        let removed = self.items.remove(index);
        push(&mut self.closed, removed);
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.items.len() - 1);
    }
    fn move_to(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return;
        }
        let tab = self.items.remove(from);
        self.items.insert(to, tab);
        if self.active == from {
            self.active = to;
        } else if from < self.active && to >= self.active {
            self.active -= 1;
        } else if from > self.active && to <= self.active {
            self.active += 1;
        }
    }
    fn step(&mut self, forward: bool) {
        let Some(current) = self.location() else {
            return;
        };
        while let Some(next) = if forward {
            self.forward.pop_back()
        } else {
            self.back.pop_back()
        } {
            if self.different(&next) && next.place.valid() {
                push(
                    if forward {
                        &mut self.back
                    } else {
                        &mut self.forward
                    },
                    current,
                );
                self.restore(next);
                return;
            }
        }
    }
    fn reopen(&mut self) {
        while let Some(tab) = self.closed.pop_back() {
            if tab.place.valid() && !self.items.iter().any(|r| r.place.same(&tab.place)) {
                self.remember();
                self.overlay = None;
                self.active = self.items.len();
                self.items.push(tab);
                return;
            }
        }
    }
    fn apply(&mut self, action: Action) {
        let len = self.items.len();
        match action {
            Action::Select(i) => self.select(i),
            Action::Cycle { previous } if len > 1 => {
                let index = if self.active >= len {
                    if previous { len - 1 } else { 0 }
                } else if previous {
                    (self.active + len - 1) % len
                } else {
                    (self.active + 1) % len
                };
                self.select(index);
            }
            Action::Pin(i) => {
                if let Some(tab) = self.items.get_mut(i) {
                    tab.pinned = !tab.pinned;
                }
            }
            Action::Move(from, to) => self.move_to(from, to),
            Action::Close(i) => self.close(i),
            Action::CloseOthers(i) | Action::CloseRight(i) if i < len => {
                for n in (0..len).rev() {
                    if n != i
                        && (n > i || matches!(action, Action::CloseOthers(_)))
                        && !self.items[n].pinned
                    {
                        self.close(n);
                    }
                }
            }
            Action::Reopen => self.reopen(),
            Action::Back => self.step(false),
            Action::Forward => self.step(true),
            _ => {}
        }
        if !matches!(
            action,
            Action::Back | Action::Forward | Action::Pin(_) | Action::Move(..)
        ) {
            self.adjust();
        }
    }
}

impl Tabs {
    #[must_use]
    pub fn items(&self) -> &[Tab] {
        &self.0.items
    }
    #[must_use]
    pub fn active(&self) -> usize {
        self.0.active
    }
    #[must_use]
    pub fn current(&self) -> Option<&Place> {
        self.0.current()
    }
    #[must_use]
    pub fn visible(&self) -> bool {
        self.0.items.len() > 1
    }
    #[must_use]
    pub fn overlay(&self) -> bool {
        self.0.overlay.is_some()
    }
    #[must_use]
    pub fn can_step(&self, forward: bool) -> bool {
        let queue = if forward {
            &self.0.forward
        } else {
            &self.0.back
        };
        self.current().is_some() && queue.iter().any(|t| self.0.different(t))
    }
    pub fn visit(&mut self, place: Place, append: bool) -> bool {
        if !place.valid() || (self.current() == Some(&place) && !(append && self.overlay())) {
            return false;
        }
        let book = Arc::make_mut(&mut self.0);
        if !book.current().is_some_and(|p| p.same(&place)) {
            book.remember();
        }
        book.choose(place, append);
        true
    }
    /// Return a destination only when the view must change. Pinning, moving
    /// and closing a background tab never re-open the active conversation.
    pub fn apply(&mut self, action: Action) -> Option<Place> {
        let prior = self.current().cloned();
        Arc::make_mut(&mut self.0).apply(action);
        self.current()
            .filter(|p| Some(*p) != prior.as_ref())
            .cloned()
    }
    pub(crate) fn retain(&mut self, keep: impl Fn(&Place) -> bool) {
        let book = Arc::make_mut(&mut self.0);
        let mut active = 0;
        for (i, t) in book.items.iter().enumerate() {
            if i >= book.active {
                break;
            }
            if keep(&t.place) {
                active += 1;
            }
        }
        if book.overlay.as_ref().is_some_and(|p| !keep(p)) {
            book.overlay = None;
        }
        book.items.retain(|t| keep(&t.place));
        book.active = active.min(book.items.len().saturating_sub(1));
        book.panes.retain(&keep);
        let valid = |v: &Visit| keep(&v.place) && v.dock.as_ref().is_none_or(&keep);
        book.back.retain(valid);
        book.forward.retain(valid);
        book.closed.retain(|t| keep(&t.place));
    }
}

#[cfg(test)]
mod tests;
