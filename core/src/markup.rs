//! Byte ranges in a UTF-8 draft. Each operation is a single undoable replacement.
mod enter;
mod links;
mod rich;
pub(crate) use enter::Lines;
pub use enter::{Enter, SendKey};
pub use links::{Link, link, paste};
pub use rich::formatted;
use std::ops::Range;

pub struct Edit {
    pub remove: Range<usize>,
    pub text: String,
    pub select: Range<usize>,
}
impl Edit {
    #[must_use]
    pub const fn replace(remove: Range<usize>, text: String) -> Self {
        let end = remove.start + text.len();
        Self {
            remove,
            text,
            select: end..end,
        }
    }
    fn wrap(body: &str, remove: Range<usize>, left: &str, right: &str) -> Self {
        let content = &body[remove.clone()];
        let start = remove.start + left.len();
        Self {
            remove,
            text: format!("{left}{content}{right}"),
            select: start..start + content.len(),
        }
    }
    fn unwrap(remove: Range<usize>, content: &str) -> Self {
        Self {
            select: remove.start..remove.start + content.len(),
            text: content.to_owned(),
            remove,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Markup {
    Bold,
    Italic,
    Strike,
    Inline,
    Fence,
    Quote,
    Bullets,
    Numbered,
    Heading,
}

/// Markdown can use arbitrarily long runs. Measure the longest one instead
/// of guessing which delimiter will survive a paste of source code.
fn ticks(content: &str, min: usize) -> String {
    let mut longest = min;
    let mut current = 0;
    for byte in content.bytes() {
        if byte == b'`' {
            current += 1;
            longest = longest.max(current + 1);
        } else {
            current = 0;
        }
    }
    "`".repeat(longest)
}

fn code(body: &str, range: Range<usize>, block: bool) -> Edit {
    let (before, text, after) = (
        &body[..range.start],
        &body[range.clone()],
        &body[range.end..],
    );
    let min = if block { 3 } else { 1 };
    let padding = |s: &str| {
        if block {
            "\n"
        } else if s.starts_with('`') || s.ends_with('`') {
            " "
        } else {
            ""
        }
    };
    let delimiter = ticks(text, min);
    let blank = padding(text);
    let left = format!("{delimiter}{blank}");
    let right = format!("{blank}{delimiter}");
    if before.ends_with(&left) && after.starts_with(&right) {
        return Edit::unwrap(range.start - left.len()..range.end + right.len(), text);
    }
    let count = text.len() - text.trim_start_matches('`').len();
    if count >= min && text.len() >= 2 * count && text.ends_with(&text[..count]) {
        let raw = &text[count..text.len() - count];
        let pad = if block { "\n" } else { " " };
        let bare = raw.strip_prefix(pad).and_then(|s| s.strip_suffix(pad));
        let content = bare.filter(|s| !padding(s).is_empty()).unwrap_or(raw);
        if (!block || bare.is_some()) && ticks(content, min).len() <= count {
            return Edit::unwrap(range, content);
        }
    }
    // A block opener must be at the start of a line, and its closing
    // fence must not accidentally swallow text following the selection.
    let lead = if block && !before.is_empty() && !before.ends_with('\n') {
        "\n"
    } else {
        ""
    };
    let tail = if block && !after.is_empty() && !after.starts_with('\n') {
        "\n"
    } else {
        ""
    };
    Edit::wrap(
        body,
        range,
        &format!("{lead}{left}"),
        &format!("{right}{tail}"),
    )
}

fn paired(left: &str, right: &str, marker: char) -> usize {
    let prefix = left.trim_end_matches(marker);
    let count =
        (left.len() - prefix.len()).min(right.len() - right.trim_start_matches(marker).len());
    let escaped = (prefix.len() - prefix.trim_end_matches('\\').len()) % 2;
    count.saturating_sub(escaped)
}

impl Markup {
    #[must_use]
    pub fn edit(self, body: &str, mut range: Range<usize>) -> Option<Edit> {
        let selected = body.get(range.clone())?;
        let (symbol, marker) = match self {
            Self::Bold => ('*', "**"),
            Self::Italic => ('*', "*"),
            Self::Strike => ('~', "~~"),
            Self::Inline | Self::Fence => return Some(code(body, range, self == Self::Fence)),
            _ => return self.lines(body, range),
        };
        if !selected.is_empty() {
            if selected.trim().is_empty() {
                return None;
            }
            range.start += selected.len() - selected.trim_start().len();
            range.end = range.start + selected.trim().len();
        }
        let text = &body[range.clone()];
        let enabled = |n: usize| {
            if self == Self::Italic {
                n % 2 == 1
            } else {
                n >= 2
            }
        };
        let width = marker.len();
        if enabled(paired(&body[..range.start], &body[range.end..], symbol)) {
            return Some(Edit::unwrap(range.start - width..range.end + width, text));
        }
        // Select-all includes the delimiters. Toggling italics in bold
        // text keeps its bold weight, whether or not the stars are selected.
        let count = (text.len() - text.trim_start_matches(symbol).len())
            .min(text.len() - text.trim_end_matches(symbol).len())
            .min(text.len() / 2);
        if enabled(count) {
            return Some(Edit::unwrap(range, &text[width..text.len() - width]));
        }
        Some(Edit::wrap(body, range, marker, marker))
    }
    fn lines(self, body: &str, range: Range<usize>) -> Option<Edit> {
        let start = body[..range.start].rfind('\n').map_or(0, |x| x + 1);
        let last = if !range.is_empty() && body[..range.end].ends_with('\n') {
            range.end - 1
        } else {
            range.end
        };
        let end = body[last..].find('\n').map_or(body.len(), |x| last + x);
        let content = body.get(start..end)?;
        let strip = content
            .split('\n')
            .all(|line| self.prefix_len(line.trim_start_matches([' ', '\t'])) > 0);
        let mut text = String::new();
        for (i, line) in content.split('\n').enumerate() {
            if i > 0 {
                text.push('\n');
            }
            let trimmed = line.trim_start_matches([' ', '\t']);
            text.push_str(&line[..line.len() - trimmed.len()]);
            let n = self.prefix_len(trimmed);
            let opposite = match self {
                Self::Bullets => Self::Numbered.prefix_len(trimmed),
                Self::Numbered => Self::Bullets.prefix_len(trimmed),
                _ => 0,
            };
            if strip {
                text.push_str(&trimmed[n..]);
            } else if n > 0 && self != Self::Numbered {
                text.push_str(trimmed);
            } else {
                use std::fmt::Write as _;
                match self {
                    Self::Quote => text.push_str("> "),
                    Self::Bullets => text.push_str("- "),
                    Self::Numbered => write!(text, "{}. ", i + 1).ok()?,
                    _ => text.push_str("### "),
                }
                text.push_str(&trimmed[n.max(opposite)..]);
            }
        }
        let select = if range.is_empty() {
            let cursor = (range.start + text.len())
                .saturating_sub(content.len())
                .max(start);
            cursor..cursor
        } else {
            start..start + text.len()
        };
        Some(Edit {
            remove: start..end,
            text,
            select,
        })
    }
    fn prefix_len(self, line: &str) -> usize {
        let n = match self {
            Self::Quote if line.starts_with('>') => 1,
            Self::Bullets if line.starts_with(['-', '+', '*']) => 1,
            Self::Numbered => {
                let digits = line
                    .as_bytes()
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .count();
                if !(1..=9).contains(&digits) || !line[digits..].starts_with(['.', ')']) {
                    return 0;
                }
                digits + 1
            }
            Self::Heading => {
                let n = line.len() - line.trim_start_matches('#').len();
                if !(1..=6).contains(&n) {
                    return 0;
                }
                n
            }
            _ => return 0,
        };
        if line[n..].starts_with([' ', '\t']) {
            n + 1
        } else {
            0
        }
    }
    #[must_use]
    pub fn shortcut(key: &str, shift: bool, alt: bool) -> Option<Self> {
        match (key, shift, alt) {
            ("b", false, false) => Some(Self::Bold),
            ("i", false, false) => Some(Self::Italic),
            ("x", true, false) => Some(Self::Strike),
            ("c", false, true) => Some(Self::Inline),
            ("c", true, false) => Some(Self::Fence),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apply(code: Markup, body: &str, selection: Range<usize>) -> Option<(String, Range<usize>)> {
        let mut out = body.to_owned();
        let edit = code.edit(body, selection)?;
        out.replace_range(edit.remove, &edit.text);
        Some((out, edit.select))
    }
    #[test]
    fn inline_and_block_formats_toggle_without_losing_selection() -> Result<(), &'static str> {
        for (code, expected) in [
            (Markup::Bold, "**word**"),
            (Markup::Italic, "*word*"),
            (Markup::Strike, "~~word~~"),
            (Markup::Inline, "`word`"),
        ] {
            let (s, r) = apply(code, "hello word!", 6..10).ok_or("format")?;
            assert_eq!(s, format!("hello {expected}!"));
            assert_eq!(&s[r.clone()], "word");
            assert_eq!(apply(code, &s, r).ok_or("undo")?.0, "hello word!");
        }
        for (code, expected) in [
            (Markup::Quote, "> one\n> two"),
            (Markup::Bullets, "- one\n- two"),
            (Markup::Numbered, "1. one\n2. two"),
            (Markup::Heading, "### one\n### two"),
        ] {
            let (s, r) = apply(code, "one\ntwo", 0..7).ok_or("prefix")?;
            assert_eq!(s, expected);
            assert_eq!(apply(code, &s, r).ok_or("strip")?.0, "one\ntwo");
        }
        assert_eq!(
            apply(Markup::Quote, "\nnext", 0..0),
            Some(("> \nnext".into(), 2..2))
        );
        assert_eq!(
            apply(Markup::Quote, "a\nb", 0..2).ok_or("first line")?.0,
            "> a\nb"
        );
        Ok(())
    }
    #[test]
    fn combine_and_remove_emphasis_in_either_order() -> Result<(), &'static str> {
        for (mark, source, range, expected) in [
            (Markup::Italic, "**hi**", 2..4, "***hi***"),
            (Markup::Italic, "**hi**", 0..6, "***hi***"),
            (Markup::Italic, "***hi***", 3..5, "**hi**"),
            (Markup::Bold, "***hi***", 0..8, "*hi*"),
            (Markup::Bold, "*hi*", 1..3, "***hi***"),
            (Markup::Strike, "~~hi~~", 0..6, "hi"),
            (Markup::Numbered, "10. ten\n11. two", 0..15, "ten\ntwo"),
            (
                Markup::Numbered,
                "  - one\n- two",
                0..13,
                "  1. one\n2. two",
            ),
            (Markup::Bullets, "1. one\n2. two", 0..13, "- one\n- two"),
            (Markup::Quote, "> a\nb", 0..5, "> a\n> b"),
            (Markup::Heading, "# a\n## b", 0..8, "a\nb"),
            (Markup::Heading, "#tag", 0..4, "### #tag"),
        ] {
            let (s, r) = apply(mark, source, range).ok_or("selection")?;
            assert_eq!(s, expected, "{source}");
            assert!(s.get(r).is_some());
        }
        Ok(())
    }
    #[test]
    fn source_delimiters_and_punctuation_are_preserved() -> Result<(), &'static str> {
        for (mark, content, expected) in [
            (Markup::Fence, "one\ntwo", "```\none\ntwo\n```"),
            (
                Markup::Fence,
                "```rust\ntext\n```",
                "````\n```rust\ntext\n```\n````",
            ),
            (Markup::Inline, "a`b", "``a`b``"),
            (Markup::Inline, "`hi", "`` `hi ``"),
            (Markup::Inline, " code ", "` code `"),
        ] {
            let (s, r) = apply(mark, content, 0..content.len()).ok_or("wrap")?;
            assert_eq!(s, expected);
            assert_eq!(&s[r.clone()], content);
            assert_eq!(apply(mark, &s, r).ok_or("unwrap")?.0, content);
            assert_eq!(apply(mark, &s, 0..s.len()).ok_or("all")?.0, content);
        }
        assert_eq!(
            apply(Markup::Fence, "see code!", 4..8).ok_or("mid")?.0,
            "see \n```\ncode\n```\n!"
        );
        Ok(())
    }
    #[test]
    fn unicode_whitespace_and_insertion() {
        let body = " \tПривет 🙂\u{2003} ";
        assert_eq!(
            apply(Markup::Italic, body, 0..body.len()),
            Some((" \t*Привет 🙂*\u{2003} ".into(), 3..20))
        );
        assert!(apply(Markup::Italic, body, 0..3).is_none());
        assert!(apply(Markup::Bold, "  ", 0..2).is_none());
        assert_eq!(apply(Markup::Italic, "", 0..0), Some(("**".into(), 1..1)));
    }
    #[test]
    fn paste_quote_and_link() {
        assert_eq!(
            paste("> > nested ", 11..11, "a\r\nb\n").as_deref(),
            Some("a\n> > b\n> > ")
        );
        assert_eq!(
            paste("label", 0..5, "https://example.com/path?q=1").as_deref(),
            Some("[label](https://example.com/path?q=1)")
        );
        assert!(paste("label", 0..5, "one\ntwo").is_none());
        assert_eq!(
            link("", "https://example.com").as_deref(),
            Some("[https://example.com](https://example.com)")
        );
        assert!(link("label", "javascript:alert()").is_none());
        assert!(Markup::shortcut("c", false, false).is_none());
        assert!(Markup::shortcut("c", true, false) == Some(Markup::Fence));
    }
}
