//! One application icon per process. Native menus carry only stable entity
//! IDs. Look up the live signed-in session again when an item is activated.
pub mod icon;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

use super::Accounts;
use gpui_kit::{Context, Window};
#[cfg(target_os = "linux")]
use linux::Native;
use murmur_core::activity::Badge;
#[cfg(target_os = "windows")]
use windows::Native;

#[derive(Clone, Copy)]
enum Action {
    Online(bool),
    #[cfg(target_os = "linux")]
    Mapped,
    Toggle,
    Open,
    Activity,
    Notifications(u64),
    Account(u64),
    Background(u64),
    Quit,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Menu {
    accounts: Vec<(u64, String)>,
    current: Option<u64>,
    background: bool,
    badge: Badge,
}
impl Menu {
    fn description(&self) -> String {
        match self.badge.attention {
            0 if self.badge.unread => "Unread channels".into(),
            0 => "No new activity".into(),
            1 => "1 conversation needs your attention".into(),
            n => format!("{n} conversations need your attention"),
        }
    }
}

pub(super) struct Tray {
    native: Native,
    pub(super) online: bool,
    hidden: bool,
    menu: Menu,
}
impl Tray {
    pub(super) fn new(w: &mut Window, cx: &Context<Accounts>) -> Self {
        let (actions, inbox) = async_channel::unbounded();
        cx.spawn_in(w, async move |owner, cx| {
            while let Ok(action) = inbox.recv().await {
                if owner
                    .update_in(cx, |v, w, cx| v.tray_action(action, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.observe_window_activation(w, |v, w, cx| {
            // A minimized window can also be restored from the taskbar.
            if w.is_window_active() && v.tray.hidden {
                v.tray.hidden = false;
                cx.notify();
            }
        })
        .detach();
        let owner = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            owner
                .update(cx, |v, cx| v.request_close(w, cx))
                .unwrap_or(true)
        });
        Self {
            native: Native::new(actions, w),
            online: false,
            hidden: false,
            menu: Menu::default(),
        }
    }
    pub(super) const fn hidden(&self) -> bool {
        self.hidden
    }
}

impl Accounts {
    pub(super) fn update_tray(&mut self, cx: &Context<Self>) {
        let mut menu = Menu::default();
        for (i, tab) in self.tabs.iter().enumerate() {
            let v = tab.read(cx);
            if v.me.is_empty() {
                continue;
            }
            let badge = v.indicator();
            menu.badge = menu.badge.merge(badge);
            let id = tab.entity_id().as_u64();
            let name = v.contacts.people.username(&v.me);
            let host = v
                .host
                .trim_start_matches("https://")
                .trim_start_matches("http://");
            let mut label = self
                .spaces
                .alias(v.account_key())
                .map_or_else(|| format!("@{name} · {host}"), str::to_owned);
            label.retain(|c| !c.is_control());
            if badge.attention > 0 {
                label.push_str("  ·  ");
                label.push_str(&badge.attention.to_string());
            }
            menu.accounts.push((id, label));
            if self.active == i {
                menu.current = Some(id);
                menu.background = !v.state.quit_on_close;
            }
        }
        if self.tray.menu != menu {
            self.tray.native.update(&menu);
            self.tray.menu = menu;
        }
    }

    pub(super) fn request_close(&mut self, w: &Window, cx: &mut Context<Self>) -> bool {
        crate::placement::Surface::Main.capture(w, cx);
        if self.tray.online && self.tray.menu.background {
            self.hide_to_tray(w, cx);
            false
        } else {
            true
        }
    }

    fn hide_to_tray(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.tray.hidden || !self.tray.online {
            return;
        }
        self.tray.hidden = true;
        for tab in &self.tabs {
            tab.update(cx, |v, cx| {
                v.foreground.set(false);
                v.cover_private();
                v.cancel_recording();
                v.stop_playback();
                v.leave_typing();
                v.save(cx);
            });
        }
        if !self.tray.native.visible(w, false) {
            w.minimize_window();
        }
        cx.notify();
    }

    pub(super) fn present(&mut self, w: &Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.tray.hidden) {
            self.tray.native.visible(w, true);
        }
        cx.activate(true);
        w.activate_window();
        cx.notify();
    }

    fn tray_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        match action {
            #[cfg(target_os = "linux")]
            Action::Mapped => {
                if !self.tray.hidden {
                    w.activate_window();
                }
                return;
            }
            Action::Quit => {
                cx.quit();
                return;
            }
            Action::Online(online) => {
                self.tray.online = online;
                for tab in &self.tabs {
                    tab.update(cx, |v, cx| v.watch_indicator(online, cx));
                }
                if !online && self.tray.hidden {
                    self.present(w, cx);
                }
                self.update_tray(cx);
                return;
            }
            Action::Toggle if !self.tray.hidden => {
                self.hide_to_tray(w, cx);
                return;
            }
            Action::Open | Action::Toggle => {}
            Action::Activity => {
                if self.activity.is_none() && !self.tray.menu.accounts.is_empty() {
                    self.open_activity(w, cx);
                }
            }
            Action::Account(id) | Action::Notifications(id) | Action::Background(id) => {
                let Some(i) = self
                    .tabs
                    .iter()
                    .position(|tab| tab.entity_id().as_u64() == id && !tab.read(cx).me.is_empty())
                else {
                    return;
                };
                if matches!(action, Action::Background(_)) {
                    self.tabs[i].update(cx, |v, _| {
                        v.state.quit_on_close = !v.state.quit_on_close;
                        v.persist();
                    });
                    self.update_tray(cx);
                    return;
                }
                self.select(i, w, cx);
                if matches!(action, Action::Notifications(_)) {
                    self.tabs[i].update(cx, |v, cx| v.notification_form(false, w, cx));
                }
            }
        }
        self.present(w, cx);
    }
}
