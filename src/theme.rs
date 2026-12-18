//! Shared Kit theme for shell, overlays, inputs and controls.
pub mod fonts;
mod navigation;
mod server;
use gpui_kit::{
    App, ElementId, Hsla,
    assets::IconName,
    component::{
        Theme, ThemeMode,
        button::{Button, ButtonVariants},
    },
    px, rgb,
};
use murmur_core::appearance::server::{Palette, Theme as ServerTheme};
pub use navigation::Navigation;
pub use server::{code_style, display_colors};

pub fn icon(id: impl Into<ElementId>, name: IconName, label: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .icon(name)
        .tooltip(label)
        .accessibility_label(label)
}

use murmur_core::appearance::{Rgb, Scheme, Settings};

struct Applied {
    id: String,
    scheme: Scheme,
    fonts: fonts::Fonts,
    server: Option<ServerTheme>,
    navigation: Option<Palette>,
}
impl gpui_kit::Global for Applied {}

pub fn active(cx: &App) -> &Scheme {
    &cx.global::<Applied>().scheme
}

/// Non-navigation surfaces that normally use the sidebar as a neutral tint.
pub fn panel(cx: &App) -> Hsla {
    use gpui_kit::component::ActiveTheme as _;
    if server_colors(cx).is_some() {
        cx.theme().muted
    } else if navigation_colors(cx).is_some() {
        cx.theme().background
    } else {
        cx.theme().sidebar
    }
}

pub fn system_dark(window: &gpui_kit::Window) -> bool {
    ThemeMode::from(window.appearance()).is_dark()
}

pub fn color(value: Rgb) -> Hsla {
    rgb(value.packed()).into()
}

pub fn server_colors(cx: &App) -> Option<&Palette> {
    let applied = cx.global::<Applied>();
    applied.server.as_ref()?;
    applied.navigation.as_ref()
}

pub fn navigation_colors(cx: &App) -> Option<&Palette> {
    cx.global::<Applied>().navigation.as_ref()
}

