//! Adapt the embedded Syntect profiles to Kit's semantic code styles once.
//! Syntax parsing stays with `TextView`, including clipboard and selection.
use super::{Palette, ServerTheme, color};
use gpui_kit::{
    Hsla, StyleRefinement, Styled,
    component::{
        Theme,
        highlighter::{HighlightTheme, ThemeStyle},
        text::TextViewStyle,
    },
    rgb,
};
use murmur_core::appearance::server::Code;
use std::sync::{Arc, LazyLock};
use two_face::{
    re_exports::syntect::{
        highlighting::{Color, Highlighter},
        parsing::Scope,
    },
    theme::{self, EmbeddedThemeName as Name},
};

fn ink(c: Color) -> Hsla {
    rgb(u32::from_be_bytes([0, c.r, c.g, c.b])).into()
}

fn highlight(code: Code) -> Arc<HighlightTheme> {
    static ALL: LazyLock<[Arc<HighlightTheme>; 4]> = LazyLock::new(|| {
        let set = theme::extra();
        [
            // Match Mattermost's code_theme_colors_spec.js base pairs. Use the
            // embedded Syntect profiles for per-language token accents.
            (Name::Github, 0x00ff_ffff, 0x0024_292e),
            (Name::MonokaiExtendedBright, 0x0027_2822, 0x00dd_dddd),
            (Name::SolarizedLight, 0x00fd_f6e3, 0x0058_6e75),
            (Name::SolarizedDark, 0x0000_2b36, 0x0093_a1a1),
        ]
        .map(|(name, bg, fg)| {
            let profile = set.get(name);
            let highlighter = Highlighter::new(profile);
            let mut out = if matches!(name, Name::Github | Name::SolarizedLight) {
                HighlightTheme::default_light()
            } else {
                HighlightTheme::default_dark()
            };
            let theme = Arc::make_mut(&mut out);
            name.as_name().clone_into(&mut theme.name);
            let foreground: Hsla = rgb(fg).into();
            theme.style.editor_background = Some(rgb(bg).into());
            theme.style.editor_foreground = Some(foreground);
            let style = |s: &str| -> Option<ThemeStyle> {
                let token = Scope::new(s).ok()?;
                let c = highlighter.style_for_stack(&[token]).foreground;
                let token_ink = if Some(c) == profile.settings.foreground {
                    foreground
                } else {
                    ink(c)
                };
                serde_json::from_value(serde_json::json!({"color":token_ink})).ok()
            };
            let syntax = &mut theme.style.syntax;
            syntax.comment = style("comment.line");
            syntax.comment_doc = syntax.comment;
            syntax.number = style("constant.numeric");
            syntax.boolean = style("constant.language.boolean");
            syntax.string = style("string.quoted.double");
            syntax.string_escape = style("constant.character.escape");
            syntax.string_regex = style("string.regexp");
            syntax.keyword = style("keyword.control");
            syntax.operator = style("keyword.operator");
            syntax.constant = style("constant.language");
            syntax.type_ = style("entity.name.type");
            syntax.function = style("entity.name.function");
            syntax.tag = style("entity.name.tag");
            syntax.variable = style("variable.other");
            syntax.attribute = style("entity.other.attribute-name");
            syntax.constructor = syntax.type_;
            syntax.punctuation = style("punctuation");
            out
        })
    });
    let index = match code {
        Code::GitHub => 0,
        Code::Monokai => 1,
        Code::SolarizedLight => 2,
        Code::SolarizedDark => 3,
    };
    ALL[index].clone()
}

/// The editor and wire format always use the author's original values. Resolve
/// background-dependent marks once when the active theme changes.
pub fn display_colors(original: &Palette) -> Palette {
    let mut p = *original;
    p.sidebar_text_active_border = p.sidebar_text_active_border.marker_on(p.sidebar_bg);
    p.sidebar_text_hover_bg = p.sidebar_text_hover_bg.tint_on(p.sidebar_bg);
    p.button_bg = p.button_bg.marker_on(p.center_channel_bg);
    p.mention_bg = p.mention_bg.tint_on(p.sidebar_bg);
    p.mention_highlight_bg = p.mention_highlight_bg.tint_on(p.center_channel_bg);
    p
}

