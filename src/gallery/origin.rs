//! Previews stay in the window where the attachment was selected. A detached
//! thread can belong to a different account than the selected main tab.
use super::Gallery;
use crate::Murmur;
use gpui_kit::{AnyWindowHandle, Context, EntityId, FocusHandle, Focusable, Window};

#[derive(Clone)]
pub struct Origin {
    window: AnyWindowHandle,
    pane: Option<EntityId>,
    detached: bool,
    focus: Option<FocusHandle>,
}

impl Origin {
    pub fn restore(self, w: &mut Window, cx: &mut Context<Murmur>) {
        if self.window == w.window_handle() {
            if let Some(focus) = self.focus {
                focus.focus(w, cx);
            } else {
                w.blur(cx);
            }
        } else if self.detached
            && let Some(focus) = self.focus
        {
            let _ = self
                .window
                .update(cx, |_, target, cx| focus.focus(target, cx));
        }
    }
}

impl Gallery {
    pub fn visible(&self, w: &Window) -> bool {
        self.open()
            && self
                .origin
                .as_ref()
                .is_some_and(|o| o.window == w.window_handle())
    }
    pub fn pane(&self) -> Option<EntityId> {
        self.origin.as_ref()?.pane
    }
    pub fn detached(&self) -> bool {
        self.origin.as_ref().is_some_and(|o| o.detached)
    }
    pub fn retire(&mut self, handle: AnyWindowHandle) {
        if self.origin.as_ref().is_some_and(|o| o.window == handle) {
            self.close();
        }
    }
}

impl Murmur {
    pub(super) fn begin_gallery(&mut self, w: &Window, cx: &Context<Self>) {
        self.gallery.close();
        self.gallery.origin = Some(Origin {
            window: w.window_handle(),
            pane: self.panes.scoped.then(|| self.composer.entity_id()),
            detached: self.in_window(),
            focus: if self.archive.is_some() || self.bookmarks.open && !self.panes.scoped {
                None
            } else if self.tools.feed.query.is_some() {
                Some(self.search.read(cx).focus_handle(cx))
            } else {
                Some(self.composer.read(cx).focus_handle(cx))
            },
        });
    }
    pub fn return_from_gallery(
        &self,
        origin: Option<Origin>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(source) = origin
            && (source.detached || self.foreground.get() && !self.dialog_open())
        {
            source.restore(w, cx);
        }
        cx.notify();
    }
}
