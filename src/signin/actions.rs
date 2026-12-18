use super::{BrowserLaunch, Page};
use crate::Murmur;
use gpui_kit::{Context, Focusable, Window, prelude::*};
use murmur_core::{
    Login,
    auth::{Action, Outcome, Signup, Topic},
};

impl Murmur {
    pub(super) fn provider_login(
        &mut self,
        index: usize,
        launch: BrowserLaunch,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.signing_in() || !self.validate_options(w, cx) {
            return;
        }
        let Some(browser) = self.auth.site.as_ref().and_then(|site| site.begin(index)) else {
            return;
        };
        self.auth_page(Page::Browser, w, cx);
        self.auth.browser = Some(browser);
        self.launch_sso(launch, cx);
    }

    pub(super) fn retry_sso(
        &mut self,
        launch: BrowserLaunch,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.signing_in() || self.auth.page != Page::Browser {
            return;
        }
        let Some(browser) = self.auth.browser.as_mut() else {
            return;
        };
        let result = match launch {
            BrowserLaunch::Website => browser.choose_on_website(),
            BrowserLaunch::Open | BrowserLaunch::Copy => {
                browser.restart(&self.auth.sso_email.read(cx).value())
            }
        };
        self.auth.issue = None;
        if let Err(message) = result {
            self.notice = message;
            self.auth.sso_email.read(cx).focus_handle(cx).focus(w, cx);
            cx.notify();
            return;
        }
        self.auth.link.update(cx, |v, cx| v.set_value("", w, cx));
        self.auth.link.read(cx).focus_handle(cx).focus(w, cx);
        self.launch_sso(launch, cx);
    }

