//! Resolve stored names against installed fonts once per change. Keep the
//! unmodified desktop and monospace defaults for resets and account switches.
use super::Applied;
use gpui_kit::{
    App, Global, SharedString, Window,
    component::{ActiveTheme, Theme},
    px,
};
use murmur_core::appearance::Typography;
use std::cell::OnceCell;

struct Installed {
    choices: Vec<String>,
    interface: SharedString,
    mono: SharedString,
}
impl Global for Installed {}

pub fn families(cx: &App) -> &[String] {
    &cx.global::<Installed>().choices
}

impl Installed {
    fn new(cx: &App) -> Self {
        let mut choices = cx.text_system().all_font_names();
        choices.retain(|name| {
            !name.starts_with('.')
                && !name.starts_with('@')
                && !name.to_lowercase().contains("emoji")
                && !name.trim().is_empty()
        });
        choices.sort_by_cached_key(|n| n.to_lowercase());
        let interface =
            if cfg!(target_os = "linux") && choices.iter().any(|name| name == "Noto Sans") {
                "Noto Sans".into()
            } else {
                cx.theme().font_family.clone()
            };
        Self {
            choices,
            interface,
            mono: cx.theme().mono_font_family.clone(),
        }
    }

    fn resolve(&self, name: &str, default: &SharedString) -> SharedString {
        self.choices
            .iter()
            .find(|f| f.as_str() == name)
            .map_or_else(|| default.clone(), |family| family.clone().into())
    }
}

pub(super) struct Fonts {
    pub settings: Typography,
    interface: SharedString,
    chat: SharedString,
    mono: SharedString,
    average: OnceCell<f32>,
}

impl Fonts {
    pub fn new(settings: &Typography, cx: &mut App) -> Self {
        if !cx.has_global::<Installed>() {
            cx.set_global(Installed::new(cx));
        }
        let installed = cx.global::<Installed>();
        Self {
            settings: settings.clone(),
            interface: installed.resolve(&settings.interface.family, &installed.interface),
            chat: installed.resolve(&settings.chat.family, &installed.interface),
            mono: installed.resolve(&settings.code, &installed.mono),
            average: OnceCell::new(),
        }
    }

    pub fn apply(&self, theme: &mut Theme) {
        theme.font_family.clone_from(&self.interface);
        theme.font_size = px(f32::from(self.settings.interface.size()));
        theme.mono_font_family.clone_from(&self.mono);
        theme.mono_font_size = px(f32::from(self.settings.chat.size()));
    }
}

pub fn chat(cx: &App) -> (SharedString, gpui_kit::Pixels) {
    let fonts = &cx.global::<Applied>().fonts;
    (
        fonts.chat.clone(),
        px(f32::from(fonts.settings.chat.size())),
    )
}

pub fn measure(w: &Window, cx: &App) {
    let fonts = &cx.global::<Applied>().fonts;
    fonts.average.get_or_init(|| {
        let (family, size) = chat(cx);
        advance(w, family, size)
    });
}

pub fn preview(w: &Window, family: &str, size: gpui_kit::Pixels, cx: &App) -> (SharedString, f32) {
    let installed = cx.global::<Installed>();
    let name = installed.resolve(family, &installed.interface);
    let width = advance(w, name.clone(), size);
    (name, width)
}

fn advance(w: &Window, family: SharedString, size: gpui_kit::Pixels) -> f32 {
    // Use the reference client's mixed Latin and Cyrillic prose, including spaces.
    const SAMPLE: &str =
        "The quick brown fox jumps over the lazy dog. Съешь ещё этих мягких французских булок.";
    let mut run = w.text_style().to_run(SAMPLE.len());
    run.font.family = family;
    let width = w
        .text_system()
        .shape_line(SAMPLE.into(), size, &[run], None)
        .width;
    let count = u16::try_from(SAMPLE.chars().count()).unwrap_or(1);
    f32::from(width) / f32::from(count)
}

pub fn average(cx: &App) -> f32 {
    cx.global::<Applied>()
        .fonts
        .average
        .get()
        .copied()
        .unwrap_or(8.)
}
