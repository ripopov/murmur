//! Navigation can use a dark sidebar beside a light message surface, or vice versa.
use super::{
    App, Button, ButtonVariants, ElementId, Hsla, IconName, color, icon, navigation_colors,
};
use gpui_kit::{
    Styled,
    component::{ActiveTheme, button::ButtonCustomVariant},
};
use murmur_core::appearance::{Rgb, server::Palette};

// Imported local palettes also allow a light navigation pane next to a
// dark conversation. Derive only navigation roles. Markdown, status colors,
// wallpaper and settings continue to use the original local scheme.
pub(super) fn mixed_local(scheme: &super::Scheme) -> Option<Palette> {
    let c = scheme.colors;
    if c.window == c.surface
        || [c.text, c.muted]
            .into_iter()
            .all(|ink| ink.readable_on(c.surface).contrast(c.window) >= 4.5)
    {
        return None;
    }
    let mut p = *super::ServerTheme::from_local(scheme).colors();
    p.sidebar_header_bg = c.window;
    p.sidebar_team_bar_bg = c.window;
    p.sidebar_unread_text = c.text.readable_on(c.window);
    p.sidebar_text_hover_bg = c.window.mix(c.header_text.readable_on(c.window), 0.14);
    Some(super::display_colors(&p))
}

#[derive(Clone, Copy)]
pub enum Navigation {
    Sidebar,
    Header,
    Accounts,
}

impl Navigation {
    fn colors(self, p: &Palette) -> (Rgb, Rgb) {
        let (bg, text) = match self {
            Self::Sidebar => (p.sidebar_bg, p.sidebar_text),
            Self::Header => (p.sidebar_header_bg, p.sidebar_header_text_color),
            Self::Accounts => (p.sidebar_team_bar_bg, p.sidebar_text),
        };
        (bg, text.readable_on(bg))
    }
    pub fn selected<S: Styled>(view: S, cx: &App) -> S {
        if let Some(p) = navigation_colors(cx) {
            let bg = p.sidebar_bg.mix(p.sidebar_text_active_border, 0.22);
            return view
                .bg(color(bg))
                .text_color(color(p.sidebar_text_active_color.readable_on(bg)));
        }
        view.bg(cx.theme().sidebar_accent)
            .text_color(cx.theme().sidebar_accent_foreground)
    }

    pub fn foreground(self, cx: &App, fallback: Hsla) -> Hsla {
        navigation_colors(cx).map_or(fallback, |p| color(self.colors(p).1))
    }

    pub fn background(self, cx: &App) -> Hsla {
        navigation_colors(cx).map_or(cx.theme().sidebar, |p| color(self.colors(p).0))
    }

    pub fn icon(
        self,
        cx: &App,
        id: impl Into<ElementId>,
        name: IconName,
        label: &'static str,
    ) -> Button {
        let button = icon(id, name, label);
        let Some(p) = navigation_colors(cx) else {
            return button;
        };
        let (bg, text) = self.colors(p);
        let hover = p.sidebar_text_hover_bg.tint_on(bg);
        button.custom(
            ButtonCustomVariant::new(cx)
                .foreground(color(text))
                .hover(color(hover))
                .hover_foreground(color(text.readable_on(hover)))
                .active(color(hover)),
        )
    }

    pub fn hover<S: Styled>(self, view: S, cx: &App) -> S {
        let Some(p) = navigation_colors(cx) else {
            return view.bg(cx.theme().accent);
        };
        let (bg, text) = self.colors(p);
        let hover = p.sidebar_text_hover_bg.tint_on(bg);
        view.bg(color(hover))
            .text_color(color(text.readable_on(hover)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::appearance::server::Theme;

    #[test]
    fn header_sidebar_and_account_strip_contrast_is_local_to_each_surface()
    -> Result<(), &'static str> {
        for name in ["Denim", "Sapphire", "Quartz", "Indigo", "Onyx"] {
            let mut theme = Theme::parse(&format!(r#"{{"type":"{name}"}}"#))?;
            for area in [
                Navigation::Header,
                Navigation::Sidebar,
                Navigation::Accounts,
            ] {
                let (bg, text) = area.colors(theme.colors());
                assert!(bg.contrast(text) >= 4.5);
            }
            let p = theme.customize();
            p.sidebar_header_bg = Rgb::WHITE;
            p.sidebar_header_text_color = Rgb::WHITE;
            p.sidebar_bg = Rgb::BLACK;
            p.sidebar_text = Rgb::BLACK;
            p.sidebar_team_bar_bg = Rgb::WHITE;
            let (bg, text) = Navigation::Header.colors(p);
            assert!(bg.contrast(text) >= 4.5);
            let (bg, text) = Navigation::Sidebar.colors(p);
            assert!(bg.contrast(text) >= 4.5);
            assert_eq!(Navigation::Accounts.colors(p), (Rgb::WHITE, Rgb::BLACK));
            assert_eq!(p.sidebar_text, Rgb::BLACK);
        }
        Ok(())
    }
}
