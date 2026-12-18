//! Native direct/group conversation switcher and paged people directory.
mod actions;
mod view;

use crate::{Murmur, input};
use gpui_kit::{
    Context, Entity, Focusable, ScrollStrategy, Task, UniformListScrollHandle, Window,
    component::input::{InputEvent, InputState},
};
use murmur_core::{
    Event, Item, Memberships, People,
    discover::{
        Reply,
        chats::{Chats, Entry, Intent, Target},
    },
    manage::Scope,
    transfer::Id,
};
use std::{collections::HashSet, time::Duration};

pub struct Picker {
    team: String,
    catalog: Chats,
    search: Entity<InputState>,
    timer: Option<Task<()>>,
    rows: Vec<Entry>,
    cursor: usize,
    moved: bool,
    scroll: UniformListScrollHandle,
    inspected: Option<String>,
    touched: HashSet<String>,
    pending: Option<Id>,
    issue: Option<&'static str>,
}

impl Picker {
    fn new(team: &str, me: &str, w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let search = input("Search by name, username or email", w, cx);
        cx.subscribe(&search, |v, source, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change)
                && v.chat_picker.as_ref().is_some_and(|p| source == p.search)
            {
                v.chat_changed(cx);
            }
        })
        .detach();
        search.read(cx).focus_handle(cx).focus(w, cx);
        Self {
            team: team.into(),
            catalog: Chats::new(team, me),
            search,
            timer: None,
            rows: vec![],
            cursor: 0,
            moved: false,
            scroll: UniformListScrollHandle::new(),
            inspected: None,
            touched: HashSet::new(),
            pending: None,
            issue: None,
        }
    }
    fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        self.search.read(cx).focus_handle(cx).focus(w, cx);
    }
    fn reset(&mut self) {
        self.rows.clear();
        self.cursor = 0;
        self.moved = false;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.issue = None;
        self.timer = None;
    }
    fn rebuild(&mut self, rows: &[Item], members: &Memberships, people: &People) {
        if self.timer.is_some() {
            return;
        }
        let target = self
            .rows
            .get(self.cursor)
            .filter(|_| self.moved)
            .map(|row| &row.target);
        let next = self.catalog.rows(rows, members, people);
        let old = self.cursor;
        self.cursor = target
            .and_then(|id| next.iter().position(|row| &row.target == id))
            .unwrap_or(0);
        if old != self.cursor {
            self.scroll
                .scroll_to_item(self.cursor, ScrollStrategy::Nearest);
        }
        self.rows = next;
    }
    fn intent(&self) -> Intent {
        if self.pending.is_some() || self.timer.is_some() {
            Intent::Checking
        } else {
            self.catalog.intent(self.rows.get(self.cursor))
        }
    }
}

impl Murmur {
    pub fn browse_chats(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.team.is_empty() {
            self.choose_team(w, cx);
            return;
        }
        self.save(cx);
        self.browser.panel = false;
        self.browser.popup = crate::sidebar::Popup::None;
        self.completion.clear();
        self.picker = None;
        self.notice = "";
        self.chat_picker = Some(Picker::new(&self.team, &self.me, w, cx));
        self.chat_demand(false, cx);
    }
    fn close_chats(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.chat_picker.as_mut().filter(|p| p.pending.is_none()) else {
            return;
        };
        if p.inspected.take().is_some() {
            p.focus(w, cx);
        } else {
            self.chat_picker = None;
            w.blur(cx);
            if !self.channel.is_empty() {
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
        cx.notify();
    }
    fn chat_changed(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.chat_picker.as_mut().filter(|p| p.pending.is_none()) else {
            return;
        };
        let term = p.search.read(cx).value();
        p.catalog.search(&term);
        p.reset();
        if term.trim().is_empty() {
            self.chat_demand(false, cx);
            return;
        }
        let key = p.search.entity_id();
        p.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.chat_picker
                    .as_ref()
                    .is_some_and(|p| p.search.entity_id() == key)
                {
                    v.chat_demand(false, cx);
                }
            });
        }));
        cx.notify();
    }
    fn chat_demand(&mut self, more: bool, cx: &mut Context<Self>) {
        let Some(p) = self.chat_picker.as_mut() else {
            return;
        };
        p.timer = None;
        let requests = p
            .catalog
            .demand(&self.channels, &self.browser.members, more);
        p.rebuild(&self.channels, &self.browser.members, &self.contacts.people);
        let selected = p.catalog.participants().to_vec();
        for job in requests {
            self.request(job);
        }
        if !selected.is_empty() {
            self.load_profiles(selected, false);
        }
        cx.notify();
    }
    pub fn chat_results(&mut self, reply: Reply, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.chat_picker.as_mut().filter(|p| p.team == self.team) else {
            return;
        };
        match reply {
            Reply::Chats(update) => {
                if p.catalog.resolve(update) && p.timer.is_none() {
                    self.chat_demand(false, cx);
                }
            }
            Reply::Opened(id, result) if p.pending == Some(id) => {
                p.pending = None;
                match result {
                    Ok(room) => {
                        self.chat_picker = None;
                        self.directory_event(Event::Opened(self.team.clone(), room), w, cx);
                    }
                    Err(e) => p.issue = Some(e),
                }
                cx.notify();
            }
            _ => {}
        }
    }
    pub fn refresh_chats(&mut self, rows: &[Item]) {
        if let Some(p) = &mut self.chat_picker {
            p.catalog.retain(&self.browser.members);
            p.rebuild(rows, &self.browser.members, &self.contacts.people);
        }
    }
    pub fn chat_profiles(&mut self) {
        if let Some(p) = &mut self.chat_picker {
            p.rebuild(&self.channels, &self.browser.members, &self.contacts.people);
        }
    }
    pub fn chat_access(&mut self, scope: &Scope) {
        let Some(p) = &mut self.chat_picker else {
            return;
        };
        if scope.team() {
            if scope.id() == p.team {
                self.chat_picker = None;
            }
        } else {
            p.catalog.forget(scope.id());
            self.chat_profiles();
        }
    }
}
