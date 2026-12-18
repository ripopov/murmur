//! Public sign-in controls live outside the authenticated workspace. Changing
//! the server invalidates both discovery results and one-time challenges.
mod actions;
mod options;
mod server;
mod view;
pub use view::field;

use crate::{Murmur, input};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, KeystrokeEvent, Task, Window,
    component::input::{InputEvent, InputState},
};
use murmur_core::{
    Login,
    auth::{self, Browser, Site, Topic},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Password,
    Token,
    Create,
    Request(Topic),
    Confirm(Topic),
    Browser,
}
impl Page {
    const fn main(self) -> bool {
        matches!(self, Self::Password | Self::Token)
    }
}

#[derive(PartialEq, Eq)]
enum Mode {
    Main,
    Additional,
    ConfirmRemoval,
}

#[derive(Clone, Copy)]
enum BrowserLaunch {
    Open,
    Copy,
    Website,
}

pub struct Form {
    pub server: Entity<InputState>,
    options: options::Options,
    http: Option<auth::HttpServer>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    repeat: Entity<InputState>,
    email: Entity<InputState>,
    sso_email: Entity<InputState>,
    code: Entity<InputState>,
    link: Entity<InputState>,
    challenge: bool,
    consent: bool,
    page: Page,
    site: Option<Site>,
    lookup: Option<Task<()>>,
    pub issue: Option<auth::Failure>,
    site_issue: Option<auth::Failure>,
    busy: bool,
    restored: Option<Login>,
    edit: Option<server::Edit>,
    automatic: Option<Task<()>>,
    backoff: murmur_core::Backoff,
    pub bound: Option<murmur_core::Account>,
    mode: Mode,
    browser: Option<Browser>,
}

impl Form {
    pub const fn additional(&mut self) {
        self.mode = Mode::Additional;
    }
    const fn cancel_forget(&mut self) {
        if matches!(self.mode, Mode::ConfirmRemoval) {
            self.mode = Mode::Main;
        }
    }
    pub fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let server = input("chat.example.com", w, cx);
        let user = input("Username or email", w, cx);
        let alias = input("For example, Work", w, cx);
        let email = input("you@example.com", w, cx);
        let sso_email = input("you@work.com", w, cx);
        let mut secret =
            |hint: &'static str| cx.new(|cx| InputState::new(w, cx).masked(true).placeholder(hint));
        let password = secret("Password");
        let repeat = secret("Repeat password");
        let code = secret("Authentication code");
        let link = secret("Paste link or code");
        for field in [
            &server, &alias, &user, &email, &sso_email, &password, &repeat, &code, &link,
        ] {
            cx.subscribe_in(field, w, |v, source, e: &InputEvent, w, cx| {
                if !v.me.is_empty() || v.signing_in() {
                    return;
                }
                match e {
                    InputEvent::PressEnter { .. } => v.sign_in_enter(source, w, cx),
                    InputEvent::Change if *source == v.auth.server => v.server_changed(w, cx),
                    InputEvent::Blur if *source == v.auth.server => v.probe(w, cx),
                    InputEvent::Change
                        if *source == v.auth.options.alias && v.notice == options::NAME_ERROR =>
                    {
                        v.notice = "";
                        cx.notify();
                    }
                    InputEvent::Change
                        if v.auth.automatic.is_some()
                            && (*source == v.auth.user || !source.read(cx).value().is_empty()) =>
                    {
                        v.auth.automatic = None;
                        cx.notify();
                    }
                    _ => {}
                }
            })
            .detach();
        }
        Self {
            server,
            http: None,
            options: options::Options {
                alias,
                open: false,
                remember: true,
            },
            user,
            email,
            sso_email,
            password,
            repeat,
            code,
            link,
            challenge: false,
            consent: false,
            page: Page::Password,
            site: None,
            lookup: None,
            issue: None,
            site_issue: None,
            busy: false,
            restored: None,
            edit: None,
            automatic: None,
            backoff: murmur_core::Backoff::default(),
            bound: None,
            mode: Mode::Main,
            browser: None,
        }
    }
    pub fn clear_secrets(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        self.sso_email.update(cx, |v, cx| v.set_value("", w, cx));
        for field in [&self.password, &self.code, &self.repeat, &self.link] {
            field.update(cx, |v, cx| {
                v.set_masked(true, w, cx);
                v.set_value("", w, cx);
            });
        }
    }
    fn address(&self, cx: &Context<Murmur>) -> Result<String, &'static str> {
        auth::approved_address(&self.server.read(cx).value(), self.http.as_ref())
    }
    pub fn accepted(&mut self, w: &mut Window, cx: &mut Context<Murmur>) -> Option<String> {
        let name = self.display_name(cx);
        self.http = None;
        self.options
            .alias
            .update(cx, |v, cx| v.set_value("", w, cx));
        self.options.open = false;
        self.clear_secrets(w, cx);
        self.restored = None;
        self.edit = None;
        self.automatic = None;
        self.backoff = murmur_core::Backoff::default();
        self.bound = None;
        self.cancel_forget();
        self.browser = None;
        self.lookup = None;
        self.site = None;
        self.issue = None;
        self.site_issue = None;
        self.challenge = false;
        name
    }
}

