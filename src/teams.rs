//! Join or create a team without leaving the signed-in desktop account.
mod icons;
pub use icons::Icons;
mod view;
use crate::{Murmur, input};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, KeystrokeEvent, Window,
    component::input::{InputEvent, InputState},
};
use murmur_core::{
    Command,
    teams::{self, Offer, Reply, Request, Team},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Browse,
    Invite,
    Create,
}

pub struct Picker {
    tab: Tab,
    filter: Entity<InputState>,
    invite: Entity<InputState>,
    name: Entity<InputState>,
    slug: Entity<InputState>,
    open: bool,
    pending: Option<u64>,
    writing: bool,
    page: u32,
    term: String,
    rows: Vec<Team>,
    more: bool,
    offer: Option<Offer>,
    issue: Option<&'static str>,
}

impl Picker {
    fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let filter = input("Search teams", w, cx);
        let invite = cx.new(|cx| {
            InputState::new(w, cx)
                .masked(true)
                .placeholder("Invitation link or ID")
        });
        let name = input("Team name", w, cx);
        let slug = input("Use the suggested address or enter your own", w, cx);
        for field in [&filter, &invite, &name, &slug] {
            cx.subscribe(field, |v, source, e: &InputEvent, cx| {
                let Some(form) = &mut v.team_picker else {
                    return;
                };
                if matches!(e, InputEvent::Change) && !form.writing {
                    if source == form.invite {
                        form.offer = None;
                        if form.tab == Tab::Invite {
                            form.pending = None;
                        }
                    }
                    form.issue = None;
                    cx.notify();
                }
                if matches!(e, InputEvent::PressEnter { .. }) {
                    if source == form.filter {
                        v.browse_teams(0, cx);
                    } else if source == form.invite && form.offer.is_none() {
                        v.team_action(cx);
                    }
                }
            })
            .detach();
        }
        Self {
            tab: Tab::Browse,
            filter,
            invite,
            name,
            slug,
            open: false,
            pending: None,
            writing: false,
            page: 0,
            term: String::new(),
            rows: vec![],
            more: false,
            offer: None,
            issue: None,
        }
    }
    fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        let input = match self.tab {
            Tab::Browse => &self.filter,
            Tab::Create => &self.name,
            Tab::Invite => &self.invite,
        };
        input.read(cx).focus_handle(cx).focus(w, cx);
    }
    fn address(&self, cx: &Context<Murmur>) -> String {
        let slug = self.slug.read(cx).value();
        if slug.trim().is_empty() {
            teams::address(&self.name.read(cx).value())
        } else {
            slug.trim().to_owned()
        }
    }
    fn send(&mut self, req: Request, cx: &mut Context<Murmur>) -> Option<Request> {
        if self.writing {
            return None;
        }
        self.issue = None;
        if let Request::Create { display, slug, .. } = &req
            && let Err(e) = teams::validate(display, slug)
        {
            self.issue = Some(e);
            cx.notify();
            return None;
        }
        self.writing = !matches!(req, Request::Browse { .. } | Request::Preview(_));
        Some(req)
    }
}
impl Murmur {
    pub fn choose_team(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        self.browser.popup = crate::sidebar::Popup::None;
        self.completion.clear();
        self.picker = None;
        self.manage = None;
        self.team_picker = Some(Picker::new(w, cx));
        self.team_tab(Tab::Browse, w, cx);
    }
    fn close_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.team_picker.as_ref().is_some_and(|p| p.writing) {
            return;
        }
        self.team_picker = None;
        w.blur(cx);
        if !self.channel.is_empty() {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    fn team_tab(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.team_picker else {
            return;
        };
        if form.writing {
            return;
        }
        form.tab = tab;
        form.issue = None;
        form.pending = None;
        form.focus(w, cx);
        if tab == Tab::Browse {
            self.browse_teams(0, cx);
        }
        cx.notify();
    }
    pub fn team_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.team_picker else {
            return;
        };
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.close_picker(w, cx),
            "1" if m.alt => self.team_tab(Tab::Browse, w, cx),
            "2" if m.alt => self.team_tab(Tab::Invite, w, cx),
            "3" if m.alt => self.team_tab(Tab::Create, w, cx),
            "f5" if form.tab == Tab::Browse => self.browse_teams(0, cx),
            "s" if m.control && form.tab != Tab::Browse => self.team_action(cx),
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
    fn browse_teams(&mut self, page: u32, cx: &mut Context<Self>) {
        let Some(form) = &mut self.team_picker else {
            return;
        };
        if form.tab != Tab::Browse {
            return;
        }
        let term = form.filter.read(cx).value().trim().to_owned();
        let page = if term == form.term { page } else { 0 };
        form.term.clone_from(&term);
        form.page = page;
        form.rows.clear();
        form.more = false;
        self.enroll(Request::Browse { term, page }, cx);
    }
    fn team_action(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.team_picker else {
            return;
        };
        if form.pending.is_some() {
            return;
        }
        let request = match form.tab {
            Tab::Browse => return,
            Tab::Invite => form.offer.clone().map_or_else(
                || Request::Preview(form.invite.read(cx).value().to_string()),
                Request::Accept,
            ),
            Tab::Create => Request::Create {
                display: form.name.read(cx).value().trim().to_owned(),
                slug: form.address(cx),
                open: form.open,
            },
        };
        self.enroll(request, cx);
    }
    fn enroll(&mut self, request: Request, cx: &mut Context<Self>) {
        let Some(form) = &mut self.team_picker else {
            return;
        };
        if let Some(request) = form.send(request, cx) {
            self.tools.ticket = self.tools.ticket.wrapping_add(1);
            let ticket = self.tools.ticket;
            form.pending = Some(ticket);
            self.request(Command::Enroll(ticket, request));
            cx.notify();
        }
    }
    pub fn enrolled(
        &mut self,
        ticket: u64,
        result: Result<Reply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self
            .team_picker
            .as_mut()
            .filter(|p| p.pending == Some(ticket))
        else {
            return;
        };
        form.writing = false;
        form.pending = None;
        match result {
            Err(e) => form.issue = Some(e),
            Ok(Reply::List { rows, more }) => {
                form.rows = rows;
                form.more = more;
            }
            Ok(Reply::Review(offer)) => form.offer = Some(offer),
            Ok(Reply::Joined(team)) => {
                self.team_picker = None;
                self.activate_team(team, w, cx);
            }
        }
        cx.notify();
    }
    fn activate_team(&mut self, team: String, w: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        self.drafts.close();
        self.access_revision = self.access_revision.wrapping_add(1);
        self.request(Command::Teams(self.access_revision));
        self.team(team);
        self.reset_composer(String::new(), w, cx);
        self.navigation = true;
        cx.notify();
    }
}
