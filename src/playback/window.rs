//! Use the same Deck in the chat and in a GPUI Kit window. Closing the
//! original account also disposes the separate window, even while paused.
use super::{Action, Deck, Murmur};
use crate::theme::icon;
use gpui_kit::{
    AnyWindowHandle, Bounds, EventEmitter, Subscription, WeakEntity, Window, WindowBounds,
    WindowOptions,
    assets::IconName as I,
    component::{
        Sizable, h_flex,
        menu::{ContextMenuExt, PopupMenuItem},
    },
    div,
    prelude::*,
    px, size,
};
use murmur_core::Attachment;
use std::time::Duration;

pub(super) struct Resize;
impl EventEmitter<Resize> for Deck {}
pub(super) struct Stage {
    pub file: Attachment,
    owner: WeakEntity<Murmur>,
    lifetime: async_channel::Receiver<()>,
    opening: bool,
    pub window: Option<AnyWindowHandle>,
    _closed: Subscription,
    keys: Option<Subscription>,
}
impl Stage {
    pub fn new(
        file: Attachment,
        owner: WeakEntity<Murmur>,
        lifetime: async_channel::Receiver<()>,
        cx: &Context<Deck>,
    ) -> Self {
        let weak = cx.weak_entity();
        let closed = cx.on_window_closed(move |cx, id| {
            let _ = weak.update(cx, |v, cx| {
                if v.stage
                    .window
                    .is_some_and(|handle| handle.window_id() == id)
                {
                    v.stage.window = None;
                    v.stage.keys = None;
                    cx.emit(Resize);
                    cx.notify();
                }
            });
        });
        Self {
            file,
            owner,
            lifetime,
            window: None,
            opening: false,
            _closed: closed,
            keys: None,
        }
    }
}
impl Deck {
    fn save(&self, cx: &mut Context<Self>) {
        if !self.stage.lifetime.is_closed() {
            let _ = self
                .stage
                .owner
                .update(cx, |v, cx| v.choose_destination(&self.stage.file, cx));
        }
    }
    fn keys(&mut self, key: &gpui_kit::KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let mods = key.keystroke.modifiers;
        match key.keystroke.key.as_str() {
            "escape" if w.is_fullscreen() => w.toggle_fullscreen(),
            "escape" => w.remove_window(),
            "f11" | "f" => w.toggle_fullscreen(),
            "s" if mods.control => self.save(cx),
            "space" => self.command(Action::Toggle),
            k @ ("left" | "right") => {
                let Some(p) = self.position else { return };
                let step = Duration::from_secs(5);
                let target = if k == "left" {
                    p.elapsed.saturating_sub(step)
                } else {
                    p.elapsed.saturating_add(step)
                };
                self.command(Action::Seek(p.duration.map_or(target, |d| target.min(d))));
            }
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
    fn placed(&mut self, w: &Window, cx: &mut Context<Self>) {
        let handle = w.window_handle();
        self.stage.opening = false;
        self.stage.window = Some(handle);
        let weak = cx.weak_entity();
        self.stage.keys = Some(cx.intercept_keystrokes(move |e, w, cx| {
            if w.window_handle() == handle {
                let _ = weak.update(cx, |v, cx| v.keys(e, w, cx));
            }
        }));
        cx.emit(Resize);
        cx.notify();
    }
    pub(super) fn expand(&mut self, cx: &mut Context<Self>) {
        if let Some(window) = self.stage.window {
            let _ = window.update(cx, |_, w, cx| {
                cx.activate(true);
                w.activate_window();
            });
            return;
        }
        if self.stage.opening {
            return;
        }
        self.stage.opening = true;
        let view = cx.entity();
        let options = WindowOptions {
            app_id: Some("io.github.ripopov.Murmur".into()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(920.), px(606.)),
                cx,
            ))),
            ..Default::default()
        };
        let open = gpui_kit::open_window(options, cx, move |w, cx| {
            w.set_window_title("Murmur · Media");
            view.update(cx, |v, cx| v.placed(w, cx));
            view
        });
        let lifetime = self.stage.lifetime.clone();
        cx.spawn(async move |this, cx| match open.await {
            Err(_) => {
                let _ = this.update(cx, |v, cx| {
                    v.stage.opening = false;
                    v.status = Some("Cannot open a separate window.");
                    cx.notify();
                });
            }
            Ok((window, _)) => {
                if lifetime.is_closed() {
                    let _ = window.update(cx, |_, w, _| w.remove_window());
                }
            }
        })
        .detach();
    }
    pub(super) fn header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(self.stage.file.name.clone()),
            )
            .child(
                icon("save-media", I::Download, "Save as (Ctrl+S)")
                    .small()
                    .on_click(cx.listener(|v, _, _, cx| v.save(cx))),
            )
            .child(
                icon("full-media", I::Maximize, "Toggle fullscreen (F11)")
                    .small()
                    .on_click(|_, w, _| w.toggle_fullscreen()),
            )
            .child(
                icon("back-media", I::X, "Return to conversation (Esc)")
                    .small()
                    .on_click(|_, w, _| w.remove_window()),
            )
    }
    pub(super) fn screen(&self, popped: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        div()
            .id("playback-frame")
            .relative()
            .w_full()
            .when(!popped, |d| d.h(px(284.)))
            .when(popped, |d| d.flex_1().min_h_0())
            .bg(gpui_kit::black())
            .rounded_md()
            .overflow_hidden()
            .cursor_pointer()
            .aria_label("Video. Double-click to expand")
            .when_some(self.picture.clone(), |d, image| {
                d.child(
                    gpui_kit::img(image)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Contain),
                )
            })
            .on_click(cx.listener(move |v, e: &gpui_kit::ClickEvent, w, cx| {
                if e.click_count() == 2 {
                    if popped {
                        w.toggle_fullscreen();
                    } else {
                        v.expand(cx);
                    }
                }
            }))
            .context_menu(move |menu, _, _| {
                let save = weak.clone();
                menu.item(PopupMenuItem::new("Save as…").icon(I::Download).on_click(
                    move |_, _, cx| {
                        let _ = save.update(cx, |v, cx| v.save(cx));
                    },
                ))
            })
    }
}
