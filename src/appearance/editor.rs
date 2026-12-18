//! Palette controls own a tentative copy. Only Apply changes the parent draft.
use super::{Murmur, Panel, theme::color};
use gpui_kit::AppContext;
use gpui_kit::{
    Context, Entity, Focusable, KeystrokeEvent, Window,
    component::{
        Colorize,
        color_picker::{ColorPickerEvent, ColorPickerState},
        input::InputState,
        slider::{SliderEvent, SliderState, SliderValue},
    },
};
use murmur_core::appearance::{Rgb, Scheme};

type Role = (&'static str, fn(&mut Scheme) -> &mut Rgb);
const ROLES: &[Role] = &[
    ("Sidebar", |s| &mut s.colors.window),
    ("Surface", |s| &mut s.colors.surface),
    ("Header", |s| &mut s.colors.header),
    ("Header text", |s| &mut s.colors.header_text),
    ("Text", |s| &mut s.colors.text),
    ("Muted text", |s| &mut s.colors.muted),
    ("Placeholder", |s| &mut s.colors.placeholder),
    ("Link", |s| &mut s.colors.link),
    ("Accent", |s| &mut s.colors.accent),
    ("Accent text", |s| &mut s.colors.accent_text),
    ("Divider", |s| &mut s.colors.divider),
    ("Avatar", |s| &mut s.colors.avatar),
    ("Conversation", |s| &mut s.chat.background),
    ("Incoming", |s| &mut s.chat.incoming),
    ("Outgoing", |s| &mut s.chat.outgoing),
];

pub(super) struct Editor {
    target: Option<String>,
    pub palette: Scheme,
    pub name: Entity<InputState>,
    pub controls: Vec<(&'static str, Entity<ColorPickerState>)>,
    pub opacity: Entity<SliderState>,
}

impl Editor {
    fn new(
        target: Option<String>,
        mut palette: Scheme,
        w: &mut Window,
        cx: &mut Context<Murmur>,
    ) -> Self {
        let name = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("Palette name")
                .default_value(palette.name.clone())
        });
        let mut controls = Vec::with_capacity(ROLES.len());
        for &(title, role) in ROLES {
            let initial = color(*role(&mut palette));
            let picker = cx.new(|cx| ColorPickerState::new(w, cx).default_value(initial));
            cx.subscribe(&picker, move |v, source, e: &ColorPickerEvent, cx| {
                if let Some(editor) = v.appearance.as_mut().and_then(|f| f.editor.as_mut())
                    && editor.controls.iter().any(|(_, p)| p == &source)
                    && let ColorPickerEvent::Change(Some(hsla)) = e
                {
                    let mut opaque = *hsla;
                    opaque.a = 1.;
                    if let Ok(value) = Rgb::try_from(opaque.to_hex()) {
                        *role(&mut editor.palette) = value;
                        cx.notify();
                    }
                }
            })
            .detach();
            controls.push((title, picker));
        }
        let opacity = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(palette.chat.pattern_opacity * 100.)
        });
        cx.subscribe(&opacity, |v, source, e: &SliderEvent, cx| {
            if let Some(editor) = v.appearance.as_mut().and_then(|f| f.editor.as_mut())
                && source == editor.opacity
                && let SliderEvent::Change(SliderValue::Single(level)) = e
            {
                editor.palette.chat.pattern_opacity = level.clamp(0., 100.) / 100.;
                cx.notify();
            }
        })
        .detach();
        name.read(cx).focus_handle(cx).focus(w, cx);
        Self {
            target,
            palette,
            name,
            controls,
            opacity,
        }
    }
    pub fn value(&self, cx: &Context<Murmur>) -> Scheme {
        let mut palette = self.palette.clone();
        self.name
            .read(cx)
            .value()
            .trim()
            .clone_into(&mut palette.name);
        palette
    }
    pub const fn copy_only(&self) -> bool {
        self.target.is_none()
    }
    pub fn picker_open(&self, cx: &Context<Murmur>) -> bool {
        self.controls
            .iter()
            .any(|(_, picker)| picker.read(cx).is_open())
    }
}

impl Panel {
    pub fn editable(&self) -> bool {
        !self.draft.selected(self.dark).0.starts_with("murmur-")
    }
    pub fn action(&self) -> Option<&'static str> {
        let id = self.draft.selected(self.dark).0;
        self.draft
            .customized(id)
            .then_some(if id.starts_with("custom-") {
                "Delete"
            } else {
                "Reset"
            })
    }
}

impl Murmur {
    pub(super) fn edit_palette(&mut self, copy: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.appearance.as_mut() else {
            return;
        };
        let (id, source) = f.draft.selected(f.dark);
        let mut palette = source.clone();
        let target = if copy || !f.editable() {
            palette.name.push_str(" copy");
            None
        } else {
            Some(id.to_owned())
        };
        f.message.clear();
        f.pending = None;
        f.editor = Some(Editor::new(target, palette, w, cx));
        cx.notify();
    }

    pub(super) fn finish_palette(
        &mut self,
        apply: bool,
        copy: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self.appearance.as_mut() else {
            return;
        };
        let Some(edit) = f.editor.as_ref() else {
            return;
        };
        if apply {
            let palette = edit.value(cx);
            let dark = palette.dark;
            let target = if copy { None } else { edit.target.as_deref() };
            if let Err(e) = f.draft.save_palette(target, palette) {
                f.message = e.into();
                cx.notify();
                return;
            }
            f.draft.follow_server = false;
            f.dark = dark;
        }
        f.editor = None;
        f.pending = None;
        f.message.clear();
        f.focus.focus(w, cx);
        Self::update_appearance(cx);
    }

    pub(super) fn remove_palette(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.appearance.as_mut()
            && f.action().is_some()
        {
            let id = f.draft.selected(f.dark).0.to_owned();
            f.draft.remove(&id);
            "Palette removed from the preview. Cancel to undo.".clone_into(&mut f.message);
            Self::update_appearance(cx);
        }
    }

    pub(super) fn palette_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.appearance.as_ref().and_then(|f| f.editor.as_ref()) else {
            return;
        };
        if editor.picker_open(cx) {
            return;
        }
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.finish_palette(false, false, w, cx),
            "enter" | "return" if m.control => self.finish_palette(true, m.shift, w, cx),
            "s" if m.control => self.export_palette(cx),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
