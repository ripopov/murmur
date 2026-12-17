//! Shared Kit theme for shell, overlays, inputs and controls.
use gpui_kit::{
    App, ElementId, Hsla,
    assets::IconName,
    component::{
        Theme, ThemeMode,
        button::{Button, ButtonVariants},
    },
    px, rgb,
};

pub fn icon(id: impl Into<ElementId>, name: IconName, label: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .icon(name)
        .tooltip(label)
        .accessibility_label(label)
}

pub fn apply(light: bool, cx: &mut App) {
    Theme::change(
        if light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    let tone = |dark, day| -> Hsla { rgb(if light { day } else { dark }).into() };
    #[cfg(target_os = "linux")]
    let noto = cx
        .text_system()
        .all_font_names()
        .iter()
        .any(|name| name == "Noto Sans");
    Theme::update(cx, |theme| {
        #[cfg(target_os = "linux")]
        if noto {
            theme.font_family = "Noto Sans".into();
        }
        theme.radius = px(7.);
        theme.radius_lg = px(12.);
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
        c.switch_thumb = c.primary_foreground;
        c.ring = c.primary;
        c.button_primary = c.primary;
        c.button_primary_foreground = c.primary_foreground;
        c.button_primary_hover = c.primary_hover;
        c.button_primary_active = c.primary_active;
        c.button_secondary = c.secondary;
        c.button_secondary_foreground = c.secondary_foreground;
        c.button_secondary_hover = c.secondary_hover;
        c.button_secondary_active = c.secondary_active;
        c.sidebar = tone(0x000e_1521, 0x00f4_f7fb);
        c.sidebar_border = c.border;
        c.sidebar_foreground = tone(0x00be_cbdd, 0x0038_4b62);
        c.sidebar_accent = tone(0x0016_3e44, 0x00d6_f4ef);
        c.sidebar_accent_foreground = tone(0x009d_f4e3, 0x0000_5e59);
        c.popover = c.muted;
        c.popover_foreground = c.foreground;
        c.list = c.background;
        c.list_hover = c.accent;
        c.list_active = c.sidebar_accent;
        c.list_active_border = c.primary;
        c.link = tone(0x0083_caff, 0x0000_60ad);
    });
}
