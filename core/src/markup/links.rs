use markdown::mdast::Node;
use std::ops::Range;

pub struct Link {
    pub label: String,
    pub address: String,
    pub range: Range<usize>,
    pub existing: bool,
}

impl Link {
    /// Use the Markdown parser for escapes, nested formatting, balanced
    /// parentheses and byte positions. An image or link inside code is not
    /// an editable link.
    fn existing(body: &str, selection: &Range<usize>) -> Option<Self> {
        let start = body[..selection.start].rfind('\n').map_or(0, |i| i + 1);
        let end = body[selection.end..]
            .find('\n')
            .map_or(body.len(), |i| selection.end + i);
        let line = &body[start..end];
        if !line.contains("](")
            || line.len() > 65_536
            || super::enter::fence(body, selection.start).is_some()
        {
            return None;
        }
        let doc = markdown::to_mdast(line, &markdown::ParseOptions::gfm()).ok()?;
        let mut stack = vec![&doc];
        while let Some(node) = stack.pop() {
            if let Node::Link(link) = node {
                let pos = link.position.as_ref()?;
                let range = start + pos.start.offset..start + pos.end.offset;
                if range.start > selection.start || range.end < selection.end {
                    continue;
                }
                let raw = body.get(range.clone())?;
                let (label, _) = raw.strip_prefix('[')?.split_once("](")?;
                let mut chars = label.chars().peekable();
                let mut text = String::new();
                while let Some(c) = chars.next() {
                    if c != '\\' || !matches!(chars.peek(), Some('[' | ']' | '\\')) {
                        text.push(c);
                    } else {
                        text.push(chars.next()?);
                    }
                }
                return Some(Self {
                    label: text,
                    address: link.url.clone(),
                    range,
                    existing: true,
                });
            }
            if let Some(children) = node.children() {
                stack.extend(children.iter().rev());
            }
        }
        None
    }
    #[must_use]
    pub fn fields(body: &str, selection: Range<usize>) -> Option<Self> {
        let selected = body.get(selection.clone())?;
        if let Some(link) = Self::existing(body, &selection) {
            return Some(link);
        }
        let (label, address) = if valid(selected.trim()) {
            (String::new(), selected.trim().to_owned())
        } else {
            (selected.replace(['\r', '\n'], " "), String::new())
        };
        Some(Self {
            label,
            address,
            range: selection,
            existing: false,
        })
    }
}

fn valid(input: &str) -> bool {
    input.split_once("://").is_some_and(|(scheme, rest)| {
        (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            && !rest.starts_with('/')
    }) && !input
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
        && crate::links::web_url(input, 8192)
}

pub(super) fn destination(input: &str) -> Option<String> {
    let url = input.trim();
    valid(url).then(|| url.replace('(', "%28").replace(')', "%29"))
}

#[must_use]
pub fn link(label: &str, url: &str) -> Option<String> {
    let address = destination(url)?;
    let label = if label.trim().is_empty() {
        url.trim()
    } else {
        label
    };
    let label = label
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    Some(format!("[{label}]({address})"))
}

#[must_use]
pub fn paste(body: &str, selection: Range<usize>, insert: &str) -> Option<String> {
    let selected = body.get(selection.clone())?;
    if selected.contains(['\n', '\r']) || super::enter::in_code(body, selection.start) {
        return None;
    }
    let before = &body[..selection.start];
    if !selected.is_empty() && valid(insert.trim()) {
        // The URL placeholder of a Markdown link is an address field.
        if before.ends_with("](") && body[selection.end..].starts_with(')') {
            return destination(insert);
        }
        if !selected.contains("](") && Link::existing(body, &selection).is_none() {
            return link(selected, insert);
        }
    }
    if !insert.contains(['\n', '\r']) {
        return None;
    }
    let line = before.rsplit('\n').next()?;
    let prefix = &line[..line.len() - line.trim_start_matches(['>', ' ', '\t']).len()];
    // Never allocate an unbounded product of a long quote prefix and a
    // many-line paste. A very large paste can still be sent as a text file.
    if !prefix.contains('>')
        || prefix
            .len()
            .saturating_mul(insert.matches(['\n', '\r']).count())
            > 1_048_576
    {
        return None;
    }
    Some(
        insert
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', &format!("\n{prefix}")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn change_an_existing_target_without_nesting_links() -> Result<(), &'static str> {
        let draft = r"🙂 See [a \[guide\] with **bold**](https://old.example/v(2)) here";
        let picked = Link::fields(draft, 15..15).ok_or("link")?;
        assert!(picked.existing);
        assert_eq!(picked.label, "a [guide] with **bold**");
        assert_eq!(picked.address, "https://old.example/v(2)");
        assert_eq!(&draft[picked.range], &draft[9..draft.len() - 5]);
        assert_eq!(
            link(&picked.label, "https://new.example/path(2)").as_deref(),
            Some(r"[a \[guide\] with **bold**](https://new.example/path%282%29)")
        );
        assert!(paste(draft, 13..18, "https://new.example").is_none());
        assert_eq!(
            paste("[here](url)", 7..10, "https://new.example").as_deref(),
            Some("https://new.example")
        );
        assert!(paste("one\ntwo", 0..7, "https://new.example").is_none());
        assert!(paste("ab > x", 6..6, "a\nb").is_none());
        assert!(paste("```\nhello", 4..9, "https://example.com").is_none());
        assert!(paste("a `hello`", 3..8, "https://example.com").is_none());
        assert!(paste("> hi", 4..4, &"\r".repeat(600_000)).is_none());
        assert!(paste("> a\nb", 2..5, "c\nd").is_none());
        assert_eq!(paste("> x", 3..3, "a\rb").as_deref(), Some("a\n> b"));
        assert!(Link::fields(draft, 1..1).is_none());
        assert!(
            !Link::fields("![photo](https://example.com)", 4..4)
                .ok_or("image")?
                .existing
        );
        assert!(
            !Link::fields("`[code](https://example.com)`", 4..4)
                .ok_or("literal")?
                .existing
        );
        Ok(())
    }

    #[test]
    fn fallbacks_and_untrusted_addresses() -> Result<(), &'static str> {
        for url in [
            "https://",
            "ftp://e",
            "https:///bad",
            "https://host/path a",
            "http://name:secret@host",
            "http://url\\x",
            "https://<invalid>",
        ] {
            assert!(link("label", url).is_none(), "{url}");
        }
        let selection = "hey\nthere";
        assert_eq!(
            Link::fields(selection, 0..selection.len())
                .ok_or("new")?
                .label,
            "hey there"
        );
        let url = "https://example.org/a";
        let fields = Link::fields(url, 0..url.len()).ok_or("address")?;
        assert_eq!(fields.label, "");
        assert_eq!(fields.address, url);
        assert_eq!(
            link(" ", " HTTP://example.org ").as_deref(),
            Some("[HTTP://example.org](HTTP://example.org)")
        );
        assert_eq!(
            link("word\\]", url).as_deref(),
            Some(r"[word\\\]](https://example.org/a)")
        );
        Ok(())
    }
}
