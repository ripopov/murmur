//! Account-scoped access controls. Every navigation replaces the read ticket.
//! Freeze destructive actions until their own exact request has returned.
mod admission;
pub use admission::Gate;
mod credentials;
mod factor;
mod tokens;
mod view;
use crate::Murmur;
use gpui_kit::{Context, FocusHandle, Focusable, KeystrokeEvent, ScrollHandle, Window};
use murmur_core::security::tokens::{Operation, Token};
use murmur_core::{
    Command,
    security::{Field, Reply, Request, Target},
    transfer::Id,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    SignIn,
    Devices,
    History,
    Apps,
    Tokens,
}
impl Tab {
    const fn read(self, index: u32) -> Request {
        match self {
            Self::SignIn => Request::Identity,
            Self::Devices => Request::Sessions,
            Self::History => Request::History(index),
            Self::Apps => Request::Apps(index),
            Self::Tokens => Request::Tokens(index),
        }
    }
}

struct Pending {
    id: Id,
    writing: bool,
}
enum Confirm {
    Device(String, Target),
    Token(Token, Operation),
    Issue(Box<tokens::Review>),
    App(String, Target),
    Remove(murmur_core::security::Factor),
}
impl Confirm {
    fn request(self) -> Request {
        match self {
            Self::Device(_, key) => Request::Revoke(key),
            Self::App(_, key) => Request::Disconnect(key),
            Self::Remove(target) => Request::RemoveFactor(target),
            Self::Token(row, op) => row.change(op),
            Self::Issue(info) => info.request,
        }
    }
}
pub struct Panel {
    focus: FocusHandle,
    scroll: ScrollHandle,
    tab: Tab,
    rows: Option<Reply>,
    pending: Option<Pending>,
    confirm: Option<Confirm>,
    edit: Option<credentials::Editor>,
    enroll: Option<factor::Enrollment>,
    token: Option<tokens::Editor>,
    reveal: bool,
    selected: Option<usize>,
    expanded: Option<usize>,
    issue: Option<&'static str>,
    note: Option<&'static str>,
}

impl Panel {
    fn failed(
        &mut self,
        issue: &'static str,
        foreground: bool,
        w: &mut Window,
        cx: &mut Context<Murmur>,
    ) {
        self.issue = Some(issue);
        if let Some(enrollment) = &self.enroll {
            enrollment.clear(w, cx);
        }
        if !foreground {
            return;
        }
        if let Some(editor) = &self.token {
            editor.focus(w, cx);
        } else if let Some(form) = &self.enroll {
            form.focus(w, cx);
        } else if let Some(editor) = &self.edit {
            editor.focus(w, cx);
        }
    }
    fn writing(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| p.writing)
    }
    const fn issued(&self) -> bool {
        matches!(self.rows, Some(Reply::Issued(_)))
    }
    const fn form(&self) -> bool {
        self.confirm.is_some()
            || self.edit.is_some()
            || self.enroll.is_some()
            || self.token.is_some()
            || self.issued()
    }
    const fn page(&self) -> (u32, bool) {
        match &self.rows {
            Some(Reply::History(page)) => (page.index, page.more),
            Some(Reply::Apps(page)) => (page.index, page.more),
            Some(Reply::Tokens(tokens)) => (tokens.page.index, tokens.page.more),
            _ => (0, false),
        }
    }
    const fn count(&self) -> usize {
        match &self.rows {
            Some(Reply::Sessions(list)) => list.len(),
            Some(Reply::Apps(page)) => page.rows.len(),
            Some(Reply::Tokens(tokens)) => tokens.page.rows.len(),
            Some(Reply::History(page)) => page.rows.len(),
            _ => 0,
        }
    }
    fn step(&mut self, down: bool) {
        let n = self.count();
        if n == 0 {
            return;
        }
        let index = match (self.selected, down) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => i.saturating_add(1).min(n - 1),
            (Some(i), false) => i.saturating_sub(1),
        };
        self.selected = Some(index);
        self.scroll.scroll_to_item(index);
    }
    fn toggle(&mut self, index: usize) {
        self.selected = Some(index);
        self.expanded = (self.expanded != Some(index)).then_some(index);
        self.scroll.scroll_to_item(index);
    }
    fn ask(&mut self, index: usize) {
        if self.pending.is_some() || self.confirm.is_some() {
            return;
        }
        self.confirm = match &self.rows {
            Some(Reply::Tokens(tokens)) => tokens
                .page
                .rows
                .get(index)
                .map(|row| Confirm::Token(row.clone(), Operation::Revoke)),
            Some(Reply::Sessions(list)) => list
                .get(index)
                .map(|d| Confirm::Device(d.platform.clone(), d.target.clone())),
            Some(Reply::Apps(page)) => page
                .rows
                .get(index)
                .map(|a| Confirm::App(a.name.clone(), a.target.clone())),
            _ => None,
        };
        self.selected = Some(index);
    }
}

