//! Device-only sign-in options. An alias only reaches the workspace catalog
//! after the new account has passed authentication and duplicate checks.
use super::{Form, Murmur, Page, field};
use gpui_kit::{
    Context, Entity, Focusable, Window,
    assets::IconName as I,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::InputState,
        v_flex,
    },
    prelude::*,
};

pub(super) const NAME_ERROR: &str =
    "Use a display name of up to 64 characters without control characters.";

pub(super) struct Options {
    pub alias: Entity<InputState>,
    pub open: bool,
    pub remember: bool,
}

impl Form {
    pub(super) fn display_name(&self, cx: &Context<Murmur>) -> Option<String> {
        if self.bound.is_some() {
            return None;
        }
        let text = self.options.alias.read(cx).value();
        let name = text.trim();
        (!name.is_empty()).then(|| name.to_owned())
    }
}

impl Murmur {
    pub(super) fn validate_options(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(name) = self.auth.display_name(cx)
            && !murmur_core::workspaces::valid_name(&name)
        {
            self.auth.options.open = true;
            self.notice = NAME_ERROR;
            self.auth
                .options
                .alias
                .read(cx)
                .focus_handle(cx)
                .focus(w, cx);
            cx.notify();
            return false;
        }
        true
    }

    pub(super) fn toggle_options(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.signing_in()
            || !self.auth.page.main()
            || self.auth.bound.is_some()
            || !self.validate_options(w, cx)
        {
            return;
        }
        self.auth.options.open = !self.auth.options.open;
        let target = if self.auth.options.open {
            &self.auth.options.alias
        } else if self.auth.page == Page::Token {
            &self.auth.password
        } else {
            &self.auth.user
        };
        target.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn options_button(&self, cx: &Context<Self>) -> Button {
        let options = &self.auth.options;
        Button::new("sign-in-options")
            .small()
            .ghost()
            .tab_index(8)
            .label(if options.remember {
                "Options"
            } else {
                "Session only"
            })
            .icon(if options.open {
                I::ChevronUp
            } else {
                I::ChevronDown
            })
            .tooltip("Display name and saved sign-in (Ctrl+Alt+O)")
            .disabled(self.signing_in())
            .on_click(cx.listener(|v, _, w, cx| v.toggle_options(w, cx)))
    }

    pub(super) fn sign_in_options(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let options = &self.auth.options;
        v_flex()
            .gap_2()
            .child(field("Server display name (optional)", self.auth_input(&options.alias).tab_index(1)))
            .child(
                Checkbox::new("remember-sign-in")
                    .checked(options.remember)
                    .label("Remember sign-in on this device")
                    .disabled(self.signing_in())
                    .tab_stop(true)
                    .on_change(cx.listener(|v, checked: &bool, _, cx| {
                        v.auth.options.remember = *checked;
                        cx.notify();
                    })),
            )
            .when(!options.remember, |d| d.child(super::view::help(
                "You’ll sign in again after closing Murmur. Encrypted drafts and settings stay on this device.", cx)))
    }
}

impl Form {
    pub(super) fn waiting_for_http(&self, cx: &Context<Murmur>) -> bool {
        self.legacy_http(cx)
            .is_some_and(|server| self.http.as_ref() != Some(&server))
    }

    pub(super) fn legacy_http(
        &self,
        cx: &Context<Murmur>,
    ) -> Option<murmur_core::auth::HttpServer> {
        murmur_core::auth::HttpServer::from_input(&self.server.read(cx).value())
    }
}

impl Murmur {
    pub(super) fn http_warning(
        &self,
        server: murmur_core::auth::HttpServer,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        use gpui_kit::component::ActiveTheme;
        let blocked = self
            .auth
            .bound
            .as_ref()
            .is_some_and(|a| a.server.starts_with("https://"));
        let accent = cx.theme().danger;
        v_flex()
            .gap_2()
            .rounded_lg()
            .p_3()
            .text_sm()
            .bg(accent.opacity(0.07))
            .border_1()
            .border_color(accent.opacity(0.32))
            .child(if blocked {
                "This account requires HTTPS. Enter a secure server address."
            } else {
                "HTTP exposes passwords, session tokens and messages to anyone who can read this connection. Use HTTPS if available."
            })
            .when(!blocked, |d| d.child(
                Checkbox::new("confirm-http")
                    .checked(self.auth.http.as_ref() == Some(&server))
                    .label("Allow HTTP for this address until disconnect")
                    .disabled(self.signing_in())
                    .tab_stop(true)
                    .on_change(cx.listener(move |v, checked:&bool, w, cx| {
                        if v.signing_in() || v.auth.legacy_http(cx).as_ref() != Some(&server) {
                            return;
                        }
                        v.auth.http = checked.then(|| server.clone());
                        v.auth.site = None;
                        v.auth.lookup = None;
                        v.auth.site_issue = None;
                        v.auth.issue = None;
                        v.auth.challenge = false;
                        v.notice = "";
                        if *checked {
                            v.probe(w, cx);
                            let target = if v.auth.page == Page::Token || v.auth.bound.is_some() {
                                &v.auth.password
                            } else {
                                &v.auth.user
                            };
                            target.read(cx).focus_handle(cx).focus(w, cx);
                        } else {
                            v.auth.clear_secrets(w, cx);
                            v.auth.user.update(cx, |field,cx| field.set_placeholder("Username or email", w, cx));
                        }
                        cx.notify();
                    }))))
    }
}
