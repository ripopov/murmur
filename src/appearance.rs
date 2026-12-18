//! Live theme preview. Only the active account supplies Kit's global palette.
mod editor;
mod exchange;
mod fonts;
mod picker;
mod server;
mod view;
use crate::{AccountEvent, Murmur, theme};
use gpui_kit::{Context, FocusHandle, Focusable, KeystrokeEvent, Window, component::ActiveTheme};
use murmur_core::appearance::{Mode, Settings};

pub struct Panel {
    focus: FocusHandle,
    draft: Settings,
    dark: bool,
    bubbles: bool,
    fonts: Option<fonts::Editor>,
    remote: Option<Box<server::Editor>>,
    editor: Option<editor::Editor>,
    message: String,
    pending: Option<murmur_core::transfer::Id>,
}

impl Murmur {
    pub fn display_settings(&self) -> &Settings {
        self.appearance
            .as_ref()
            .map_or(&self.state.appearance, |f| &f.draft)
    }

    pub fn open_appearance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.appearance.is_some() || self.me.is_empty() {
            return;
        }
        self.leave_typing();
        self.browser.popup = crate::sidebar::Popup::None;
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        let draft = self.state.appearance.clone();
        let dark = draft.mode.dark(theme::system_dark(w));
        self.appearance = Some(Panel {
            focus,
            draft,
            dark,
            bubbles: self.bubbles(),
            fonts: None,
            remote: None,
            editor: None,
            message: String::new(),
            pending: None,
        });
        cx.notify();
    }

    pub fn toggle_appearance(&mut self, cx: &mut Context<Self>) {
        self.state.appearance.follow_server = false;
        if self.notice == server::FOLLOWING {
            self.notice = "";
        }
        self.state.appearance.mode = if cx.theme().is_dark() {
            Mode::Light
        } else {
            Mode::Dark
        };
        self.persist();
        Self::update_appearance(cx);
    }

    fn update_appearance(cx: &mut Context<Self>) {
        cx.emit(AccountEvent::Label);
        cx.notify();
    }

    fn appearance_done(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.appearance.take() {
            if save {
                self.state.bubbles = Some(panel.bubbles);
                self.state.appearance = panel.draft;
                if !self.state.appearance.follow_server && self.notice == server::FOLLOWING {
                    self.notice = "";
                }
                self.for_panes(|p| p.scroll.invalidate());
                self.scroll.invalidate();
                self.persist();
            }
            w.blur(cx);
            if !self.channel.is_empty() {
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
            Self::update_appearance(cx);
        }
    }

    fn appearance_mode(&mut self, mode: Mode, w: &Window, cx: &mut Context<Self>) {
        if let Some(f) = self.appearance.as_mut() {
            f.draft.follow_server = false;
            f.draft.mode = mode;
            f.dark = mode.dark(theme::system_dark(w));
            Self::update_appearance(cx);
        }
    }

    fn appearance_class(&mut self, dark: bool, cx: &mut Context<Self>) {
        if let Some(f) = self.appearance.as_mut() {
            f.dark = dark;
            cx.notify();
        }
    }

    fn choose_palette(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(f) = self.appearance.as_mut()
            && f.draft.select(id).is_ok()
        {
            f.draft.follow_server = false;
            Self::update_appearance(cx);
        }
    }

    fn cycle_palette(&mut self, next: bool, cx: &mut Context<Self>) {
        let Some(f) = self.appearance.as_ref() else {
            return;
        };
        let choices = f.draft.choices(f.dark);
        let selected = f.draft.selected(f.dark).0;
        if let Some(i) = choices.iter().position(|(id, _)| *id == selected) {
            let at = if next { i + 1 } else { i + choices.len() - 1 } % choices.len();
            let id = choices[at].0.to_owned();
            self.choose_palette(&id, cx);
        }
    }

    fn cycle_workspace(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.appearance.as_mut() {
            panel.draft.workspace = panel.draft.workspace.next();
            cx.notify();
        }
    }

    pub fn appearance_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.appearance.as_ref().is_some_and(|f| f.remote.is_some()) {
            self.server_theme_key(e, w, cx);
            return;
        }
        if self.appearance.as_ref().is_some_and(|f| f.editor.is_some()) {
            self.palette_key(e, w, cx);
            return;
        }
        if self.appearance.as_ref().is_some_and(|f| f.fonts.is_some()) {
            self.fonts_key(e, w, cx);
            return;
        }
        let modifiers = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.appearance_done(false, w, cx),
            "enter" | "return" if modifiers.control => self.appearance_done(true, w, cx),
            "t" if modifiers.alt => self.edit_fonts(false, w, cx),
            "w" if modifiers.alt => self.cycle_workspace(cx),
            "m" if modifiers.alt => self.open_server_theme(w, cx),
            "n" if modifiers.control => self.edit_palette(true, w, cx),
            "e" if modifiers.control => self.edit_palette(false, w, cx),
            "delete" => self.remove_palette(cx),
            "c" if modifiers.control => self.copy_palette(cx),
            "v" if modifiers.control => self.paste_palette(cx),
            "o" if modifiers.control => self.import_palette(cx),
            "s" if modifiers.control => self.export_palette(cx),
            "1" if modifiers.alt => self.appearance_mode(Mode::Light, w, cx),
            "2" if modifiers.alt => self.appearance_mode(Mode::Dark, w, cx),
            "3" if modifiers.alt => self.appearance_mode(Mode::System, w, cx),
            "l" if modifiers.alt => self.appearance_class(false, cx),
            "d" if modifiers.alt => self.appearance_class(true, cx),
            "left" => self.cycle_palette(false, cx),
            "right" => self.cycle_palette(true, cx),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
