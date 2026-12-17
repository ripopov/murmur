//! Windows delivers tray and menu messages on GPUI's main thread. Retain the
//! tray object for exactly the lifetime of the desktop window.
use super::{Action, Menu, icon};
use async_channel::Sender;
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::Arc;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{self, CheckMenuItem, MenuEvent, MenuItem, PredefinedMenuItem},
};
use winsafe::co;

pub(super) struct Native {
    tray: Option<TrayIcon>,
}

fn picture(menu: &Menu) -> Option<Icon> {
    Icon::from_rgba(icon::pixels(menu.badge, 32)?, 32, 32).ok()
}

fn context(snapshot: &Menu) -> menu::Result<menu::Menu> {
    let menu = menu::Menu::new();
    let add = |id: &str, name: &str| {
        menu.append(&MenuItem::with_id(id, name.replace('&', "&&"), true, None))
    };
    add("open", "Open Murmur")?;
    if !snapshot.accounts.is_empty() {
        add("activity", "Activity")?;
        menu.append(&PredefinedMenuItem::separator())?;
        for (id, name) in &snapshot.accounts {
            add(&format!("account:{id}"), name)?;
        }
        if let Some(id) = snapshot.current {
            menu.append(&PredefinedMenuItem::separator())?;
            add(&format!("notifications:{id}"), "Notification settings")?;
            menu.append(&CheckMenuItem::with_id(
                format!("background:{id}"),
                "Keep running on close",
                true,
                snapshot.background,
                None,
            ))?;
        }
    }
    menu.append(&PredefinedMenuItem::separator())?;
    add("quit", "Quit Murmur")?;
    Ok(menu)
}

fn selected(id: &str) -> Option<Action> {
    Some(match id {
        "open" => Action::Open,
        "activity" => Action::Activity,
        "quit" => Action::Quit,
        _ => {
            let (name, tab) = id.split_once(':')?;
            let tab = tab.parse().ok()?;
            match name {
                "account" => Action::Account(tab),
                "notifications" => Action::Notifications(tab),
                "background" => Action::Background(tab),
                _ => return None,
            }
        }
    })
}

fn install(actions: Sender<Action>) -> Option<TrayIcon> {
    let snapshot = Menu::default();
    let tray = TrayIconBuilder::new()
        .with_menu_on_left_click(false)
        .with_menu(Box::new(context(&snapshot).ok()?))
        .with_icon(picture(&snapshot)?)
        .with_tooltip("Murmur")
        .build()
        .ok()?;
    let click = actions.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let action = match button {
                MouseButton::Left => Action::Toggle,
                MouseButton::Middle => Action::Activity,
                MouseButton::Right => return,
            };
            let _ = click.try_send(action);
        }
    }));
    let _ = actions.try_send(Action::Online(true));
    let menu = actions;
    let _ = MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        if let Some(action) = selected(event.id.as_ref()) {
            let _ = menu.try_send(action);
        }
    })));
    Some(tray)
}
impl Native {
    pub(super) fn new(actions: Sender<Action>, _w: &Window) -> Self {
        Self {
            tray: install(actions),
        }
    }
    pub(super) fn update(&self, snapshot: &Menu) {
        if let Some(tray) = &self.tray {
            if let Some(picture) = picture(snapshot) {
                let _ = tray.set_icon(Some(picture));
            }
            let _ = tray.set_tooltip(Some(format!("Murmur · {}", snapshot.description())));
            if let Ok(menu) = context(snapshot) {
                tray.set_menu(Some(Box::new(menu)));
            }
        }
    }
    pub(super) fn visible(&self, w: &Window, visible: bool) -> bool {
        let Ok(raw) = HasWindowHandle::window_handle(w) else {
            return false;
        };
        let RawWindowHandle::Win32(raw) = raw.as_raw() else {
            return false;
        };
        if self.tray.is_none() {
            return false;
        }
        let mut ok = false;
        // Match a safe HWND returned by the OS, without converting arbitrary
        // integers into handles. Never operate on another process's window.
        let _ = winsafe::EnumWindows(|hwnd| {
            if hwnd.ptr().addr() == raw.hwnd.get().cast_unsigned()
                && hwnd.GetWindowThreadProcessId().1 == std::process::id()
            {
                ok = hwnd
                    .ShowWindowAsync(if visible { co::SW::SHOW } else { co::SW::HIDE })
                    .is_ok();
            }
            true
        });
        ok
    }
}
