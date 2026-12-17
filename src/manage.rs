//! Team and conversation controls. Inputs and network tickets stay with one
//! account and one explicit scope even when the sidebar changes underneath.
mod view;
use crate::{Murmur, input};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, KeystrokeEvent, Window,
    component::input::{InputEvent, InputState, TextareaState},
};
use murmur_core::{
    Command, Item,
    manage::{Fields, Info, Page, Query, Reply, Request, Scope},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Details,
    Members,
    Invite,
    Archives,
}
impl Tab {
    const fn directory(self) -> bool {
        matches!(self, Self::Members | Self::Invite)
    }
}
#[derive(Clone)]
struct Confirm {
    title: String,
    message: String,
    label: &'static str,
    request: Request,
}
pub struct Panel {
    scope: Scope,
    tab: Tab,
    info: Option<Box<Info>>,
    pending: Option<(u64, Request)>,
    message: String,
    confirm: Option<Confirm>,
    name: Entity<InputState>,
    slug: Entity<InputState>,
    header: Entity<TextareaState>,
    purpose: Entity<TextareaState>,
    filter: Entity<InputState>,
    people: Page,
    archives: Vec<Item>,
    page: u32,
    preview: bool,
    discoverable: bool,
}
impl Panel {
    fn new(scope: Scope, tab: Tab, w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let mut text = |hint: &'static str, cx: &mut Context<Murmur>| {
            cx.new(|cx| TextareaState::new(w, cx).auto_grow(2, 5).placeholder(hint))
        };
        let header = text("Topic, links and announcements", cx);
        let purpose = text("What is this space for?", cx);
        cx.subscribe(&header, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let filter = input("Search by username or name", w, cx);
        cx.subscribe(&filter, |v, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                v.manage_page(0, cx);
            }
        })
        .detach();
        Self {
            scope,
            tab,
            info: None,
            pending: None,
            message: String::new(),
            confirm: None,
            name: input("Display name", w, cx),
            slug: input("address-in-links", w, cx),
            header,
            purpose,
            filter,
            people: Page::default(),
            archives: vec![],
            page: 0,
            preview: false,
            discoverable: false,
        }
    }
    fn writing(&self) -> bool {
        self.pending.as_ref().is_some_and(|(_, r)| {
            !matches!(
                r,
                Request::Inspect | Request::Members(_) | Request::Archives(_)
            )
        })
    }
    fn fill(&mut self, info: Box<Info>, w: &mut Window, cx: &mut Context<Murmur>) {
        let f = &info.fields;
        let group = info.kind == "G";
        self.name.update(cx, |v, cx| {
            v.set_value(
                if group {
                    String::new()
                } else {
                    f.display.clone()
                },
                w,
                cx,
            );
        });
        self.slug.update(cx, |v, cx| {
            v.set_value(if group { String::new() } else { f.slug.clone() }, w, cx);
        });
        self.header
            .update(cx, |v, cx| v.set_value(f.header.clone(), w, cx));
        self.purpose
            .update(cx, |v, cx| v.set_value(f.purpose.clone(), w, cx));
        self.discoverable = f.discoverable;
        self.info = Some(info);
    }
    fn fields(&self, cx: &Context<Murmur>) -> Fields {
        Fields {
            display: self.name.read(cx).value().trim().to_owned(),
            slug: self.slug.read(cx).value().trim().to_owned(),
            header: self.header.read(cx).value().to_string(),
            purpose: self.purpose.read(cx).value().to_string(),
            discoverable: self.discoverable,
        }
    }
}
impl Murmur {
    pub fn manage_channel(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        if !self.channel.is_empty() {
            self.manage_open(Scope::Channel(self.channel.clone()), tab, w, cx);
        }
    }
    pub fn manage_team(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        if !self.team.is_empty() {
            self.manage_open(Scope::Team(self.team.clone()), tab, w, cx);
        }
    }
    fn manage_open(&mut self, scope: Scope, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        w.blur(cx);
        self.browser.popup = crate::sidebar::Popup::None;
        self.browser.panel = false;
        self.shelf = crate::chat::Shelf::None;
        self.completion.clear();
        self.picker = None;
        self.notice = "";
        self.manage = Some(Panel::new(scope, tab, w, cx));
        self.manage_send(Request::Inspect, cx);
    }
    fn manage_close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.manage.as_ref().is_some_and(Panel::writing) {
            return;
        }
        self.manage = None;
        w.blur(cx);
        if !self.channel.is_empty() {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    fn manage_send(&mut self, request: Request, cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_mut() else {
            return;
        };
        if form.writing() {
            return;
        }
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        let id = self.tools.ticket;
        form.pending = Some((id, request.clone()));
        form.message.clear();
        let scope = form.scope.clone();
        self.request(Command::Manage(id, scope, request));
        cx.notify();
    }
    fn manage_tab(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_mut() else {
            return;
        };
        if form.writing() || form.info.is_none() {
            return;
        }
        form.tab = tab;
        form.message.clear();
        form.pending = None;
        form.filter.update(cx, |f, cx| f.set_value("", w, cx));
        w.blur(cx);
        if tab.directory() {
            form.filter.read(cx).focus_handle(cx).focus(w, cx);
        }
        self.manage_page(0, cx);
        cx.notify();
    }
    fn manage_page(&mut self, page: u32, cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_mut() else {
            return;
        };
        if form.writing() || form.confirm.is_some() {
            return;
        }
        let Some(info) = form.info.as_deref() else {
            return;
        };
        form.page = page;
        let request = match form.tab {
            Tab::Details => return,
            Tab::Members | Tab::Invite => {
                if page == 0 {
                    form.people = Page::default();
                }
                Request::Members(Query {
                    team: info.team_id.clone(),
                    term: form.filter.read(cx).value().trim().to_owned(),
                    invite: form.tab == Tab::Invite,
                    page,
                })
            }
            Tab::Archives => {
                if page == 0 {
                    form.archives.clear();
                }
                Request::Archives(page)
            }
        };
        self.manage_send(request, cx);
    }
    fn manage_save(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_ref() else {
            return;
        };
        let Some(info) = form.info.as_deref() else {
            return;
        };
        if form.tab != Tab::Details || !form.editable(info) || form.pending.is_some() {
            return;
        }
        let base = Box::new(info.fields.clone());
        let fields = Box::new(form.fields(cx));
        self.manage_send(Request::Edit { base, fields }, cx);
    }
    fn manage_confirm(&mut self, accept: bool, cx: &mut Context<Self>) {
        if let Some(action) = self.manage.as_mut().and_then(|f| f.confirm.take())
            && accept
        {
            self.manage_send(action.request, cx);
        }
        cx.notify();
    }
    pub fn manage_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_ref() else {
            return;
        };
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" if form.confirm.is_some() => self.manage_confirm(false, cx),
            "escape" => self.manage_close(w, cx),
            _ if form.confirm.is_some() || form.writing() => return,
            "s" if m.control && form.tab == Tab::Details => self.manage_save(cx),
            "f5" if form.tab == Tab::Details => self.manage_send(Request::Inspect, cx),
            "f5" => self.manage_page(0, cx),
            "f" if m.control && form.tab.directory() => {
                form.filter.read(cx).focus_handle(cx).focus(w, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }

    pub fn managed(
        &mut self,
        ticket: u64,
        scope: &Scope,
        result: Result<Reply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.manage.as_mut().filter(|f| {
            &f.scope == scope && f.pending.as_ref().is_some_and(|(id, _)| *id == ticket)
        }) else {
            return;
        };
        let Some((_, request)) = form.pending.take() else {
            return;
        };
        match result {
            Err(e) => form.message = e.into(),
            Ok(Reply::Info(info)) => {
                if scope.team()
                    && let Some(t) = self.teams.iter_mut().find(|t| t.id == scope.id())
                {
                    t.name.clone_from(&info.fields.display);
                }
                form.fill(info, w, cx);
                if form.tab.directory() {
                    form.filter.read(cx).focus_handle(cx).focus(w, cx);
                }
                self.manage_page(0, cx);
            }
            Ok(Reply::Members(page)) => {
                form.people = page;
            }
            Ok(Reply::Archives(rows, more)) => {
                form.people.more = more;
                form.archives = rows;
            }
            Ok(Reply::Changed) => {
                let details = form.tab == Tab::Details;
                if let Some(count) = form.info.as_deref_mut().and_then(|i| i.count.as_mut()) {
                    match request {
                        Request::Add(_) => *count = count.saturating_add(1),
                        Request::Remove(_) => *count = count.saturating_sub(1),
                        _ => {}
                    }
                }
                if !scope.team() && !self.team.is_empty() {
                    self.request(Command::Channels(self.team.clone()));
                    self.request(Command::MemberCount(self.channel.clone()));
                }
                if details {
                    self.manage_send(Request::Inspect, cx);
                } else {
                    self.manage_page(0, cx);
                }
                if let Some(f) = &mut self.manage {
                    f.message = match request {
                        Request::Add(_) => "Member added",
                        Request::Remove(_) => "Member removed",
                        Request::Admin(..) => "Role updated",
                        Request::Restore => "Channel restored",
                        Request::Edit { .. } => "Changes saved",
                        _ => "Updated",
                    }
                    .into();
                }
            }
            Ok(Reply::Left | Reply::Archived) => {
                self.manage_close(w, cx);
                self.forget_scope(scope, w, cx);
                self.notice = if matches!(request, Request::Archive) {
                    "Channel archived"
                } else if scope.team() {
                    "Left team"
                } else {
                    "Left channel"
                };
            }
            Ok(Reply::Converted(id)) => {
                self.manage_close(w, cx);
                self.browser.opening = Some(id);
                self.request(Command::Channels(self.team.clone()));
                self.notice = "Converted to a private channel";
            }
        }
        cx.notify();
    }
    pub fn forget_scope(&mut self, scope: &Scope, w: &mut Window, cx: &mut Context<Self>) {
        if scope.team() && scope.id() != self.team {
            self.teams.retain(|t| t.id != scope.id());
            return;
        }
        self.save(cx);
        if scope.team() {
            for (id, m) in &self.browser.members {
                if !m.direct() {
                    self.state.evict_room(id);
                }
            }
            self.teams.retain(|t| t.id != scope.id());
            self.state.team.clear();
        } else {
            self.state.evict_room(scope.id());
            self.browser.members.remove(scope.id());
            self.channels.retain(|c| c.id != scope.id());
        }
        if scope.team() || scope.id() == self.channel {
            self.leave_typing();
            self.tools.feed.close();
            self.tools.edit = None;
            self.timeline = murmur_core::Timeline::default();
            self.preview_id.clear();
            self.preview = None;
            self.reply.clear();
            self.channel.clear();
            self.composer
                .update(cx, |field, cx| field.set_value("", w, cx));
            self.state.channel.clear();
            self.state.thread.clear();
            self.inbox.reset();
        }
        if scope.team() {
            self.browser = crate::directory::Browser::default();
            self.channels.clear();
            self.team.clear();
            self.request(Command::Teams);
        } else if !self.team.is_empty() {
            self.request(Command::Channels(self.team.clone()));
        }
        self.persist();
    }
}
