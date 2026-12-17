//! `StatusNotifierItem` and the panel menu run off GPUI's event loop. Keep
//! watching for a panel restart and immediately reveal a hidden window when
//! the watcher goes away.
use super::{Action, Menu, icon};
use async_channel::Sender;
use gpui_kit::Window;
use ksni::{
    blocking::TrayMethods,
    menu::{CheckmarkItem, MenuItem, StandardItem},
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use x11rb::protocol::xproto::ConnectionExt;

struct Item {
    actions: Sender<Action>,
    menu: Menu,
    online: AtomicBool,
    pictures: Vec<ksni::Icon>,
}
impl Item {
    fn send(&self, action: Action) {
        let _ = self.actions.try_send(action);
    }
    fn button(label: &str, action: Action) -> MenuItem<Self> {
        StandardItem {
            label: label.replace('_', "__"),
            activate: Box::new(move |v: &mut Self| v.send(action)),
            ..Default::default()
        }
        .into()
    }
    fn refresh(&mut self, menu: Menu) {
        if self.pictures.is_empty() || self.menu.badge != menu.badge {
            self.pictures = [16, 22, 24, 32, 48, 64]
                .into_iter()
                .filter_map(|size| {
                    let mut data = icon::pixels(menu.badge, size)?;
                    for pixel in data.as_chunks_mut::<4>().0 {
                        pixel.rotate_right(1);
                    }
                    Some(ksni::Icon {
                        width: size.into(),
                        height: size.into(),
                        data,
                    })
                })
                .collect();
        }
        self.menu = menu;
    }
}
impl Drop for Item {
    fn drop(&mut self) {
        self.send(Action::Online(false));
    }
}
impl ksni::Tray for Item {
    fn id(&self) -> String {
        "io.github.ripopov.Murmur".into()
    }
    fn title(&self) -> String {
        "Murmur".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pictures.clone()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.title(),
            description: self.menu.description(),
            ..Default::default()
        }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Action::Toggle);
    }
    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        self.send(Action::Activity);
    }
    fn watcher_online(&self) {
        self.online.store(true, Ordering::Release);
        self.send(Action::Online(true));
    }
    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        self.online.store(false, Ordering::Release);
        self.send(Action::Online(false));
        true
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut items = vec![Self::button("Open Murmur", Action::Open)];
        if !self.menu.accounts.is_empty() {
            items.push(Self::button("Activity", Action::Activity));
            items.push(MenuItem::Separator);
            items.extend(
                self.menu
                    .accounts
                    .iter()
                    .map(|(id, label)| Self::button(label, Action::Account(*id))),
            );
            if let Some(id) = self.menu.current {
                items.push(MenuItem::Separator);
                items.push(Self::button(
                    "Notification settings",
                    Action::Notifications(id),
                ));
                items.push(
                    CheckmarkItem {
                        label: "Keep running on close".into(),
                        checked: self.menu.background,
                        activate: Box::new(move |v: &mut Self| v.send(Action::Background(id))),
                        ..Default::default()
                    }
                    .into(),
                );
            }
        }
        items.push(MenuItem::Separator);
        items.push(Self::button("Quit Murmur", Action::Quit));
        items
    }
}

enum Update {
    Menu(Menu),
    Visible(bool),
}
pub(super) struct Native {
    tx: Sender<Update>,
    x11: Arc<AtomicBool>,
}

fn window_id(w: &Window) -> Option<u32> {
    match HasWindowHandle::window_handle(w).ok()?.as_raw() {
        RawWindowHandle::Xcb(raw) => Some(raw.window.get()),
        RawWindowHandle::Xlib(raw) => u32::try_from(raw.window).ok(),
        _ => None,
    }
}

fn run(
    actions: &Sender<Action>,
    inbox: &async_channel::Receiver<Update>,
    id: Option<u32>,
    ready: &AtomicBool,
) {
    let mut item = Item {
        actions: actions.clone(),
        menu: Menu::default(),
        online: AtomicBool::new(true),
        pictures: vec![],
    };
    item.refresh(Menu::default());
    let Ok(handle) = item.assume_sni_available(true).spawn() else {
        return;
    };
    let display = id.and_then(|id| x11rb::connect(None).ok().map(|(conn, _)| (conn, id)));
    ready.store(display.is_some(), Ordering::Release);
    handle.update(|v| v.send(Action::Online(v.online.load(Ordering::Acquire))));
    while let Ok(update) = inbox.recv_blocking() {
        match update {
            Update::Menu(menu) => {
                if handle.update(|v| v.refresh(menu)).is_none() {
                    break;
                }
            }
            Update::Visible(visible) => {
                if let Some((conn, id)) = &display {
                    let result = if visible {
                        conn.map_window(*id)
                    } else {
                        conn.unmap_window(*id)
                    };
                    if !result.is_ok_and(|request| request.check().is_ok()) {
                        ready.store(false, Ordering::Release);
                        let _ = actions.try_send(Action::Online(false));
                    } else if visible {
                        let _ = actions.try_send(Action::Mapped);
                    }
                }
            }
        }
    }
    handle.shutdown().wait();
}

impl Native {
    pub(super) fn new(actions: Sender<Action>, w: &Window) -> Self {
        let id = window_id(w);
        let (tx, inbox) = async_channel::unbounded();
        let x11 = Arc::new(AtomicBool::default());
        let ready = x11.clone();
        let _ = std::thread::Builder::new()
            .name("murmur-tray".into())
            .spawn(move || run(&actions, &inbox, id, &ready));
        Self { tx, x11 }
    }
    pub(super) fn update(&self, menu: &Menu) {
        let _ = self.tx.try_send(Update::Menu(menu.clone()));
    }
    pub(super) fn visible(&self, _w: &Window, visible: bool) -> bool {
        self.x11.load(Ordering::Acquire) && self.tx.try_send(Update::Visible(visible)).is_ok()
    }
}
