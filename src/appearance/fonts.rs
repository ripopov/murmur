//! Searchable installed fonts, independent sizes and per-account bubble layout.
use super::{Murmur, Panel, theme::fonts};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, Focusable, KeystrokeEvent, Window,
    component::{
        IndexPath,
        select::{SearchableVec, SelectEvent, SelectState},
        slider::{SliderEvent, SliderState},
    },
};
use murmur_core::appearance::{Face, Layout, Settings, Typography};

mod view;
type Families = SearchableVec<String>;
type SelectFont = Entity<SelectState<Families>>;
type Range = Entity<SliderState>;

pub(super) struct Editor {
    triggers: [FocusHandle; 3],
    interface: SelectFont,
    chat: SelectFont,
    code: SelectFont,
    ui_size: Range,
    chat_size: Range,
    columns: Range,
    bubbles: bool,
    opposite: bool,
}

const DEFAULT: &str = "Automatic";

fn family(name: &str, w: &mut Window, cx: &mut Context<Murmur>) -> SelectFont {
    let mut list = vec![DEFAULT.to_owned()];
    list.extend_from_slice(fonts::families(cx));
    if !name.is_empty() && !list.iter().any(|entry| entry == name) {
        // Preserve the requested family while this machine lacks the font.
        list.insert(1, name.to_owned());
    }
    let at = list.iter().position(|v| v == name).unwrap_or(0);
    let picker = cx.new(|cx| {
        SelectState::new(
            SearchableVec::new(list),
            Some(IndexPath::default().row(at)),
            w,
            cx,
        )
        .searchable(true)
    });
    cx.subscribe(&picker, |_, _, _: &SelectEvent<Families>, cx| cx.notify())
        .detach();
    picker
}

fn slider(value: u16, minimum: u16, maximum: u16, cx: &mut Context<Murmur>) -> Range {
    let control = cx.new(|_| {
        SliderState::new()
            .min(f32::from(minimum.min(value)))
            .max(f32::from(maximum.max(value)))
            .step(1.)
            .default_value(f32::from(value))
    });
    cx.subscribe(&control, |_, _, _: &SliderEvent, cx| cx.notify())
        .detach();
    control
}

fn selected(picker: &SelectFont, cx: &Context<Murmur>) -> String {
    picker
        .read(cx)
        .selected_value()
        .filter(|v| v.as_str() != DEFAULT)
        .cloned()
        .unwrap_or_default()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Single sliders are bounded to positive whole numbers no larger than 160"
)]
fn value(slider: &Range, cx: &Context<Murmur>) -> u16 {
    slider.read(cx).value().start().round() as u16
}

impl Editor {
    fn new(settings: &Settings, bubbles: bool, w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let fonts = &settings.typography;
        let interface = family(&fonts.interface.family, w, cx);
        let chat = family(&fonts.chat.family, w, cx);
        let code = family(&fonts.code, w, cx);
        let triggers = [&interface, &chat, &code].map(|p| p.read(cx).focus_handle(cx));
        Self {
            triggers,
            interface,
            chat,
            code,
            ui_size: slider(fonts.interface.size(), 11, 24, cx),
            chat_size: slider(fonts.chat.size(), Face::MIN, 36, cx),
            columns: slider(settings.layout.columns(), Layout::MIN, Layout::MAX, cx),
            opposite: settings.layout.opposite,
            bubbles,
        }
    }

    // Kit delegates focus from the trigger to its list while the popup is open.
    fn list_open(&self, cx: &Context<Murmur>) -> bool {
        [&self.interface, &self.chat, &self.code]
            .into_iter()
            .zip(&self.triggers)
            .any(|(picker, trigger)| picker.read(cx).focus_handle(cx) != *trigger)
    }

    fn typography(&self, cx: &Context<Murmur>) -> Typography {
        let face = |picker, slider| {
            let mut f = Face::default();
            f.family = selected(picker, cx);
            f.set_size(value(slider, cx));
            f
        };
        Typography {
            interface: face(&self.interface, &self.ui_size),
            chat: face(&self.chat, &self.chat_size),
            code: selected(&self.code, cx),
        }
    }

    fn apply(&self, panel: &mut Panel, cx: &Context<Murmur>) {
        panel.draft.typography = self.typography(cx);
        panel.draft.layout.set_columns(value(&self.columns, cx));
        panel.draft.layout.opposite = self.opposite;
        panel.bubbles = self.bubbles;
    }
}

impl Murmur {
    pub(super) fn edit_fonts(&mut self, reset: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.appearance.as_mut() {
            panel.message.clear();
            panel.pending = None;
            let controls = if reset {
                Editor::new(&Settings::default(), false, w, cx)
            } else {
                Editor::new(&panel.draft, panel.bubbles, w, cx)
            };
            panel.fonts = Some(controls);
            panel.focus.focus(w, cx);
            cx.notify();
        }
    }

    fn finish_fonts(&mut self, apply: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.appearance.as_mut()
            && let Some(editor) = f.fonts.take()
        {
            if apply {
                editor.apply(f, cx);
            }
            f.focus.focus(w, cx);
            Self::update_appearance(cx);
        }
    }

    fn set_bubbles(&mut self, bubbles: bool, cx: &mut Context<Self>) {
        if let Some(editor) = self.appearance.as_mut().and_then(|f| f.fonts.as_mut()) {
            editor.bubbles = bubbles;
            cx.notify();
        }
    }

    fn align_bubbles(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .appearance
            .as_mut()
            .and_then(|f| f.fonts.as_mut())
            .filter(|f| f.bubbles)
        {
            editor.opposite = !editor.opposite;
            cx.notify();
        }
    }

    pub(super) fn fonts_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .appearance
            .as_ref()
            .and_then(|f| f.fonts.as_ref())
            .is_some_and(|editor| editor.list_open(cx))
        {
            return;
        }
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.finish_fonts(false, w, cx),
            "enter" | "return" if m.control => self.finish_fonts(true, w, cx),
            "r" if m.control => self.edit_fonts(true, w, cx),
            "1" if m.alt => self.set_bubbles(false, cx),
            "2" if m.alt => self.set_bubbles(true, cx),
            "a" if m.alt => self.align_bubbles(cx),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
