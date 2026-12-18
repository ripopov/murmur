//! Navigation can use a dark sidebar beside a light message surface, or vice versa.
use super::{App, Button, ButtonVariants, ElementId, Hsla, IconName, color, icon, server_colors};
use gpui_kit::{
    Styled,
    component::{ActiveTheme, button::ButtonCustomVariant},
};
use murmur_core::appearance::{Rgb, server::Palette};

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
        if let Some(p) = server_colors(cx) {
            let bg = p.sidebar_bg.mix(p.sidebar_text_active_border, 0.22);
            return view
                .bg(color(bg))
                .text_color(color(p.sidebar_text_active_color.readable_on(bg)));
        }
        view.bg(cx.theme().sidebar_accent)
            .text_color(cx.theme().sidebar_accent_foreground)
    }

    pub fn foreground(self, cx: &App, fallback: Hsla) -> Hsla {
        server_colors(cx).map_or(fallback, |p| color(self.colors(p).1))
    }

    pub fn background(self, cx: &App) -> Hsla {
        server_colors(cx).map_or(cx.theme().sidebar, |p| color(self.colors(p).0))
    }

    pub fn icon(
        self,
        cx: &App,
        id: impl Into<ElementId>,
        name: IconName,
        label: &'static str,
    ) -> Button {
        let button = icon(id, name, label);
        let Some(p) = server_colors(cx) else {
            return button;
        };
        let (_, text) = self.colors(p);
        let hover = p.sidebar_text_hover_bg;
        button.custom(
            ButtonCustomVariant::new(cx)
                .foreground(color(text))
                .hover(color(hover))
                .hover_foreground(color(text.readable_on(hover)))
                .active(color(hover)),
        )
    }

    pub fn hover<S: Styled>(self, view: S, cx: &App) -> S {
        let Some(p) = server_colors(cx) else {
            return view.bg(cx.theme().accent);
        };
        let bg = p.sidebar_text_hover_bg;
        view.bg(color(bg))
            .text_color(color(self.colors(p).1.readable_on(bg)))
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
