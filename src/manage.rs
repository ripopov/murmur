//! Team and conversation controls. Inputs and network tickets stay with one
//! account and one explicit scope even when the sidebar changes underneath.
mod access;
mod icon;
mod invite;
mod mail;
mod member;
mod targets;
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
    Email,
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
    decoding: Option<u64>,
    candidate: Option<icon::Candidate>,
    name: Entity<InputState>,
    slug: Entity<InputState>,
    header: Entity<TextareaState>,
    purpose: Entity<TextareaState>,
    filter: Entity<InputState>,
    people: Page,
    shown: Option<Query>,
    peek: Option<String>,
    selection: murmur_core::manage::Selection,
    archives: Vec<Item>,
    page: u32,
    mail: Option<mail::Form>,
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
            decoding: None,
            candidate: None,
            name: input("Display name", w, cx),
            slug: input("address-in-links", w, cx),
            header,
            purpose,
            filter,
            people: Page::default(),
            shown: None,
            peek: None,
            selection: murmur_core::manage::Selection::default(),
            archives: vec![],
            page: 0,
            mail: None,
            preview: false,
            discoverable: false,
        }
    }
    fn writing(&self) -> bool {
        self.pending.as_ref().is_some_and(|(_, r)| {
            !matches!(
                r,
                Request::Inspect
                    | Request::EmailOptions
                    | Request::Members(_)
                    | Request::Archives(_)
                    | Request::Roster { .. }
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
        self.candidate = None;
        self.decoding = None;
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
    pub fn inspect_room(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.manage_open(Scope::Channel(id.into()), Tab::Details, w, cx);
    }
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
        if tab == Tab::Email {
            if !form.info.as_deref().is_some_and(|info| {
                murmur_core::manage::mail::Access::for_team(info, &self.config).is_some()
            }) {
                return;
            }
            form.mail.get_or_insert_with(|| mail::Form::new(w, cx));
        }
        form.tab = tab;
        form.message.clear();
        form.pending = None;
        let hint = if tab == Tab::Invite && self.config.enabled(murmur_core::Feature::GroupMentions)
        {
            "Search people or @group"
        } else {
            "Search by username or name"
        };
        form.filter.update(cx, |f, cx| {
            f.set_value("", w, cx);
            f.set_placeholder(hint, w, cx);
        });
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
            Tab::Email => {
                if let Some(f) = &mut form.mail {
                    f.reset();
                }
                Request::EmailOptions
            }
            Tab::Members | Tab::Invite => {
                let query = Query {
                    team: info.team_id.clone(),
                    term: form.filter.read(cx).value().trim().to_owned(),
                    invite: form.tab == Tab::Invite,
                    page,
                };
                if form.shown.as_ref() != Some(&query) {
                    form.people = Page::default();
                    form.shown = None;
                }
                Request::Members(query)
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
        if form.tab != Tab::Details
            || !info.allows(murmur_core::manage::Right::Edit)
            || form.pending.is_some()
        {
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
    fn confirm_archive_membership(&mut self, join: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self
            .manage
            .as_mut()
            .filter(|p| p.pending.is_none() && p.tab == Tab::Details)
            && let Some(prompt) = panel.archive_change()
            && matches!(&prompt.request,Request::ArchiveMembership(change) if change.joining()==join)
        {
            panel.confirm = Some(prompt);
            w.blur(cx);
        }
    }
    pub fn manage_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.manage.as_ref().is_some_and(|p| p.peek.is_some()) {
            if e.keystroke.key == "escape" {
                self.back_to_members(w, cx);
                cx.stop_propagation();
                w.prevent_default();
            }
            return;
        }
        if self.mail_key(e, w, cx) {
            return;
        }
        let Some(form) = self.manage.as_ref() else {
            return;
        };
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" if form.confirm.is_some() => self.manage_confirm(false, cx),
            "enter" | "return" if m.control && form.confirm.is_some() => {
                self.manage_confirm(true, cx);
            }
            "escape"
                if form.can_change_icon()
                    && (form.candidate.is_some() || form.decoding.is_some()) =>
            {
                self.discard_icon(cx);
            }
            "escape" => self.manage_close(w, cx),
            _ if form.confirm.is_some() || form.writing() => return,
            "enter" | "return" if m.control && form.tab == Tab::Invite => self.invite_selected(cx),
            "j" | "l" if m.control && form.info.as_ref().is_some_and(|i| i.archived) => {
                self.confirm_archive_membership(e.keystroke.key == "j", w, cx);
            }
            "p" if m.control && form.tab.directory() => self.peek_member(None, w, cx),
            "u" if m.control && form.can_change_icon() => self.pick_team_icon(cx),
            "delete" if m.control && m.shift && form.can_change_icon() => self.remove_icon(w, cx),
            "enter" | "return"
                if m.control && form.can_change_icon() && form.candidate.is_some() =>
            {
                self.upload_icon(cx);
            }
            "e" if m.control && form.scope.team() && form.tab != Tab::Email => {
                self.manage_tab(Tab::Email, w, cx);
            }
            "h" if m.control
                && form
                    .info
                    .as_ref()
                    .is_some_and(|i| i.archived && i.channel()) =>
            {
                let id = form.scope.id().to_owned();
                self.read_archive(&id, w, cx);
            }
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

    fn changed_scope(&mut self, scope: &Scope, request: &Request, cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_mut() else {
            return;
        };
        let page = if matches!(request, Request::Remove(_)) && form.people.rows.len() == 1 {
            form.page.saturating_sub(1)
        } else {
            form.page
        };
        let details = form.tab == Tab::Details;
        if matches!(request, Request::Remove(_))
            && let Some(count) = form.info.as_deref_mut().and_then(|i| i.count.as_mut())
        {
            *count = count.saturating_sub(1);
        }
        if !scope.team() && !self.team.is_empty() {
            self.request(Command::Channels(self.access_revision, self.team.clone()));
            self.load_members(self.channel.clone());
        }
        if details {
            self.manage_send(Request::Inspect, cx);
        } else {
            self.manage_page(page, cx);
        }
        if let Some(f) = &mut self.manage {
            f.message = match request {
                Request::Remove(_) => "Member removed",
                Request::Admin(..) => "Role updated",
                Request::Restore => "Channel restored",
                Request::ArchiveMembership(_) => "Joined archived channel",
                Request::Edit { .. } => "Changes saved",
                _ => "Updated",
            }
            .into();
        }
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
            Err(e) if matches!(request, Request::ArchiveMembership(_)) => {
                form.info = None;
                self.manage_send(Request::Inspect, cx);
                if let Some(f) = &mut self.manage {
                    f.message = e.into();
                }
            }
            Err(e) => {
                if matches!(request, Request::Members(_)) {
                    form.people = Page::default();
                    form.shown = None;
                    form.peek = None;
                }
                form.message = e.into();
            }
            Ok(Reply::Audience(audience)) => form.recipients(audience, w, cx),
            Ok(Reply::Delivery(report)) => form.delivery(report, w, cx),
            Ok(Reply::Icon(version)) => {
                form.changed_icon(version);
                self.team_icons.changed(scope.id(), version);
                self.request(Command::Teams(self.access_revision));
            }
            Ok(Reply::Info(info)) => {
                if scope.team() && info.icon_version != self.team_icons.version(scope.id()) {
                    self.team_icons.changed(scope.id(), info.icon_version);
                } else if scope.team() {
                    self.team_icons.retry(scope.id());
                }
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
            Ok(Reply::Roster(id, roster)) => {
                if let Some(target) = form.people.groups.iter_mut().find(|r| r.group.id == id) {
                    target.roster = Some(roster);
                }
            }
            Ok(Reply::Members(page)) => {
                let ids = page
                    .rows
                    .iter()
                    .map(|r| r.profile.id.clone())
                    .collect::<Vec<_>>();
                if let Request::Members(query) = request {
                    form.shown = Some(query);
                }
                form.people = page;
                self.load_profiles(ids, false);
            }
            Ok(Reply::Archives(rows, more)) => {
                form.people.more = more;
                form.archives = rows;
            }
            Ok(Reply::NewInvite(id)) => {
                if let Some(info) = form.info.as_deref_mut() {
                    info.invite = id;
                }
                form.message = "Invitation link replaced. Copy the new link to share it.".into();
            }
            Ok(Reply::Invited(outcome)) => self.invited(&request, &outcome, cx),
            Ok(Reply::Changed) => self.changed_scope(scope, &request, cx),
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
                self.request(Command::Channels(self.access_revision, self.team.clone()));
                self.notice = "Converted to a private channel";
            }
        }
        cx.notify();
    }
}