pub(super) fn apply(theme: &mut Theme, remote: &ServerTheme) -> Palette {
    theme.highlight_theme = highlight(remote.code());
    let p = display_colors(remote.colors());
    let c = &mut theme.colors;
    // Search results, quotes, jump targets and Kit lists share the shell's
    // selection token. The navigation surface has its own contrast pair.
    c.sidebar_accent = c.accent;
    c.sidebar_accent_foreground = c.accent_foreground;
    c.sidebar_primary = color(p.sidebar_text_active_border);
    c.sidebar_primary_foreground = color(p.sidebar_text.readable_on(p.sidebar_text_active_border));
    c.link_hover = c.link;
    c.link_active = c.link;
    c.danger = color(p.error_text_color.readable_on(p.center_channel_bg));
    c.secondary_foreground = color(
        p.center_channel_color
            .readable_on(p.center_channel_bg.mix(p.center_channel_color, 0.06)),
    );
    buttons(theme, &p);
    p
}

/// Kit reuses a single label color for the normal, hovered and pressed
/// states. Shade the button away from its label to preserve text contrast.
fn buttons(theme: &mut Theme, p: &Palette) {
    use murmur_core::appearance::Rgb;
    let c = &mut theme.colors;
    let bg = p.button_bg;
    let label = p.button_color.readable_on(bg);
    let toward = if label.contrast(Rgb::BLACK) > label.contrast(Rgb::WHITE) {
        Rgb::BLACK
    } else {
        Rgb::WHITE
    };
    c.button_primary = color(bg);
    c.button_primary_foreground = color(label);
    c.button_primary_hover = color(bg.mix(toward, 0.1));
    c.button_primary_active = color(bg.mix(toward, 0.2));
    // Selected scopes and syntax options sit beside transparent buttons.
    // They need their own fill even if muted and background are identical.
    let secondary = p
        .center_channel_bg
        .mix(p.center_channel_color, 0.06)
        .tint_on(p.center_channel_bg);
    c.button_secondary = color(secondary);
    c.button_secondary_foreground = color(p.center_channel_color.readable_on(secondary));
}

pub fn code_style(theme: &Theme) -> TextViewStyle {
    let h = &theme.highlight_theme;
    let mut style = TextViewStyle::default();
    style.highlight_theme = h.clone();
    style.code_block = StyleRefinement::default()
        .bg(h.style.editor_background.unwrap_or(theme.muted))
        .text_color(h.style.editor_foreground.unwrap_or(theme.foreground));
    style
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collapsed_colors_keep_a_visible_selection_without_changing_shared_values()
    -> Result<(), &'static str> {
        use murmur_core::appearance::Rgb;
        let mut theme = ServerTheme::parse(r#"{"type":"Onyx"}"#)?;
        let original = theme.colors();
        let painted = display_colors(original);
        assert_eq!(&painted, original, "preserve a subtle but visible hover");

        for bg in [Rgb::WHITE, Rgb::BLACK, Rgb::from_packed(0x0077_7777)] {
            let p = theme.customize();
            p.center_channel_bg = bg;
            p.sidebar_bg = bg;
            p.sidebar_text_hover_bg = bg;
            p.sidebar_text_active_border = bg;
            p.mention_bg = bg;
            p.mention_highlight_bg = bg;
            let source = theme.share_json();
            let rendered = display_colors(theme.colors());
            let edge = rendered.sidebar_text_active_border;
            assert!(edge.contrast(bg) >= 3.);
            assert_ne!(bg.mix(edge, 0.22), bg);
            for tint in [
                rendered.sidebar_text_hover_bg,
                rendered.mention_bg,
                rendered.mention_highlight_bg,
            ] {
                assert!(tint.contrast(bg) >= 1.22);
            }
            assert_eq!(source, theme.share_json());
            assert_eq!(theme, ServerTheme::parse(&source)?);
        }
        Ok(())
    }

    #[test]
    fn code_profiles_are_distinct_and_shared() {
        let profiles = [
            (Code::GitHub, [255, 255, 255], [36, 41, 46]),
            (Code::Monokai, [39, 40, 34], [221, 221, 221]),
            (Code::SolarizedLight, [253, 246, 227], [88, 110, 117]),
            (Code::SolarizedDark, [0, 43, 54], [147, 161, 161]),
        ];
        let expected = |[r, g, b]: [u8; 3]| Some(ink(Color { r, g, b, a: 255 }));
        for (code, bg, fg) in profiles {
            let item = highlight(code);
            assert!(Arc::ptr_eq(&item, &highlight(code)));
            assert_eq!(item.style.editor_background, expected(bg));
            assert_eq!(item.style.editor_foreground, expected(fg));
            let tokens = &item.style.syntax;
            assert!(
                tokens.number.is_some()
                    && tokens.string.is_some()
                    && tokens.number != tokens.string
            );
        }
    }
}
