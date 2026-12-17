//! Use `CommonMark` source positions, then Unicode word boundaries. GPUI
//! edits the original UTF-8 bytes, not the Markdown parser's decoded text.
use markdown::mdast::Node;
use regex::Regex;
use std::{ops::Range, sync::LazyLock};
use unicode_segmentation::UnicodeSegmentation;

static SKIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?im)(?:[a-z][a-z0-9+.-]*://|www\.)[^\s<>()]+",
        r"|[\pL\pN._%+-]+@[\pL\pN.-]+\.[\pL]{2,}",
        r"|:[\pL\pN_+-]+:|[@~][\pL\pM\pN._-]+",
        r"|^/[a-z][\w-]*|&(?:[a-z]+|#x?[\da-f]+);",
    ))
    .expect("valid chat syntax")
});
static SPELLING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\pL[\pL\pM'’\-‐‑]*$").expect("valid word pattern"));

pub(super) fn valid(word: &str) -> bool {
    word.len() <= 160 && SPELLING.is_match(word)
}

fn text_ranges(doc: &Node, source: &str) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut stack = vec![doc];
    while let Some(node) = stack.pop() {
        if let Node::Text(text) = node {
            if let Some(p) = &text.position {
                result.push(p.start.offset..p.end.offset);
            }
            continue;
        }
        // Autolinks have a text child too. Only a user-written label is prose.
        if let Node::Link(link) = node
            && link
                .position
                .as_ref()
                .is_some_and(|p| source.as_bytes().get(p.start.offset) != Some(&b'['))
        {
            continue;
        }
        if let Some(children) = node.children() {
            stack.extend(children.iter().rev());
        }
    }
    result
}

fn segment(
    source: &str,
    part: Range<usize>,
    blocks: &mut impl Iterator<Item = Range<usize>>,
    excluded: &mut Option<Range<usize>>,
    result: &mut Vec<Range<usize>>,
) {
    let Some(text) = source.get(part.clone()) else {
        return;
    };
    let mut code = false;
    let mut previous = 0;
    for (offset, word) in text.unicode_word_indices() {
        // A backtick left in a Text node is an unmatched code span while
        // typing. A line break restores normal checking.
        let between = &text[previous..offset];
        for (i, c) in between.char_indices() {
            if c == '\n' {
                code = false;
            }
            if c == '\u{60}' && !between[..i].ends_with('\\') {
                code = true;
            }
        }
        previous = offset + word.len();
        if code || !valid(word) {
            continue;
        }
        let start = part.start + offset;
        let end = start + word.len();
        while excluded.as_ref().is_some_and(|r| r.end <= start) {
            *excluded = blocks.next();
        }
        if excluded.as_ref().is_some_and(|r| r.start < end) {
            continue;
        }
        if let Some(last) = result.last_mut()
            && last.start >= part.start
            && matches!(
                source.get(last.end..start),
                Some("-" | "‐" | "‑" | "'" | "’")
            )
            && end - last.start <= 160
        {
            last.end = end;
        } else {
            result.push(start..end);
        }
    }
}

/// Byte ranges of the words a person typed, in source order.
#[must_use]
pub fn ranges(source: &str) -> Vec<Range<usize>> {
    let Ok(doc) = markdown::to_mdast(source, &markdown::ParseOptions::gfm()) else {
        return Vec::new();
    };
    let mut blocked = SKIP.find_iter(source).map(|m| m.range());
    let mut excluded = blocked.next();
    let mut result = Vec::new();
    for part in text_ranges(&doc, source) {
        segment(source, part, &mut blocked, &mut excluded, &mut result);
    }
    result
}
