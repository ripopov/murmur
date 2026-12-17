//! Draft all tabs together. Store device choices in this account's encrypted
//! workspace after the requested server writes have succeeded.
mod sounds;
mod view;
use crate::{Murmur, input, sidebar::Popup};
use gpui_kit::Focusable;
use gpui_kit::{Entity, KeystrokeEvent, Window, component::input::InputState, prelude::*};
use murmur_core::{
    Command,
    alerts::{Edit, Room, Save, Settings},
    manage::Scope,
};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Device,
    Account,
    Mentions,
    Channel,
    Sounds,
}
pub struct Form {
    tab: Tab,
    user: String,
    room: String,
    team: String,
    local: Settings,
    sounds: sounds::Editor,
    save: Save,
    keywords: Entity<InputState>,
    highlights: Entity<InputState>,
    pending: Option<(u64, bool)>,
    message: &'static str,
}

impl Form {
    pub fn revoke(&mut self, scope: &Scope) {
        if self.save.room.as_ref().is_some_and(|(id, _, _)| {
            if scope.team() {
                scope.id() == self.team
            } else {
                scope.id() == id
            }
        }) {
            self.save.room = None;
            self.room.clear();
            if self.tab == Tab::Channel {
                self.tab = Tab::Device;
            }
            self.message = "This conversation is no longer available.";
        }
    }
    fn switch(&mut self, tab: Tab) {
        if self.pending.is_none() && (tab != Tab::Channel || self.save.room.is_some()) {
            self.tab = tab;
        }
    }
    fn update_keys(&mut self, cx: &Context<Murmur>) {
        let mentions = &mut self.save.account.mentions;
        self.keywords
            .read(cx)
            .value()
            .trim()
            .clone_into(&mut mentions.mention_keys);
        self.highlights
            .read(cx)
            .value()
            .trim()
            .clone_into(&mut mentions.highlights);
    }
}

impl Murmur {
    pub fn notification_form(&mut self, channel: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.contacts.people.get(&self.me) else {
            self.load_profiles([self.me.clone()], true);
            self.notice = "Refreshing your profile. Open notifications again in a moment.";
            cx.notify();
            return;
        };
        let row = self.channels.iter().find(|r| r.id == self.channel);
        let room = row.map_or_else(String::new, |r| self.room_title(r));
        let membership = self.browser.members.get(&self.channel).map(|m| {
            let old = Room::from(m);
            (self.channel.clone(), old, old)
        });
        let field = |hint, text: &str, w: &mut Window, cx: &mut Context<Self>| {
            let value = input(hint, w, cx);
            value.update(cx, |v, cx| v.set_value(text.to_owned(), w, cx));
            value
        };
        let original = profile.alerts.clone();
        let keywords = field(
            "Example: launch, project alpha",
            &original.mentions.mention_keys,
            w,
            cx,
        );
        let highlights = field("Words to highlight", &original.mentions.highlights, w, cx);
        self.notifications = Some(Form {
            tab: if channel && membership.is_some() {
                Tab::Channel
            } else {
                Tab::Device
            },
            user: format!("@{}", profile.username),
            room,
            team: self.team.clone(),
            local: self.state.alerts,
            sounds: sounds::Editor::new(self.state.sounds.clone(), cx),
            save: Save {
                account: original.clone(),
                original,
                room: membership,
            },
            keywords,
            highlights,
            pending: None,
            message: "",
        });
        self.browser.popup = Popup::None;
        w.blur(cx);
        cx.notify();
    }
    fn close_notifications(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .notifications
            .as_ref()
            .is_some_and(|form| form.pending.is_some())
        {
            return;
        }
        self.notifications = None;
        w.blur(cx);
        if !self.channel.is_empty() {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    pub fn notification_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.notifications else {
            return;
        };
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.close_notifications(w, cx),
            "1" if m.alt => form.switch(Tab::Device),
            "2" if m.alt => form.switch(Tab::Account),
            "3" if m.alt => form.switch(Tab::Mentions),
            "4" if m.alt => form.switch(Tab::Channel),
            "5" if m.alt => form.switch(Tab::Sounds),
            "s" if m.control => self.update_notifications(false, w, cx),
            "t" if m.alt => self.update_notifications(true, w, cx),
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
}

impl Murmur {
    fn update_notifications(&mut self, test: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.notifications else {
            return;
        };
        if form.pending.is_some() {
            return;
        }
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        let id = self.tools.ticket;
        form.pending = Some((id, test));
        form.update_keys(cx);
        let edit = if test {
            form.message = "Requesting a test message…";
            Edit::Test
        } else {
            form.message = "Saving…";
            if form.save.original == form.save.account
                && form.save.room.as_ref().is_none_or(|(_, a, b)| a == b)
            {
                self.notification_result(id, Ok(()), w, cx);
                return;
            }
            Edit::Save(form.save.clone())
        };
        self.request(Command::AlertSettings(id, Box::new(edit)));
        cx.notify();
    }
    pub fn notification_result(
        &mut self,
        id: u64,
        result: Result<(), &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = &mut self.notifications else {
            return;
        };
        let Some((ticket, test)) = form.pending else {
            return;
        };
        if ticket != id {
            return;
        }
        form.pending = None;
        if let Err(message) = result {
            form.message = message;
        } else if test {
            form.message =
                "Test message sent. Check your saved notification settings if no alert appears.";
        } else {
            self.state.alerts = form.local;
            self.state.sounds = form.sounds.settings.clone();
            self.persist();
            self.clear_alerts(cx);
            self.notice = "Notification settings saved";
            self.close_notifications(w, cx);
        }
        if !test {
            self.load_profiles([self.me.clone()], true);
            if !self.team.is_empty() {
                self.request(Command::Channels(self.access_revision, self.team.clone()));
            }
        }
        cx.notify();
    }
}
