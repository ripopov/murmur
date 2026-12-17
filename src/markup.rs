//! UTF-8 byte ranges match GPUI's selection API. Keep editing operations
//! atomic so a single Undo restores the original text and selection.
use std::ops::Range;

pub struct Edit {
    pub remove: Range<usize>,
    pub text: String,
    pub select: Range<usize>,
}
impl Edit {
    pub const fn replace(remove: Range<usize>, text: String) -> Self {
        let end = remove.start + text.len();
        Self {
            remove,
            text,
            select: end..end,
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
impl Markup {
    pub fn edit(self, body: &str, mut range: Range<usize>) -> Option<Edit> {
        let selected = body.get(range.clone())?;
        let (left, right) = match self {
            Self::Bold => ("**", "**"),
            Self::Italic => ("*", "*"),
            Self::Strike => ("~~", "~~"),
            Self::Inline => ("`", "`"),
            Self::Fence => ("```\n", "\n```"),
            _ => return self.lines(body, range),
        };
        if !selected.is_empty() && matches!(self, Self::Bold | Self::Italic | Self::Strike) {
            if selected.trim().is_empty() {
                return None;
            }
            range.start += selected.len() - selected.trim_start().len();
            range.end = range.start + selected.trim().len();
        }
        let text = body.get(range.clone())?;
        let nested = body[..range.start].ends_with(left) && body[range.end..].starts_with(right);
        if nested {
            let from = range.start - left.len();
            return Some(Edit {
                remove: from..range.end + right.len(),
                text: text.into(),
                select: from..from + text.len(),
            });
        }
        if let Some(bare) = text.strip_prefix(left).and_then(|v| v.strip_suffix(right)) {
            let start = range.start;
            return Some(Edit {
                remove: range,
                text: bare.into(),
                select: start..start + bare.len(),
            });
        }
        let start = range.start + left.len();
        Some(Edit {
            remove: range,
            text: format!("{left}{text}{right}"),
            select: start..start + text.len(),
        })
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
        let rows: Vec<_> = content
            .split('\n')
            .enumerate()
            .map(|(i, line)| {
                let prefix = match self {
                    Self::Quote => "> ".into(),
                    Self::Bullets => "- ".into(),
                    Self::Numbered => format!("{}. ", i + 1),
                    _ => "## ".into(),
                };
                (prefix, line)
            })
            .collect();
        let strip = rows.iter().all(|(p, line)| line.starts_with(p));
        let text = rows
            .into_iter()
            .map(|(prefix, line)| {
                if strip {
                    line[prefix.len()..].to_string()
                } else {
                    format!("{prefix}{line}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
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

pub fn link_fields(text: &str) -> (&str, &str) {
    if let Some((label, address)) = text
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(')'))
        .and_then(|v| v.split_once("]("))
    {
        return (label, address);
    }
    if text.starts_with("https://") || text.starts_with("http://") {
        ("", text)
    } else {
        (text, "")
    }
}
pub fn link(label: &str, url: &str) -> Option<String> {
    let address = url.trim();
    if !(address.starts_with("https://") || address.starts_with("http://"))
        || address.chars().any(|c| c.is_control() || c.is_whitespace())
        || address.split_once("://")?.1.is_empty()
    {
        return None;
    }
    let label = if label.trim().is_empty() {
        address
    } else {
        label
    };
    let label = label.replace(']', "\\]");
    let address = address.replace('(', "%28").replace(')', "%29");
    Some(format!("[{label}]({address})"))
}
pub fn paste(body: &str, selection: Range<usize>, insert: &str) -> Option<String> {
    let selected = body.get(selection.clone())?;
    if !selected.is_empty()
        && let Some(s) = link(selected, insert)
    {
        return Some(s);
    }
    if !insert.contains('\n') {
        return None;
    }
    let line = body[..selection.start].rsplit('\n').next()?;
    let mut prefix = "";
    for (i, c) in line.char_indices() {
        match c {
            '>' => prefix = &line[..=i],
            ' ' | '\t' => {
                if !prefix.is_empty() {
                    prefix = &line[..=i];
                }
            }
            _ => break,
        }
    }
    if prefix.is_empty() {
        return None;
    }
    Some(
        insert
            .replace("\r\n", "\n")
            .replace('\n', &format!("\n{prefix}")),
    )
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
            (Markup::Fence, "```\nword\n```"),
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
            (Markup::Heading, "## one\n## two"),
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
        assert_eq!(
            link_fields("[label](https://example.com)"),
            ("label", "https://example.com")
        );
        assert_eq!(
            link_fields("https://example.com"),
            ("", "https://example.com")
        );
        assert_eq!(link_fields("label"), ("label", ""));
        assert!(link("label", "javascript:alert()").is_none());
        assert!(Markup::shortcut("c", false, false).is_none());
        assert!(Markup::shortcut("c", true, false) == Some(Markup::Fence));
    }
}
