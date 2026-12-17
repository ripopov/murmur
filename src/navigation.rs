//! Account-local navigation. Only the current destination owns a live view.
//! Observe the final state after a UI event so intermediate steps (e.g.
//! loading the channel underneath a search) don't enter Back history.
mod bar;
use crate::{Murmur, sidebar::Popup};
use gpui_kit::{ClickEvent, Context, Focusable, KeystrokeEvent, Window};
use murmur_core::{
    Collection, Feature, SavedSearch,
    navigation::{Action, Page, Place},
};

#[derive(Default)]
pub struct View {
    pub picking: bool,
    pub restoring: Option<Place>,
    append: bool,
}

impl View {
    pub const fn wants_tab(&self) -> bool {
        self.append || self.picking
    }
}
impl Murmur {
    fn page(&self) -> Page {
        if self.drafts.open && self.schedule.open {
            Page::Scheduled
        } else if self.drafts.open {
            Page::Drafts
        } else if self.inbox.open {
            Page::Threads
        } else {
            self.tools
                .feed
                .query
                .clone()
                .map_or(Page::Chat, Page::Results)
        }
    }

    pub fn sync_tabs(&mut self) {
        if !self.browser.loaded
            || self.pending_link.is_some()
            || !self.browser.members.contains_key(&self.channel)
        {
            return;
        }
        let Some(row) = self.channels.iter().find(|r| r.id == self.channel) else {
            return;
        };
        let page = self.page();
        let title = self.room_title(row);
        let same = self.state.tabs.current().is_some_and(|p| {
            p.channel == self.channel
                && p.team == self.team
                && p.root == self.reply.as_str()
                && p.page == page
                && p.title == title
        });
        let append = std::mem::take(&mut self.tab_view.append);
        if same && !(append && self.state.tabs.overlay()) {
            return;
        }
        let place = Place {
            team: self.team.clone(),
            channel: self.channel.clone(),
            root: self.reply.clone(),
            title,
            page,
        };
        let new = std::mem::take(&mut self.tab_view.picking);
        if self.state.tabs.visit(place, append || new) {
            self.persist();
        }
    }

    pub fn open_tab(&mut self, room: &murmur_core::Item, w: &mut Window, cx: &mut Context<Self>) {
        if self.browser.members.contains_key(&room.id) {
            self.tab_view.append = true;
            self.navigate(room, false, w, cx);
        }
    }

    pub const fn append_tab(&mut self) {
        self.tab_view.append = true;
        self.tab_view.picking = false;
    }

    pub fn tab_click(&mut self, e: &ClickEvent) {
        if e.modifiers().control || self.tab_view.picking {
            self.append_tab();
        }
    }

    pub fn pick_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.tab_view.picking = true;
        self.navigation = true;
        self.browser.panel = false;
        self.browser.unread = false;
        self.browser.popup = Popup::None;
        self.filter.update(cx, |f, cx| f.set_value("", w, cx));
        self.filter.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    fn cancel_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.tab_view.picking = false;
        self.navigation = false;
        self.filter.update(cx, |f, cx| f.set_value("", w, cx));
        if self.page() == Page::Chat {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        } else {
            w.blur(cx);
        }
        cx.notify();
    }

    pub fn tab_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let active = self.state.tabs.active();
        let action = match key {
            "escape" if self.tab_view.picking => {
                self.cancel_picker(w, cx);
                return true;
            }
            "t" if m.control && !m.shift && !m.alt => {
                self.pick_tab(w, cx);
                return true;
            }
            "left" if m.alt && !m.control => Action::Back,
            "right" if m.alt && !m.control => Action::Forward,
            "p" if m.control && m.alt && !self.state.tabs.overlay() => Action::Pin(active),
            "w" if m.control && m.shift => Action::Reopen,
            "w" if m.control && self.state.tabs.visible() && !self.state.tabs.overlay() => {
                Action::Close(active)
            }
            "tab" if m.control => Action::Cycle { previous: m.shift },
            "pageup" | "pagedown" if m.control && m.shift => {
                let to = if key == "pageup" {
                    active.saturating_sub(1)
                } else {
                    active.saturating_add(1)
                };
                Action::Move(active, to)
            }
            "pageup" | "pagedown" if m.control => Action::Cycle {
                previous: key == "pageup",
            },
            _ => return false,
        };
        self.tab_action(action, w, cx);
        true
    }

    fn tab_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.state.tabs.apply(action) {
            self.save(cx);
            self.pending_link = None;
            self.tools.link = None;
            self.tab_view = View::default();
            self.browser.popup = Popup::None;
            self.browser.panel = false;
            self.filter.update(cx, |f, cx| f.set_value("", w, cx));
            if self.team != place.team {
                self.team(place.team.clone());
                self.tab_view.restoring = Some(place);
            } else if !self.browser.loaded {
                self.tab_view.restoring = Some(place);
            } else if self.browser.members.contains_key(&place.channel) {
                self.resume_place(place, w, cx);
            } else {
                self.state.evict_room(&place.channel);
                self.notice = "Channel unavailable";
            }
        }
        self.persist();
        cx.notify();
    }

    /// Channel membership must be confirmed before a stored destination can
    /// be used. An incoming link or a newly joined room takes precedence.
    pub fn restored_tab(&mut self) -> Option<Place> {
        let requested = self.tab_view.restoring.take();
        if self.browser.opening.is_some() || !self.channel.is_empty() {
            return None;
        }
        requested
            .or_else(|| {
                self.state
                    .tabs
                    .current()
                    .filter(|p| {
                        p.team == self.state.team
                            && p.channel == self.state.channel
                            && p.root == self.state.thread
                    })
                    .cloned()
            })
            .filter(|p| p.team == self.team && self.browser.members.contains_key(&p.channel))
    }

    pub fn resume_place(&mut self, place: Place, w: &mut Window, cx: &mut Context<Self>) {
        self.resume_draft(place.channel, place.root, w, cx);
        match place.page {
            Page::Chat => {}
            Page::Threads if self.inbox.collapsed => self.show_threads(),
            Page::Threads => self.notice = "Followed threads are unavailable",
            Page::Drafts => self.show_drafts(w, cx),
            Page::Scheduled if self.config.enabled(Feature::Scheduled) => {
                self.show_scheduled(w, cx);
            }
            Page::Scheduled => self.notice = "Scheduling is unavailable",
            Page::Results(query) => match query {
                Collection::Search(team, terms) => self.run_query(
                    &SavedSearch {
                        team,
                        terms,
                        name: String::new(),
                        files: None,
                    },
                    w,
                    cx,
                ),
                Collection::Files(team, terms, kind) => self.run_query(
                    &SavedSearch {
                        team,
                        terms,
                        name: String::new(),
                        files: Some(kind),
                    },
                    w,
                    cx,
                ),
                other => self.open_results(other, w, cx),
            },
        }
    }
}
