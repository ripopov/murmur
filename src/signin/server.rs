//! Server edits use a separate credential form. Keep any existing token out
//! of the form, including when the proposed endpoint is the original one.
use super::{Form, Mode, Murmur, Page};
use gpui_kit::{Context, Entity, Focusable, KeystrokeEvent, Window, component::input::InputState};
use murmur_core::Login;

pub(super) struct Edit {
    pub id: Entity<InputState>,
    saved: Option<Login>,
}

impl Form {
    pub(crate) fn bind(&self, login: &mut Login) -> Result<(), &'static str> {
        login.http.clone_from(&self.http);
        if self.edit.is_some() {
            return self
                .bound
                .as_ref()
                .ok_or("Select a saved account.")?
                .bind_edit(login);
        }
        if self.bound.is_none() {
            login.temporary = !self.options.remember;
        }
        login.expected.clone_from(&self.bound);
        Ok(())
    }

    pub(super) fn paused(&self) -> bool {
        self.edit.is_none()
            && self.bound.as_ref().is_some_and(|a| a.paused)
            && self.restored.is_some()
    }

    pub(super) fn can_edit(&self) -> bool {
        self.bound
            .as_ref()
            .is_some_and(|a| !a.user_id.is_empty() && !a.temporary)
            && self.edit.is_none()
            && self.page.main()
            && self.mode == Mode::Main
            && self.automatic.is_none()
    }
}

impl Murmur {
    pub(crate) fn connection_label(&self) -> &'static str {
        if self.me.is_empty() {
            if self.signing_in() || self.auth.automatic.is_some() {
                "Connecting…"
            } else if self.auth.paused() || self.auth.edit.is_some() {
                "Disconnected"
            } else {
                "Sign in"
            }
        } else if self.network.waiting() {
            "Reconnecting…"
        } else if self
            .network
            .link
            .as_ref()
            .is_some_and(murmur_core::Connection::online)
        {
            "Connected"
        } else {
            "Connecting…"
        }
    }

    pub(crate) fn focus_login(&self, w: &mut Window, cx: &mut Context<Self>) {
        self.auth.password.read(cx).focus_handle(cx).focus(w, cx);
    }

    pub(super) fn edit_server(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.signing_in() || !self.auth.can_edit() {
            return;
        }
        let Some(account) = self.auth.bound.as_ref() else {
            return;
        };
        let id = crate::input("Server user ID", w, cx);
        id.update(cx, |v, cx| v.set_value(account.user_id.clone(), w, cx));
        self.auth.edit = Some(Edit {
            id,
            saved: self.auth.restored.take(),
        });
        self.auth
            .password
            .update(cx, |v, cx| v.set_placeholder("Password", w, cx));
        self.auth.page = Page::Password;
        self.server_changed(w, cx);
        self.auth.server.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn cancel_server_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.auth.edit.take() else {
            return;
        };
        let Some(account) = self.auth.bound.as_ref() else {
            return;
        };
        self.host.clone_from(&account.server);
        self.auth
            .server
            .update(cx, |v, cx| v.set_value(account.server.clone(), w, cx));
        self.auth.user.update(cx, |v, cx| {
            v.set_value(account.identifier().to_owned(), w, cx);
        });
        self.auth
            .password
            .update(cx, |v, cx| v.set_placeholder("Password", w, cx));
        self.auth.clear_secrets(w, cx);
        self.auth.restored = edit.saved;
        self.auth.http = None;
        self.auth.page = Page::Password;
        self.auth.browser = None;
        self.auth.challenge = false;
        self.auth.lookup = None;
        self.auth.site = None;
        self.auth.issue = None;
        self.auth.site_issue = None;
        self.notice = "Server unchanged.";
        self.focus_login(w, cx);
        cx.notify();
    }

    pub(super) fn server_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = &e.keystroke;
        if self.signing_in() {
            return false;
        }
        if key.key == "escape"
            && self.auth.edit.is_some()
            && self.auth.page.main()
            && !self.auth.challenge
        {
            self.cancel_server_edit(w, cx);
        } else if key.modifiers.control && key.modifiers.alt {
            match key.key.as_str() {
                "e" if self.auth.can_edit() => self.edit_server(w, cx),
                "c" if self.auth.restored.is_some() && self.auth.edit.is_none() => {
                    self.retry_session(w, cx);
                }
                _ => return false,
            }
        } else {
            return false;
        }
        true
    }
}
