//! Native channel discovery scoped to the current account and team.
mod editor;
mod keys;
mod rows;
mod view;

use crate::{Murmur, input};
use gpui_kit::{
    Context, Entity, Focusable, ScrollStrategy, Task, UniformListScrollHandle, Window,
    component::input::{InputEvent, InputState},
};
use murmur_core::{
    Command, Event,
    discover::{Channel, Channels, Options, Reply, Request, Source},
    transfer::Id,
};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Public,
    Private,
    Archived,
}

#[derive(Clone, Copy)]
enum Setting {
    Joined,
    Archived,
}

pub struct Picker {
    team: String,
    filter: Filter,
    options: Options,
    search: Entity<InputState>,
    term: String,
    public: Channels,
    archived: Channels,
    rows: Vec<Channel>,
    hidden: std::collections::HashSet<String>,
    scroll: UniformListScrollHandle,
    cursor: usize,
    timer: Option<Task<()>>,
    pending: Option<Id>,
    issue: Option<&'static str>,
    editor: Option<editor::Editor>,
}

impl Picker {
    fn new(team: &str, options: Options, w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let search = input("Search channels by name or address", w, cx);
        cx.subscribe(&search, |v, source, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change)
                && v.discovery.as_ref().is_some_and(|p| source == p.search)
            {
                v.discover_changed(cx);
            }
        })
        .detach();
        search.read(cx).focus_handle(cx).focus(w, cx);
        Self {
            team: team.into(),
            filter: Filter::Public,
            options,
            search,
            term: String::new(),
            public: Channels::new(team, Source::Public),
            archived: Channels::new(team, Source::Archived),
            hidden: std::collections::HashSet::new(),
            rows: vec![],
            scroll: UniformListScrollHandle::new(),
            cursor: 0,
            timer: None,
            pending: None,
            issue: None,
            editor: None,
        }
    }
    const fn interactive(&self) -> bool {
        self.editor.is_none() && self.pending.is_none()
    }
    fn top(&mut self) {
        self.cursor = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.issue = None;
        self.timer = None;
    }
    fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        self.search.read(cx).focus_handle(cx).focus(w, cx);
    }
}

impl Murmur {
    pub fn browse_channels(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
        self.discovery = Some(Picker::new(&self.team, self.state.discovery, w, cx));
        self.discover_start(cx);
    }
    fn close_discovery(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.discovery.as_ref().is_some_and(|p| p.pending.is_some()) {
            return;
        }
        self.discovery = None;
        w.blur(cx);
        if !self.channel.is_empty() {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    fn discover_changed(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.discovery.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        let text = p
            .search
            .read(cx)
            .value()
            .trim()
            .trim_start_matches('#')
            .to_lowercase();
        if p.term == text {
            return;
        }
        p.term = text;
        p.public.search(&p.term);
        p.top();
        if p.term.is_empty() {
            self.discover_start(cx);
            return;
        }
        let id = p.search.entity_id();
        p.rows.clear();
        p.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.discovery
                    .as_ref()
                    .is_some_and(|p| p.search.entity_id() == id)
                {
                    v.discover_start(cx);
                }
            });
        }));
        cx.notify();
    }
    fn discover_filter(&mut self, filter: Filter, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.discovery.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        p.filter = filter;
        p.top();
        p.focus(w, cx);
        self.discover_start(cx);
    }
    fn discover_setting(&mut self, setting: Setting, cx: &mut Context<Self>) {
        let Some(p) = self.discovery.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        let value = match setting {
            Setting::Joined => &mut p.options.hide_joined,
            Setting::Archived => &mut p.options.include_archived,
        };
        *value = !*value;
        self.state.discovery = p.options;
        p.top();
        self.persist();
        self.discover_start(cx);
    }
    fn discover_start(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.discovery else {
            return;
        };
        p.timer = None;
        p.rebuild(&self.channels, &self.browser.members);
        for cmd in p.initial() {
            self.request(cmd);
        }
        cx.notify();
    }
    fn discover_more(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self
            .discovery
            .as_mut()
            .filter(|p| p.interactive() && p.timer.is_none())
        else {
            return;
        };
        let requests = p.next();
        if !requests.is_empty() {
            for cmd in requests {
                self.request(cmd);
            }
            cx.notify();
        }
    }
    fn discover_reload(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.discovery.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        p.hidden.clear();
        p.public = Channels::new(&p.team, Source::Public);
        p.public.search(&p.term);
        p.archived = Channels::new(&p.team, Source::Archived);
        p.top();
        self.request(Command::Channels(self.access_revision, self.team.clone()));
        self.discover_start(cx);
    }
    fn discover_retry(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.discovery.as_mut().filter(|p| p.interactive()) {
            p.public.retry();
            p.archived.retry();
            self.discover_more(cx);
        }
    }

    fn discover_write(&mut self, request: Result<Request, &'static str>, cx: &mut Context<Self>) {
        let Some(p) = self.discovery.as_mut().filter(|p| p.pending.is_none()) else {
            return;
        };
        match request {
            Err(e) => p.issue = Some(e),
            Ok(request) => {
                p.issue = None;
                p.pending = Some(request.id());
                self.request(request.command());
            }
        }
        cx.notify();
    }
    fn discover_open(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self
            .discovery
            .as_ref()
            .filter(|p| p.interactive() && p.team == self.team)
        else {
            return;
        };
        let Some(channel) = p.rows.iter().find(|r| r.item.id == id) else {
            return;
        };
        if channel.archived {
            self.discovery = None;
            self.read_archive(id, w, cx);
        } else if self.browser.members.contains_key(id) {
            let item = channel.item.clone();
            self.discovery = None;
            self.navigate(&item, false, w, cx);
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        } else {
            self.discover_write(p.public.join(id), cx);
        }
    }
    pub fn discovered(&mut self, reply: Reply, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.discovery.as_mut().filter(|p| p.team == self.team) else {
            return;
        };
        match reply {
            Reply::Chats(_) => return,
            Reply::Channels {
                source,
                ticket,
                data,
            } => {
                let catalog = match source {
                    Source::Public => &mut p.public,
                    Source::Archived => &mut p.archived,
                };
                if !catalog.resolve(ticket, data) {
                    return;
                }
                p.rebuild(&self.channels, &self.browser.members);
            }
            Reply::Opened(ticket, result) => {
                if p.pending != Some(ticket) {
                    return;
                }
                p.pending = None;
                match result {
                    Ok(id) => {
                        self.discovery = None;
                        self.directory_event(Event::Opened(self.team.clone(), id), w, cx);
                    }
                    Err(e) => p.issue = Some(e),
                }
            }
        }
        cx.notify();
    }
}