    fn launch_sso(&mut self, launch: BrowserLaunch, cx: &mut Context<Self>) {
        let Some(browser) = self.auth.browser.as_ref() else {
            return;
        };
        self.notice = match launch {
            BrowserLaunch::Copy => {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(browser.url.clone()));
                "Link copied. Paste it into your chosen browser."
            }
            BrowserLaunch::Website => {
                cx.open_url(&browser.url);
                "Choose your usual SSO button on the website. A password there signs in the browser only."
            }
            BrowserLaunch::Open => {
                cx.open_url(&browser.url);
                ""
            }
        };
        cx.notify();
    }
    fn credentials(&mut self, server: String, w: &mut Window, cx: &mut Context<Self>) {
        let token = self.auth.page == Page::Token;
        let identifier = self.auth.user.read(cx).value().trim().to_owned();
        let (user, token_identifier) = if token {
            (String::new(), identifier)
        } else {
            (identifier, String::new())
        };
        let secret = self.auth.password.read(cx).value().to_string();
        let code = self.auth.code.read(cx).value().trim().to_owned();
        if !token && self.auth.site.as_ref().is_some_and(|s| !s.password) {
            self.notice = "Choose a sign-in provider or use an access token.";
        } else if !token && user.is_empty() {
            self.notice = "Enter your username or email.";
            self.auth.user.read(cx).focus_handle(cx).focus(w, cx);
        } else if secret.is_empty() {
            self.notice = if token {
                "Enter your access token."
            } else {
                "Enter your password."
            };
            self.auth.password.read(cx).focus_handle(cx).focus(w, cx);
        } else if self.auth.challenge && code.is_empty() {
            self.notice = "Enter a current authentication code.";
            self.auth.code.read(cx).focus_handle(cx).focus(w, cx);
        } else {
            self.notice = "Signing in…";
            self.auth.restored = None;
            self.start(
                Some(Login {
                    server,
                    user,
                    token_identifier,
                    secret,
                    code,
                    ..Login::default()
                }),
                w,
                cx,
            );
            self.auth
                .code
                .update(cx, |field, cx| field.set_value("", w, cx));
        }
        cx.notify();
    }
    fn access_action(&mut self, cx: &Context<Self>) -> Result<Action, &'static str> {
        let form = &mut self.auth;
        let email = form.email.read(cx).value().trim().to_owned();
        let link = form.link.read(cx).value().to_string();
        let password = form.password.read(cx).value().to_string();
        match form.page {
            Page::Request(topic) => Ok(Action::Request(topic, email)),
            Page::Confirm(topic) => {
                if topic == Topic::Password && form.repeat.read(cx).value() != password {
                    return Err("The passwords don’t match.");
                }
                Ok(Action::Confirm(topic, link, password))
            }
            Page::Create => {
                let Some(site) = &form.site else {
                    return Err("Check your server address.");
                };
                if site.signup == Signup::Disabled {
                    return Err("Registration is disabled on this server.");
                }
                if site.signup == Signup::Invitation && link.trim().is_empty() {
                    return Err("This server requires an invitation.");
                }
                if (site.terms.is_some() || site.privacy.is_some()) && !form.consent {
                    return Err("Review the terms and select the checkbox to continue.");
                }
                let username = form.user.read(cx).value().trim().to_owned();
                Ok(Action::Create {
                    username,
                    email,
                    password,
                    invite: link,
                })
            }
            Page::Browser => form
                .browser
                .as_mut()
                .ok_or("Start a new browser sign-in.")?
                .accept(&link),
            Page::Password | Page::Token => Err("Choose a sign-in method."),
        }
    }
    pub(super) fn auth_submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.signing_in() || !self.me.is_empty() {
            return;
        }
        self.auth.automatic = None;
        self.auth.issue = None;
        if !self.validate_options(w, cx) {
            return;
        }
        let server = match self.auth.address(cx) {
            Ok(server) => server,
            Err(error) => {
                self.notice = error;
                self.auth.server.read(cx).focus_handle(cx).focus(w, cx);
                cx.notify();
                return;
            }
        };
        if self.auth.page.main() {
            self.credentials(server, w, cx);
            return;
        }
        // A pasted error page contains no desktop grant. Keep automatic
        // protocol callbacks restricted to the challenge-bound success path.
        if self.auth.page == Page::Browser
            && let Some(failure) = self
                .auth
                .site
                .as_ref()
                .and_then(|site| site.browser_error(&self.auth.link.read(cx).value()))
        {
            self.auth.link.update(cx, |v, cx| v.set_value("", w, cx));
            self.notice = failure.summary;
            self.auth.issue = Some(failure);
            cx.notify();
            return;
        }
        let action = match self.access_action(cx) {
            Ok(a) => a,
            Err(error) => {
                self.notice = error;
                cx.notify();
                return;
            }
        };
        self.send_action(action, server, w, cx);
    }
    pub fn accept_browser(&mut self, link: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.signing_in() || !self.me.is_empty() || self.auth.page != Page::Browser {
            return false;
        }
        let Ok(server) = self.auth.address(cx) else {
            return false;
        };
        let Some(action) = self.auth.browser.as_mut().and_then(|b| b.accept(link).ok()) else {
            return false;
        };
        self.send_action(action, server, w, cx);
        true
    }
    fn send_action(
        &mut self,
        action: Action,
        server: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.auth.busy = true;
        self.notice = "Contacting server…";
        if self.auth.page == Page::Create {
            self.auth.password.update(cx, |v, cx| {
                v.set_masked(true, w, cx);
                v.set_value("", w, cx);
            });
        } else {
            self.auth.clear_secrets(w, cx);
        }
        let task = cx.background_spawn(async move { action.run(&server) });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.auth.busy = false;
                v.access_complete(result, w, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn access_complete(
        &mut self,
        result: murmur_core::auth::Attempt<Outcome>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Err(message) => {
                if self.auth.page == Page::Browser {
                    self.auth_page(Page::Password, w, cx);
                }
                self.notice = message.summary;
                self.auth.issue = Some(message);
            }
            Ok(Outcome::Sent(topic)) => {
                self.auth_page(Page::Confirm(topic), w, cx);
                self.notice = "If your account is eligible, check your inbox for a link.";
            }
            Ok(Outcome::Signed(login)) => {
                self.notice = "Signing in…";
                self.auth.browser = None;
                self.start(Some(*login), w, cx);
            }
            Ok(result) => {
                self.auth_page(Page::Password, w, cx);
                let mut user = self.auth.email.read(cx).value().to_string();
                self.notice = match result {
                    Outcome::Verified => "Email verified. Sign in to continue.",
                    Outcome::PasswordChanged => "Password changed. Sign in with your new password.",
                    Outcome::Created(name) => {
                        user = name;
                        "Account created. Sign in or check your email for verification."
                    }
                    _ => "Use your password to sign in.",
                };
                if !user.is_empty() {
                    self.auth.user.update(cx, |v, cx| v.set_value(user, w, cx));
                    self.auth.password.read(cx).focus_handle(cx).focus(w, cx);
                }
            }
        }
    }
}