pub fn apply(settings: &Settings, server: Option<ServerTheme>, system_dark: bool, cx: &mut App) {
    let remote = server.as_ref().map(ServerTheme::scheme);
    let (id, scheme) = remote.as_ref().map_or_else(
        || settings.resolve(system_dark),
        |theme| ("mattermost", theme),
    );
    if cx.try_global::<Applied>().is_some_and(|a| {
        a.id == id
            && a.scheme == *scheme
            && a.fonts.settings == settings.typography
            && a.server == server
    }) {
        return;
    }
    let light = !scheme.dark;
    let fonts = fonts::Fonts::new(&settings.typography, cx);
    Theme::change(
        if light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    let navigation = Theme::update(cx, |theme| {
        fonts.apply(theme);
        theme.radius = px(7.);
        theme.radius_lg = px(12.);
        configure(theme, id, scheme, server.as_ref())
    });
    cx.set_global(Applied {
        id: id.to_owned(),
        scheme: scheme.clone(),
        server,
        navigation,
        fonts,
    });
}

fn configure(
    theme: &mut Theme,
    id: &str,
    scheme: &Scheme,
    server: Option<&ServerTheme>,
) -> Option<Palette> {
    surfaces(theme, id, scheme);
    let c = &mut theme.colors;
    c.switch_thumb = c.primary_foreground;
    c.button_primary = c.primary;
    c.button_primary_foreground = c.primary_foreground;
    c.button_primary_hover = c.primary_hover;
    c.button_primary_active = c.primary_active;
    c.button_secondary = c.secondary;
    c.button_secondary_foreground = c.secondary_foreground;
    c.button_secondary_hover = c.secondary_hover;
    c.button_secondary_active = c.secondary_active;
    let navigation = server.map_or_else(
        || navigation::mixed_local(scheme),
        |t| Some(server::apply(theme, t)),
    );
    let c = &mut theme.colors;
    c.sidebar_border = c.border;
    c.popover = c.muted;
    c.popover_foreground = c.secondary_foreground;
    c.list = c.background;
    c.list_hover = c.accent;
    c.list_active = c.sidebar_accent;
    // A standalone highlight must contrast with the surface. A glyph on
    // the highlight (the team initial, for example) needs a separate check.
    let highlight = scheme.colors.accent.readable_on(scheme.colors.surface);
    c.primary = color(highlight);
    c.primary_foreground = color(scheme.colors.accent_text.readable_on(highlight));
    c.ring = c.primary;
    c.list_active_border = c.primary;
    navigation
}

fn surfaces(theme: &mut Theme, id: &str, scheme: &Scheme) {
    let light = !scheme.dark;
    let tone = |dark, day| -> Hsla { rgb(if light { day } else { dark }).into() };
    let c = &mut theme.colors;
    c.background = tone(0x0013_1c29, 0x00ff_ffff);
    c.foreground = tone(0x00ed_f2fa, 0x0016_2232);
    c.muted = tone(0x001d_2939, 0x00f0_f4f9);
    c.muted_foreground = tone(0x00a3_b4cb, 0x0052_6379);
    c.border = tone(0x002c_3a4d, 0x00d9_e1eb);
    c.input = tone(0x0038_495f, 0x00c5_d0de);
    c.accent = tone(0x0026_354b, 0x00e5_ecf4);
    c.accent_foreground = c.foreground;
    c.secondary = c.muted;
    c.secondary_foreground = c.foreground;
    c.secondary_hover = c.accent;
    c.secondary_active = c.border;
    c.primary = tone(0x005e_e1cd, 0x0000_746b);
    c.primary_hover = tone(0x0085_efdb, 0x0000_655e);
    c.primary_active = tone(0x003a_d1ba, 0x0000_534d);
    c.primary_foreground = tone(0x000b_2730, 0x00ff_ffff);
    c.switch = tone(0x0075_8ca6, 0x006e_8199);
    c.sidebar = tone(0x000e_1521, 0x00f4_f7fb);
    c.sidebar_foreground = tone(0x00be_cbdd, 0x0038_4b62);
    c.sidebar_accent = tone(0x0016_3e44, 0x00d6_f4ef);
    c.sidebar_accent_foreground = tone(0x009d_f4e3, 0x0000_5e59);
    c.link = tone(0x0083_caff, 0x0000_60ad);
    if !id.starts_with("murmur-") {
        let p = scheme.colors;
        let surface = p.surface;
        let active = p.window.mix(p.accent, 0.25);
        c.background = color(surface);
        c.foreground = color(p.text.readable_on(surface));
        c.muted = color(p.header);
        c.muted_foreground = color(p.muted.readable_on(surface));
        c.border = color(p.divider.tint_on(surface));
        c.input = color(p.divider.mix(p.text, 0.15).tint_on(surface));
        let hover = surface.mix(p.accent, 0.16).tint_on(surface);
        c.accent = color(hover);
        c.accent_foreground = color(p.text.readable_on(hover));
        c.secondary = c.muted;
        c.secondary_foreground = color(p.header_text.readable_on(p.header));
        c.secondary_hover = c.accent;
        c.secondary_active = c.border;
        c.primary = color(p.accent);
        c.primary_hover = color(p.accent.mix(p.text, 0.1));
        c.primary_active = color(p.accent.mix(p.text, 0.2));
        c.primary_foreground = color(p.accent_text.readable_on(p.accent));
        c.switch = color(p.placeholder);
        c.sidebar = color(p.window);
        c.sidebar_foreground = color(p.header_text.readable_on(p.window));
        c.sidebar_accent = color(active);
        c.sidebar_accent_foreground = color(p.text.readable_on(active));
        c.link = color(p.link.readable_on(surface));
    }
}

/// A single DPI-scaled alpha mask lives in GPUI's sprite atlas. The canvas
/// is fixed to the viewport so neither scrolling nor history length adds tiles.
pub fn wallpaper(scheme: &Scheme, sample: bool) -> impl gpui_kit::IntoElement + use<> {
    use gpui_kit::{Bounds, ContentMask, Styled, TransformationMatrix, canvas, point, size};
    const DATA: &[u8] = include_bytes!("../assets/chat-pattern.svg");
    let ink = color(scheme.colors.text).opacity(scheme.chat.pattern_opacity.clamp(0., 1.));
    let side = px(if sample { 320. } else { 640. });
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            if ink.a <= 0. {
                return;
            }
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut y = bounds.top();
                while y < bounds.bottom() {
                    let mut x = bounds.left();
                    while x < bounds.right() {
                        let tile = Bounds::new(point(x, y), size(side, side));
                        let _ = window.paint_svg(
                            tile,
                            "murmur-chat-pattern.svg".into(),
                            Some(DATA),
                            TransformationMatrix::unit(),
                            ink,
                            cx,
                        );
                        x += side;
                    }
                    y += side;
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::Colorize;

    #[test]
    fn button_and_standalone_highlight_contrast_use_the_actual_background()
    -> Result<(), &'static str> {
        for name in ["Denim", "Sapphire", "Quartz", "Indigo", "Onyx"] {
            let mut remote = ServerTheme::parse(&format!(r#"{{"type":"{name}"}}"#))?;
            for equal in [false, true] {
                if equal {
                    let p = remote.customize();
                    p.button_bg = p.center_channel_bg;
                    p.button_color = p.button_bg;
                    p.center_channel_color = p.center_channel_bg;
                    p.sidebar_text = p.sidebar_text_active_border;
                }
                let mut theme = Theme::default();
                let navigation =
                    configure(&mut theme, "mattermost", &remote.scheme(), Some(&remote));
                assert!(navigation.is_some());
                let c = &theme.colors;
                if !equal {
                    assert_eq!(color(remote.colors().button_bg), c.button_primary);
                }
                let bg = remote.colors().center_channel_bg;
                assert!(Rgb::try_from(c.button_primary.to_hex())?.contrast(bg) >= 3.);
                if equal {
                    for tint in [c.border, c.input, c.button_secondary, c.accent] {
                        assert!(Rgb::try_from(tint.to_hex())?.contrast(bg) >= 1.04);
                    }
                }
                for (fg, bg) in [
                    (c.primary, c.background),
                    (c.primary_foreground, c.primary),
                    (c.button_primary_foreground, c.button_primary),
                    (c.button_primary_foreground, c.button_primary_hover),
                    (c.button_primary_foreground, c.button_primary_active),
                    (c.button_secondary_foreground, c.button_secondary),
                    (c.accent_foreground, c.accent),
                    (c.sidebar_primary_foreground, c.sidebar_primary),
                    (c.sidebar_accent_foreground, c.sidebar_accent),
                    (c.sidebar_foreground, c.sidebar),
                    (c.popover_foreground, c.popover),
                ] {
                    let ink = Rgb::try_from(fg.to_hex())?;
                    let surface = Rgb::try_from(bg.to_hex())?;
                    assert!(ink.contrast(surface) >= 4.5, "{name} {ink} on {surface}");
                }
            }
        }
        Ok(())
    }
}