impl Murmur {
    pub fn open_security(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.security.is_some() || self.me.is_empty() {
            return;
        }
        self.leave_typing();
        self.browser.popup = crate::sidebar::Popup::None;
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        self.security = Some(Panel {
            focus,
            scroll: ScrollHandle::new(),
            tab: Tab::Devices,
            rows: None,
            pending: None,
            confirm: None,
            edit: None,
            enroll: None,
            token: None,
            reveal: false,
            selected: None,
            expanded: None,
            issue: None,
            note: None,
        });
        self.access_load(Tab::Devices, 0, cx);
    }
    fn access_back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.security.as_mut().filter(|p| !p.writing()) else {
            return;
        };
        if f.confirm.take().is_some() {
            if let Some(editor) = &f.token {
                editor.focus(w, cx);
            }
        } else if f.issued() {
            f.rows = None;
            f.reveal = false;
            f.focus.focus(w, cx);
            self.access_load(Tab::Tokens, 0, cx);
        } else if f.edit.take().is_some() || f.enroll.take().is_some() || f.token.take().is_some() {
            f.issue = None;
            f.focus.focus(w, cx);
        } else {
            self.security = None;
            w.blur(cx);
            if !self.channel.is_empty() {
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
        cx.notify();
    }
    fn access_load(&mut self, tab: Tab, index: u32, cx: &mut Context<Self>) {
        let Some(f) = self.security.as_mut().filter(|p| !p.writing() && !p.form()) else {
            return;
        };
        if f.tab != tab {
            f.tab = tab;
            f.rows = None;
            f.selected = None;
            f.expanded = None;
        }
        f.note = None;
        self.access_run(tab.read(index), cx);
    }
    fn access_run(&mut self, request: Request, cx: &mut Context<Self>) {
        let Some(f) = self.security.as_mut().filter(|p| !p.writing()) else {
            return;
        };
        let id = Id::new_v4();
        f.pending = Some(Pending {
            id,
            writing: request.writing(),
        });
        f.issue = None;
        self.request(Command::Security(id, Box::new(request)));
        cx.notify();
    }
    fn access_confirm(&mut self, cx: &mut Context<Self>) {
        if let Some(confirm) = self.security.as_mut().and_then(|f| f.confirm.take()) {
            self.access_run(confirm.request(), cx);
        }
    }
    pub fn access_result(
        &mut self,
        id: Id,
        reply: Result<Box<Reply>, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self
            .security
            .as_mut()
            .filter(|f| f.pending.as_ref().is_some_and(|p| p.id == id))
        else {
            return;
        };
        let writing = f.writing();
        f.pending = None;
        match reply.map(|r| *r) {
            Ok(issued @ Reply::Issued(_)) => {
                f.note = None;
                f.reveal = false;
                f.rows = Some(issued);
                f.token = None;
                if self.foreground.get() {
                    f.focus.focus(w, cx);
                }
            }
            Ok(Reply::TokenChanged(op)) => {
                f.note = Some(match op {
                    Operation::Enable => "Token enabled",
                    Operation::Disable => "Token disabled",
                    Operation::Revoke => "Token revoked",
                });
                f.rows = None;
                self.access_run(Request::Tokens(0), cx);
            }
            Ok(Reply::Setup(setup)) => {
                f.note = None;
                f.enroll = Some(factor::Enrollment::new(setup, self.foreground.get(), w, cx));
            }
            Ok(Reply::Removed { required: true }) => {
                self.security = None;
                self.save(cx);
                self.request(Command::Logout);
                return;
            }
            Ok(Reply::Activated | Reply::Removed { required: false }) => {
                f.note = Some(if f.enroll.is_some() {
                    "Two-factor authentication enabled. Wait for a new code before signing in again."
                } else {
                    "Two-factor authentication removed"
                });
                f.enroll = None;
                f.rows = None;
                if self.foreground.get() {
                    f.focus.focus(w, cx);
                }
                self.access_run(Request::Identity, cx);
            }
            Ok(Reply::Changed(_, notice)) => {
                f.note = Some(notice);
                f.rows = None;
                f.edit = None;
                if self.foreground.get() {
                    f.focus.focus(w, cx);
                }
                self.load_profiles([self.me.clone()], true);
                self.access_run(Request::Identity, cx);
            }
            Ok(updated @ (Reply::Revoked | Reply::Disconnected)) => {
                f.note = Some(if matches!(updated, Reply::Revoked) {
                    "Session signed out"
                } else {
                    "Application disconnected"
                });
                f.rows = None;
                let request = f.tab.read(0);
                self.access_run(request, cx);
            }
            Ok(list) => {
                f.rows = Some(list);
                f.selected = None;
                f.expanded = None;
                f.scroll.scroll_to_top_of_item(0);
            }
            Err(issue) => f.failed(issue, self.foreground.get(), w, cx),
        }
        // Revocation may have included this very session. Also check after
        // a lost reply. A network failure alone must never sign the user out.
        if writing {
            self.request(Command::CheckSession);
        }
        cx.notify();
    }

    pub fn security_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let can_manage_tokens = self.can_manage_tokens();
        let Some(f) = self.security.as_mut().filter(|p| !p.writing()) else {
            return;
        };
        let m = e.keystroke.modifiers;
        let tab = f.tab;
        let (page, more) = f.page();
        match e.keystroke.key.as_str() {
            "escape" => self.access_back(w, cx),
            "enter" | "return" if f.confirm.is_some() => self.access_confirm(cx),
            _ if f.confirm.is_some() => return,
            _ if f.issued() || f.token.is_some() => {
                if !self.token_key(e, w, cx) {
                    return;
                }
            }
            "5" if m.alt && can_manage_tokens => self.access_load(Tab::Tokens, 0, cx),
            "n" if m.control && tab == Tab::Tokens => self.edit_token(None, w, cx),
            "r" if m.control
                && tab == Tab::Tokens
                && let Some(i) = f.selected =>
            {
                self.edit_token(Some(i), w, cx);
            }
            "d" if m.control
                && tab == Tab::Tokens
                && let Some(i) = f.selected =>
            {
                self.toggle_token(i, cx);
            }
            "s" if m.control && f.edit.is_some() => self.save_signin(w, cx),
            _ if f.edit.is_some() => return,
            "s" if m.control && f.enroll.is_some() => self.submit_code(w, cx),
            "k" if m.control && f.enroll.is_some() => self.toggle_key(cx),
            _ if f.enroll.is_some() => return,
            "m" if m.control && tab == Tab::SignIn => self.factor_action(cx),
            "4" if m.alt => self.access_load(Tab::SignIn, 0, cx),
            "u" if m.control && tab == Tab::SignIn => self.edit_signin(Field::Username, w, cx),
            "e" if m.control && tab == Tab::SignIn => self.edit_signin(Field::Email, w, cx),
            "p" if m.control && tab == Tab::SignIn => self.edit_signin(Field::Password, w, cx),
            "1" if m.alt => self.access_load(Tab::Devices, 0, cx),
            "2" if m.alt => self.access_load(Tab::History, 0, cx),
            "3" if m.alt => self.access_load(Tab::Apps, 0, cx),
            "f5" => self.access_load(tab, page, cx),
            _ if f.pending.is_some() => return,
            "up" => f.step(false),
            "down" => f.step(true),
            "pageup" if page > 0 => self.access_load(tab, page - 1, cx),
            "pagedown" if more => self.access_load(tab, page.saturating_add(1), cx),
            "enter" | "return" if let Some(i) = f.selected => f.toggle(i),
            "delete" if let Some(i) = f.selected => f.ask(i),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
