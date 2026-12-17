//! Public sign-in controls live outside the authenticated workspace. Changing
//! the server invalidates both discovery results and one-time challenges.
mod actions;
mod view;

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

pub struct Form {
    pub server: Entity<InputState>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    repeat: Entity<InputState>,
    email: Entity<InputState>,
    code: Entity<InputState>,
    link: Entity<InputState>,
    challenge: bool,
    consent: bool,
    page: Page,
    site: Option<Site>,
    lookup: Option<Task<()>>,
    issue: Option<&'static str>,
    busy: bool,
    restored: Option<Login>,
    browser: Option<Browser>,
}

impl Form {
    pub fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let server = input("chat.example.com", w, cx);
        let user = input("Username or email", w, cx);
        let email = input("you@example.com", w, cx);
        let mut secret =
            |hint: &'static str| cx.new(|cx| InputState::new(w, cx).masked(true).placeholder(hint));
        let password = secret("Password");
        let repeat = secret("Repeat password");
        let code = secret("Authentication code");
        let link = secret("Paste link or code");
        for field in [&server, &user, &email, &password, &repeat, &code, &link] {
            cx.subscribe_in(field, w, |v, source, e: &InputEvent, w, cx| {
                if !v.me.is_empty() || v.signing_in() {
                    return;
                }
                match e {
                    InputEvent::PressEnter { .. } => v.sign_in_enter(source, w, cx),
                    InputEvent::Change if *source == v.auth.server => v.server_changed(w, cx),
                    InputEvent::Blur if *source == v.auth.server => v.probe(w, cx),
                    _ => {}
                }
            })
            .detach();
        }
        Self {
            server,
            user,
            email,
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
            busy: false,
            restored: None,
            browser: None,
        }
    }
    fn clear_secrets(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        for field in [&self.password, &self.code, &self.repeat, &self.link] {
            field.update(cx, |v, cx| {
                v.set_masked(true, w, cx);
                v.set_value("", w, cx);
            });
        }
    }
    fn address(&self, cx: &Context<Murmur>) -> Result<String, &'static str> {
        auth::address(&self.server.read(cx).value())
    }
    pub fn accepted(&mut self, w: &mut Window, cx: &mut Context<Murmur>) {
        self.clear_secrets(w, cx);
        self.restored = None;
        self.browser = None;
        self.lookup = None;
        self.site = None;
        self.challenge = false;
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
        self.auth.restored = Some(login);
        self.retry_session(w, cx);
    }
    fn retry_session(&mut self, w: &Window, cx: &mut Context<Self>) {
        if let Some(saved) = &self.auth.restored
            && !self.signing_in()
        {
            self.notice = "Restoring session…";
            let login = Login {
                server: saved.server.clone(),
                secret: saved.secret.clone(),
                user: String::new(),
                code: String::new(),
            };
            self.start(Some(login), w, cx);
            cx.notify();
        }
    }
    pub fn login_rejected(&mut self, reason: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        self.commands = None;
        if reason != auth::INTERRUPTED {
            self.auth.restored = None;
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
        self.probe(w, cx);
    }
    fn server_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.pending_link = None;
        self.host.clear();
        self.auth.site = None;
        self.auth.lookup = None;
        self.auth.browser = None;
        self.auth.issue = None;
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
        let task = cx.background_spawn(async move { Site::discover(&url) });
        self.auth.lookup = Some(cx.spawn_in(w, async move |this, cx| {
            let site = task.await;
            let _ = this.update_in(cx, |v, _, cx| {
                v.auth.lookup = None;
                if !v.me.is_empty() {
                    return;
                }
                match site {
                    Ok(site) if v.auth.address(cx).as_deref() == Ok(site.server.as_str()) => {
                        v.auth.site = Some(site);
                        v.auth.issue = None;
                    }
                    Ok(_) => {}
                    Err(e) => v.auth.issue = Some(e),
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
        if *field == self.auth.server {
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
        if self.signing_in() {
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
        self.auth.restored = None;
        self.auth.browser = None;
        self.auth.page = page;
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
        if !self.signing_in()
            && e.keystroke.key == "escape"
            && (self.auth.page != Page::Password || self.auth.challenge)
        {
            self.auth_page(Page::Password, w, cx);
            w.prevent_default();
            cx.stop_propagation();
        }
    }
}