impl Murmur {
    const fn signing_in(&self) -> bool {
        self.auth.busy || self.commands.is_some()
    }
    pub fn restore_login(&mut self, login: Login, w: &mut Window, cx: &mut Context<Self>) {
        self.auth
            .server
            .update(cx, |field, cx| field.set_value(login.server.clone(), w, cx));
        self.auth.bound.clone_from(&login.expected);
        if let Some(record) = &self.auth.bound {
            self.host.clone_from(&record.server);
            let name = record.identifier().to_owned();
            self.auth
                .user
                .update(cx, |field, cx| field.set_value(name, w, cx));
        }
        if login.secret.is_empty() {
            self.login_rejected(auth::EXPIRED.into(), w, cx);
        } else {
            self.auth.restored = Some(login);
            if self.auth.paused() {
                self.notice =
                    "Disconnected. Connect with your saved session or enter new credentials.";
            } else {
                self.retry_session(w, cx);
            }
        }
    }
    pub fn cancel_login(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.auth.automatic = None;
        self.admission = None;
        self.commands = None;
        self.worker = None;
        self.auth.challenge = false;
        self.auth.clear_secrets(w, cx);
        self.auth.issue = None;
        if self.auth.http.take().is_some() {
            self.auth.lookup = None;
            self.auth.site = None;
            self.auth.site_issue = None;
            self.auth.user.update(cx, |field, cx| {
                field.set_placeholder("Username or email", w, cx);
            });
        }
        self.notice = "Sign-in canceled.";
        if self.auth.bound.is_some() {
            self.auth.password.read(cx).focus_handle(cx).focus(w, cx);
        } else {
            self.auth.server.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    fn forget_login(&mut self, w: &Window, cx: &mut Context<Self>) {
        let Some(account) = self.auth.bound.clone() else {
            return;
        };
        self.auth.automatic = None;
        if self.auth.mode != Mode::ConfirmRemoval {
            self.auth.mode = Mode::ConfirmRemoval;
            cx.notify();
            return;
        }
        self.auth.busy = true;
        self.auth.cancel_forget();
        let result = cx.background_spawn(async move { account.forget() });
        cx.spawn_in(w, async move |this, cx| {
            let outcome = result.await;
            let _ = this.update(cx, |v, cx| {
                v.auth.busy = false;
                match outcome {
                    Ok(()) => cx.emit(crate::AccountEvent::Remove),
                    Err(message) => v.notice = message,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn queue_retry(&mut self, w: &Window, cx: &Context<Self>) {
        let delay = self.auth.backoff.schedule();
        self.auth.automatic = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |v, w, cx| {
                if v.auth.automatic.is_some() && v.me.is_empty() && !v.signing_in() {
                    v.retry_session(w, cx);
                }
            });
        }));
    }

    pub(crate) fn connection_hint(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.network.hint();
        if self.auth.automatic.is_some() && self.auth.backoff.hint(std::time::Instant::now()) {
            self.retry_session(w, cx);
        }
    }

    fn retry_session(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.auth.automatic = None;
        if let Some(saved) = &self.auth.restored
            && self.auth.edit.is_none()
            && !self.signing_in()
        {
            if let Err(message) = self.auth.address(cx) {
                self.notice = message;
                cx.notify();
                return;
            }
            self.notice = "Restoring session…";
            self.start(Some(saved.clone()), w, cx);
            cx.notify();
        }
    }
    pub fn login_rejected(
        &mut self,
        failure: auth::Failure,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reason = failure.summary;
        let temporary = failure.retry_saved_session();
        self.auth.issue = Some(failure);
        self.commands = None;
        if reason != auth::INTERRUPTED {
            self.auth.restored = None;
        }
        if reason == auth::WRONG_USER
            && let Some(record) = &self.auth.bound
        {
            let original = record.identifier().to_owned();
            self.auth
                .user
                .update(cx, |field, cx| field.set_value(original, w, cx));
        }
        self.auth.challenge = reason == auth::MFA;
        if !self.auth.challenge {
            self.auth.clear_secrets(w, cx);
        }
        self.notice = reason;
        if self.auth.page == Page::Browser {
            self.auth.page = Page::Password;
        }
        if self.foreground.get() {
            let focus = if self.auth.challenge {
                &self.auth.code
            } else if self.auth.user.read(cx).value().is_empty() && self.auth.page != Page::Token {
                &self.auth.user
            } else {
                &self.auth.password
            };
            focus.read(cx).focus_handle(cx).focus(w, cx);
        }
        if temporary && self.auth.restored.is_some() {
            self.queue_retry(w, cx);
        } else {
            self.probe(w, cx);
        }
    }
    fn server_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.auth.bound.is_some() && self.auth.edit.is_none() {
            return;
        }
        self.auth.automatic = None;
        self.pending_link = None;
        self.host.clear();
        self.auth.http = None;
        self.auth.site = None;
        self.auth
            .user
            .update(cx, |v, cx| v.set_placeholder("Username or email", w, cx));
        self.auth.lookup = None;
        self.auth.browser = None;
        self.auth.issue = None;
        self.auth.site_issue = None;
        self.auth.restored = None;
        self.auth.challenge = false;
        self.auth.clear_secrets(w, cx);
        self.notice = "";
        cx.notify();
    }
    fn probe(&mut self, w: &Window, cx: &Context<Self>) {
        if self.auth.site.is_some() || self.auth.lookup.is_some() {
            return;
        }
        let Ok(url) = self.auth.address(cx) else {
            return;
        };
        let at = url.clone();
        let approved = self.auth.http.clone();
        let task =
            cx.background_spawn(async move { Site::discover_approved(&url, approved.as_ref()) });
        self.auth.lookup = Some(cx.spawn_in(w, async move |this, cx| {
            let site = task.await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.auth.lookup = None;
                if !v.me.is_empty() || v.auth.address(cx).as_deref() != Ok(at.as_str()) {
                    return;
                }
                match site {
                    Ok(site) => {
                        if v.auth.page == Page::Password {
                            v.auth.user.update(cx, |field, cx| {
                                field.set_placeholder(site.hint.clone(), w, cx);
                            });
                        }
                        v.auth.site = Some(site);
                        v.auth.site_issue = None;
                    }
                    Err(e) => v.auth.site_issue = Some(e),
                }
                cx.notify();
            });
        }));
    }
    fn sign_in_enter(
        &mut self,
        field: &Entity<InputState>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *field == self.auth.server || *field == self.auth.options.alias {
            if !self.validate_options(w, cx) {
                return;
            }
            if let Err(e) = self.auth.address(cx) {
                self.notice = e;
                cx.notify();
                return;
            }
            self.probe(w, cx);
            let target = if self.auth.page == Page::Token {
                &self.auth.password
            } else {
                &self.auth.user
            };
            target.read(cx).focus_handle(cx).focus(w, cx);
        } else if *field == self.auth.sso_email && self.auth.page == Page::Browser {
            self.retry_sso(BrowserLaunch::Open, w, cx);
        } else if *field == self.auth.user
            && self.auth.page == Page::Password
            && self.auth.password.read(cx).value().is_empty()
        {
            self.auth.password.read(cx).focus_handle(cx).focus(w, cx);
        } else {
            self.auth_submit(w, cx);
        }
    }
    fn auth_page(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.auth.automatic = None;
        if self.signing_in() {
            return;
        }
        if !page.main() && !self.validate_options(w, cx) {
            return;
        }
        if !page.main()
            && let Err(message) = self.auth.address(cx)
        {
            self.notice = message;
            self.auth.server.read(cx).focus_handle(cx).focus(w, cx);
            cx.notify();
            return;
        }
        self.auth.clear_secrets(w, cx);
        self.auth.challenge = false;
        self.auth.consent = false;
        self.auth.cancel_forget();
        self.auth.browser = None;
        self.auth.page = page;
        let hint = if page == Page::Create {
            "Username".to_owned()
        } else {
            self.auth
                .site
                .as_ref()
                .map_or_else(|| "Username or email".to_owned(), |s| s.hint.clone())
        };
        self.auth
            .user
            .update(cx, |v, cx| v.set_placeholder(hint, w, cx));
        self.auth.issue = None;
        self.notice = "";
        let placeholder = if page == Page::Token {
            "Personal access token"
        } else {
            "Password"
        };
        self.auth
            .password
            .update(cx, |v, cx| v.set_placeholder(placeholder, w, cx));
        let next = match page {
            Page::Request(_) | Page::Create => {
                let name = self.auth.user.read(cx).value();
                if name.contains('@') {
                    self.auth.email.update(cx, |v, cx| v.set_value(name, w, cx));
                    if page == Page::Create {
                        self.auth.user.update(cx, |v, cx| v.set_value("", w, cx));
                    }
                }
                &self.auth.email
            }
            Page::Confirm(_) | Page::Browser => &self.auth.link,
            Page::Password => &self.auth.user,
            Page::Token => &self.auth.password,
        };
        next.read(cx).focus_handle(cx).focus(w, cx);
        if self.auth.site.is_none() {
            self.probe(w, cx);
        }
        cx.notify();
    }
    pub fn auth_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.admission.is_some() {
            self.setup_key(e, w, cx);
        } else if e.keystroke.key == "o"
            && e.keystroke.modifiers.control
            && e.keystroke.modifiers.alt
            && self.auth.page.main()
            && self.auth.bound.is_none()
        {
            self.toggle_options(w, cx);
            w.prevent_default();
            cx.stop_propagation();
        } else if self.server_key(e, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
        } else if e.keystroke.key == "escape"
            && (self.commands.is_some() || self.auth.automatic.is_some())
        {
            self.cancel_login(w, cx);
            w.prevent_default();
            cx.stop_propagation();
        } else if e.keystroke.key == "escape" && self.auth.mode == Mode::ConfirmRemoval {
            self.auth.cancel_forget();
            cx.notify();
            w.prevent_default();
            cx.stop_propagation();
        } else if !self.signing_in()
            && e.keystroke.key == "escape"
            && (self.auth.page != Page::Password || self.auth.challenge)
        {
            self.auth_page(Page::Password, w, cx);
            w.prevent_default();
            cx.stop_propagation();
        }
    }
}
