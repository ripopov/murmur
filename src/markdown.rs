//! Prepare display text without changing the editable Markdown or wire body.
use crate::theme::icon;
use gpui_kit::{
    ClipboardItem, ElementId, SharedString,
    assets::IconName as I,
    component::{Sizable, text::TextView},
};

pub fn view(id: impl Into<ElementId>, source: &str) -> TextView {
    TextView::markdown(id, display(source))
        .selectable(true)
        .code_block_actions(|block, _, _| {
            let text = block.code().to_string();
            let id = SharedString::from(format!(
                "copy-code-{}",
                block.span.as_ref().map_or(0, |s| s.start)
            ));
            icon(id, I::Copy, "Copy code")
                .small()
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                })
        })
        .on_link_click(|url, _, _, cx| {
            if url.starts_with("https://") || url.starts_with("http://") {
                cx.open_url(url);
            }
        })
}

fn display(source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut fence = None;
    let mut code = 0;
    for segment in source.split_inclusive('\n') {
        let line = segment
            .strip_suffix('\n')
            .unwrap_or(segment)
            .trim_end_matches('\r');
        let start = line.trim_start();
        let marker = start
            .as_bytes()
            .first()
            .copied()
            .filter(|b| matches!(*b, b'`' | b'~'))
            .map(|b| (b, start.bytes().take_while(|&v| v == b).count()));
        if let Some((ch, n)) = fence {
            if marker.is_some_and(|(m, k)| m == ch && k >= n && start[k..].trim().is_empty()) {
                fence = None;
            }
            result.push_str(line);
        } else if let Some((ch, n)) = marker.filter(|(_, n)| *n >= 3) {
            fence = Some((ch, n));
            result.push_str(line);
        } else if line.starts_with("    ") || line.starts_with('\t') {
            result.push_str(line);
        } else {
            if start.is_empty() {
                code = 0;
            }
            inline(line, &mut result, &mut code);
            if segment.ends_with('\n')
                && !start.is_empty()
                && code == 0
                && !line.ends_with("  ")
                && !line.ends_with('\\')
            {
                result.push_str("  ");
            }
        }
        if segment.ends_with('\n') {
            result.push('\n');
        }
    }
    result
}
fn inline(mut text: &str, out: &mut String, code: &mut usize) {
    while !text.is_empty() {
        let n = text.find(['`', ':', '\\', ']']).unwrap_or(text.len());
        out.push_str(&text[..n]);
        text = &text[n..];
        if text.is_empty() {
            break;
        }
        if text.starts_with('\\')
            && let Some(ch) = text[1..].chars().next()
        {
            let end = 1 + ch.len_utf8();
            out.push_str(&text[..end]);
            text = &text[end..];
        } else if text.starts_with('`') {
            let ticks = text.bytes().take_while(|&c| c == b'`').count();
            if *code == 0 {
                *code = ticks;
            } else if *code == ticks {
                *code = 0;
            }
            out.push_str(&text[..ticks]);
            text = &text[ticks..];
        } else if *code == 0
            && text.starts_with("](")
            && let Some(end) = text.find(')')
        {
            out.push_str(&text[..=end]);
            text = &text[end + 1..];
        } else if *code == 0
            && text.starts_with(':')
            && let Some((glyph, used)) = alias(&text[1..])
        {
            out.push_str(glyph);
            text = &text[used + 1..];
        } else {
            out.push_str(&text[..1]);
            text = &text[1..];
        }
    }
}
fn alias(after: &str) -> Option<(&'static str, usize)> {
    let end = after
        .bytes()
        .take(80)
        .position(|c| !c.is_ascii_alphanumeric() && !matches!(c, b'+' | b'-' | b'_' | b'.'))?;
    if end == 0 || after.as_bytes()[end] != b':' {
        return None;
    }
    Some((emojis::get_by_shortcode(&after[..end])?.as_str(), end + 1))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliases_hard_breaks_and_verbatim_spans() {
        assert_eq!(display("hi :wave:\n🙂"), "hi 👋  \n🙂");
        assert_eq!(
            display("\\:wave: and `:wave:` :unknown:"),
            "\\:wave: and `:wave:` :unknown:"
        );
        let source = "~~~rust\nlet s = \":wave:\";\n~~~\n:wave:";
        assert_eq!(display(source), "~~~rust\nlet s = \":wave:\";\n~~~\n👋");
        let s = "[a](https://example.com/:wave:)";
        assert_eq!(display(s), s);
        assert_eq!(display(":wave::wave:\r\n\n四"), "👋👋  \n\n四");
    }
}
