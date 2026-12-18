//! Adapt the embedded Syntect profiles to Kit's semantic code styles once.
//! Syntax parsing stays with `TextView`, including clipboard and selection.
use super::{ServerTheme, color};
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
            Name::Github,
            Name::MonokaiExtendedBright,
            Name::SolarizedLight,
            Name::SolarizedDark,
        ]
        .map(|name| {
            let profile = set.get(name);
            let highlighter = Highlighter::new(profile);
            let mut out = if matches!(name, Name::Github | Name::SolarizedLight) {
                HighlightTheme::default_light()
            } else {
                HighlightTheme::default_dark()
            };
            let theme = Arc::make_mut(&mut out);
            name.as_name().clone_into(&mut theme.name);
            theme.style.editor_background = profile.settings.background.map(ink);
            theme.style.editor_foreground = profile.settings.foreground.map(ink);
            let style = |s: &str| -> Option<ThemeStyle> {
                let token = Scope::new(s).ok()?;
                let c = highlighter.style_for_stack(&[token]).foreground;
                serde_json::from_value(serde_json::json!({"color":ink(c)})).ok()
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

pub(super) fn apply(theme: &mut Theme, remote: &ServerTheme) {
    theme.highlight_theme = highlight(remote.code());
    let p = remote.colors();
    let c = &mut theme.colors;
    // Search results, quotes, jump targets and Kit lists share the shell's
    // selection token. The navigation surface has its own contrast pair.
    c.sidebar_accent = c.accent;
    c.sidebar_accent_foreground = c.accent_foreground;
    c.sidebar_primary = color(p.sidebar_text_active_border);
    c.sidebar_primary_foreground = color(p.sidebar_text);
    c.link_hover = c.link;
    c.link_active = c.link;
    c.danger = color(p.error_text_color.readable_on(p.center_channel_bg));
    c.secondary_foreground = color(
        p.center_channel_color
            .readable_on(p.center_channel_bg.mix(p.center_channel_color, 0.06)),
    );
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
    fn code_profiles_are_distinct_and_shared() {
        let profiles = [
            Code::GitHub,
            Code::Monokai,
            Code::SolarizedLight,
            Code::SolarizedDark,
        ];
        let mut loaded = Vec::new();
        for code in profiles {
            let item = highlight(code);
            assert!(Arc::ptr_eq(&item, &highlight(code)));
            assert!(item.style.editor_foreground.is_some());
            let bg = item.style.editor_background;
            assert!(bg.is_some() && !loaded.contains(&bg));
            loaded.push(bg);
            let tokens = &item.style.syntax;
            assert!(
                tokens.number.is_some()
                    && tokens.string.is_some()
                    && tokens.number != tokens.string
            );
        }
    }
}
