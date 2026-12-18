use crate::{
    Murmur, input,
    markup::{self, Edit},
};
use gpui_kit::{
    Entity, Focusable, KeystrokeEvent, Window,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState, TextareaState},
        v_flex,
    },
    prelude::*,
};
use std::ops::Range;

pub struct Link {
    label: Entity<InputState>,
    address: Entity<InputState>,
    selection: Range<usize>,
    original: String,
    existing: bool,
}
impl Murmur {
    pub(crate) fn message_field(&self, editing: bool) -> Option<&Entity<TextareaState>> {
        if editing {
            self.tools
                .edit
                .as_ref()
                .filter(|e| !e.saving)
                .map(|e| &e.field)
        } else {
            Some(&self.composer)
        }
    }
    fn link_slot(&mut self, editing: bool) -> Option<&mut Option<Link>> {
        if editing {
            self.tools.edit.as_mut().map(|e| &mut e.link)
        } else {
            Some(&mut self.formatting.link)
        }
    }
    pub(super) fn link_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if !matches!(key, "enter" | "escape" | "k") {
            return false;
        }
        for editing in [true, false] {
            if let Some(Some(link)) = self.link_slot(editing)
                && (link.address.read(cx).focus_handle(cx).is_focused(w)
                    || link.label.read(cx).focus_handle(cx).is_focused(w))
            {
                match key {
                    "enter" => self.insert_link(editing, w, cx),
                    "escape" => self.close_link(editing, w, cx),
                    _ => return false,
                }
                return true;
            }
            if key == "k"
                && m.control
                && self
                    .message_field(editing)
                    .is_some_and(|field| field.read(cx).focus_handle(cx).is_focused(w))
            {
                return self.prompt_link(editing, m.alt, w, cx);
            }
        }
        false
    }
    pub(crate) fn prompt_link(
        &mut self,
        editing: bool,
        force: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(field) = self.message_field(editing) else {
            return false;
        };
        let field = field.read(cx);
        let selection = field.selected_range();
        let original = field.value().to_string();
        let Some(link) = markup::Link::fields(&original, selection) else {
            return false;
        };
        // Ctrl+K keeps its workspace shortcut when there is no label or link.
        if !force && link.range.is_empty() {
            return false;
        }
        let label = input("Link text", w, cx);
        let address = input("https://example.com", w, cx);
        cx.subscribe(&address, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        label.update(cx, |s, cx| s.set_value(link.label, w, cx));
        address.update(cx, |s, cx| {
            let end = link.address.len();
            s.set_value(link.address, w, cx);
            s.set_selected_range(0..end, cx);
        });
        address.read(cx).focus_handle(cx).focus(w, cx);
        if !editing {
            self.formatting.preview = false;
        }
        if let Some(slot) = self.link_slot(editing) {
            *slot = Some(Link {
                label,
                address,
                selection: link.range,
                original,
                existing: link.existing,
            });
        }
        cx.notify();
        true
    }
    fn close_link(&mut self, editing: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(slot) = self.link_slot(editing) {
            *slot = None;
        }
        if let Some(field) = self.message_field(editing) {
            field.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    fn insert_link(&mut self, editing: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.message_field(editing).cloned() else {
            return;
        };
        let Some(Some(link)) = self.link_slot(editing) else {
            return;
        };
        let Some(value) =
            markup::link(&link.label.read(cx).value(), &link.address.read(cx).value())
        else {
            self.notice = "Use an HTTP or HTTPS address without spaces or credentials";
            cx.notify();
            return;
        };
        if link.original != field.read(cx).value().as_str() {
            self.notice = "Message changed. Select the link again.";
            self.close_link(editing, w, cx);
            return;
        }
        let range = link.selection.clone();
        self.close_link(editing, w, cx);
        self.notice = "";
        self.apply_message_edit(editing, Edit::replace(range, value), w, cx);
    }
    pub(crate) fn link_form(
        &self,
        link: &Link,
        editing: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let ready = markup::link("", &link.address.read(cx).value()).is_some();
        v_flex()
            .gap_1()
            .child(Input::new(&link.label).aria_label("Link text"))
            .child(Input::new(&link.address).aria_label("Link address"))
            .child(
                h_flex()
                    .justify_end()
                    .gap_1()
                    .child(
                        Button::new("cancel-link").label("Cancel").small().on_click(
                            self.listen(cx, move |v, _, w, cx| v.close_link(editing, w, cx)),
                        ),
                    )
                    .child(
                        Button::new("insert-link")
                            .primary()
                            .disabled(!ready)
                            .label(if link.existing {
                                "Update link"
                            } else {
                                "Insert link"
                            })
                            .small()
                            .on_click(
                                self.listen(cx, move |v, _, w, cx| v.insert_link(editing, w, cx)),
                            ),
                    ),
            )
    }
}
