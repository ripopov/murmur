//! Shared local and server color fields. Kit owns the popup and validates
//! hex input. Enter on a focused field goes straight to the hex value.
use super::Murmur;
use gpui_kit::{
    AppContext, Context, Entity, Focusable, KeystrokeEvent, Window,
    component::{
        Colorize,
        color_picker::{ColorPickerEvent, ColorPickerState},
    },
};
use murmur_core::appearance::Rgb;

pub(super) type Field = (&'static str, Entity<ColorPickerState>);

pub(super) fn field(
    name: &'static str,
    initial: Rgb,
    w: &mut Window,
    cx: &mut Context<Murmur>,
    change: impl Fn(&mut Murmur, &Entity<ColorPickerState>, Rgb, &mut Context<Murmur>) + 'static,
) -> Field {
    let picker =
        cx.new(|cx| ColorPickerState::new(w, cx).default_value(crate::theme::color(initial)));
    // Kit uses the input placeholder as the accessible name of the hex
    // entry. The popup lives outside the labelled swatch's subtree.
    let input = picker.read(cx).hex_input().clone();
    input.update(cx, |field, cx| {
        field.set_placeholder(format!("{name} hex color"), w, cx);
    });
    cx.subscribe_in(&picker, w, move |v, source, e: &ColorPickerEvent, w, cx| {
        if let ColorPickerEvent::Change(Some(hsla)) = e {
            // Both formats are opaque. Keep the displayed field and the
            // serialized value in agreement, even for an RGBA paste.
            let mut opaque = *hsla;
            opaque.a = 1.;
            if hsla.a < 1. {
                source.update(cx, |p, cx| p.set_value(opaque, w, cx));
            }
            if let Ok(value) = Rgb::try_from(opaque.to_hex()) {
                change(v, source, value, cx);
            }
        }
    })
    .detach();
    (name, picker)
}

/// Return true while a picker owns the keystroke. Normal text input, selection
/// and clipboard actions belong to Kit and must bypass panel-level shortcuts.
pub(super) fn handle_key(
    fields: &[Field],
    e: &KeystrokeEvent,
    w: &mut Window,
    cx: &mut Context<Murmur>,
) -> bool {
    let key = e.keystroke.key.as_str();
    let enter = matches!(key, "enter" | "return");
    if let Some((_, picker)) = fields.iter().find(|(_, p)| p.read(cx).is_open()) {
        let input = picker.read(cx).hex_input();
        if key == "escape" {
            picker.update(cx, |p, cx| {
                if let Some(value) = p.value() {
                    p.set_value(value, w, cx);
                }
                p.set_open(false, cx);
            });
        } else if enter && input.focus_handle(cx).is_focused(w) {
            let text = input.read(cx).value();
            picker.update(cx, |p, cx| p.commit_hex(&text, w, cx));
        } else {
            return true;
        }
        if !picker.read(cx).is_open() {
            picker.focus_handle(cx).focus(w, cx);
        }
    } else if enter
        && !e.keystroke.modifiers.control
        && let Some((_, picker)) = fields
            .iter()
            .find(|(_, p)| p.focus_handle(cx).is_focused(w))
    {
        picker.update(cx, |p, cx| p.set_open(true, cx));
        // The controlled popover takes focus after the first layout. Select
        // text once that move is complete, unless the user has left the field.
        let state = picker.downgrade();
        w.on_next_frame(move |w, _| {
            w.on_next_frame(move |w, cx| {
                if let Some(state) = state.upgrade()
                    && state.read(cx).is_open()
                    && state.focus_handle(cx).contains_focused(w, cx)
                {
                    let input = state.read(cx).hex_input().clone();
                    input.update(cx, |field, cx| {
                        field.focus(w, cx);
                        field.select_all(w, cx);
                    });
                }
            });
        });
    } else {
        return false;
    }
    w.prevent_default();
    cx.stop_propagation();
    cx.notify();
    true
}
