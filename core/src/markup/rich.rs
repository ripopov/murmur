//! Clipboard conversion is local. Never resolve URLs or open files named by
//! pasted markup. Keep text/plain when the source has no useful styling.
use super::links::destination;
use htmd::{
    Element, HtmlToMarkdown,
    element_handler::{Context, HandlerResult, Handlers},
    node::Node,
    options::{BulletListMarker, NestingDepthLimit, Options},
};

const LIMIT: usize = 1_048_576;

fn class(node: &Node<'_>, name: &str) -> bool {
    node.attr("class")
        .is_some_and(|s| s.split_ascii_whitespace().any(|c| c == name))
}

fn style(node: &Node<'_>, key: &str, values: &[&str]) -> bool {
    node.attr("style").is_some_and(|attr| {
        attr.split(';')
            .filter_map(|s| s.split_once(':'))
            .any(|(k, v)| {
                k.trim().eq_ignore_ascii_case(key)
                    && values.iter().any(|s| v.trim().eq_ignore_ascii_case(s))
            })
    })
}

fn skip(node: &Node<'_>) -> bool {
    node.attr("hidden").is_some()
        || style(node, "display", &["none"])
        || style(node, "visibility", &["hidden"])
}

fn reset(node: &Node<'_>) -> bool {
    match node.tag_name() {
        Some("strong" | "b") => style(node, "font-weight", &["normal", "400"]),
        Some("i" | "em") => style(node, "font-style", &["normal"]),
        _ => false,
    }
}

fn semantic(node: &Node<'_>) -> bool {
    match node.tag_name() {
        Some(
            "a" | "b" | "blockquote" | "strong" | "em" | "i" | "code" | "pre" | "del" | "s"
            | "strike" | "ol" | "ul" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table",
        ) => !reset(node),
        Some("div" | "span") => {
            class(node, "post-code")
                || node.attr("data-mention").is_some()
                || styled(node).is_some()
        }
        _ => false,
    }
}

fn styled(node: &Node<'_>) -> Option<&'static str> {
    if style(node, "font-weight", &["bold", "600", "700", "800", "900"]) {
        Some("**")
    } else if style(node, "font-style", &["italic", "oblique"]) {
        Some("*")
    } else if style(node, "text-decoration", &["line-through"])
        || style(node, "text-decoration-line", &["line-through"])
    {
        Some("~~")
    } else {
        None
    }
}

fn mention(node: &Node<'_>, attr: &str, sign: char) -> Option<HandlerResult> {
    let v = node.attr(attr)?;
    (!v.is_empty()
        && v.len() <= 64
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')))
    .then(|| format!("{sign}{v}").into())
}

fn render_inline(h: &dyn Handlers, el: &Element) -> Option<HandlerResult> {
    let n = el.node;
    if skip(n) {
        return None;
    }
    if reset(n) {
        return Some(h.walk_children(n, el.context));
    }
    if let Some(user) = mention(n, "data-mention", '@') {
        return Some(user);
    }
    if el.tag == "a" {
        if class(n, "mention-link") {
            return mention(n, "data-channel-mention", '~')
                .or_else(|| Some(h.walk_children(n, el.context)));
        }
        let label = h.walk_children_content(n, Context::INLINE);
        let Some(address) = n.attr("href").and_then(|s| destination(&s)) else {
            return Some(label.into());
        };
        if label == address || label.is_empty() {
            return Some(address.into());
        }
        return Some(format!("[{label}]({address})").into());
    }
    if el.tag == "img" {
        // Use the descriptive text. A tracking pixel, data URI or local
        // filename from a web selection must never become an attachment.
        let alt = n.attr("alt")?;
        let safe = alt
            .replace(['\r', '\n'], " ")
            .replace('[', "\\[")
            .replace(']', "\\]");
        return Some(format!(" {safe} ").into());
    }
    if class(n, "post-code") {
        return post_code(n);
    }
    let marker = match el.tag {
        "del" | "s" | "strike" => Some("~~"),
        "span" | "div" => styled(n),
        _ => None,
    };
    if let Some(m) = marker {
        let raw = h.walk_children_content(n, el.context);
        let inner = raw.trim();
        if inner.is_empty() {
            return Some(raw.into());
        }
        let prefix = &raw[..raw.len() - raw.trim_start().len()];
        let suffix = &raw[raw.trim_end().len()..];
        return Some(format!("{prefix}{m}{inner}{m}{suffix}").into());
    }
    h.fallback(el)
}

fn literal(node: &Node<'_>) -> String {
    let mut out = String::new();
    node.find(|child| {
        if let Some(s) = child.text() {
            out.push_str(&s);
        }
        if child.tag_name() == Some("br") {
            out.push('\n');
        }
        false
    });
    out
}

fn block(source: &str, language: &str) -> String {
    let fence = super::ticks(source, 3);
    let lang = language.trim().to_ascii_lowercase();
    let tag = match lang.as_str() {
        "plain text" | "plaintext" | "text" => "",
        "c++" => "cpp",
        "c#" => "csharp",
        "shell session" => "shell",
        _ if lang.len() <= 40
            && lang
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) =>
        {
            &lang
        }
        _ => "",
    };
    let end = if source.ends_with('\n') { "" } else { "\n" };
    format!("\n\n{fence}{tag}\n{source}{end}{fence}\n\n")
}

fn post_code(node: &Node<'_>) -> Option<HandlerResult> {
    // A rendered Markdown example can itself contain a code block with
    // a different language label. Look only at this block's own controls.
    let label = node
        .children()
        .iter()
        .find_map(|child| {
            if class(&child, "post-code__language") {
                return Some(literal(&child));
            }
            if class(&child, "post-code__overlay") {
                return child
                    .children()
                    .iter()
                    .find(|c| class(c, "post-code__language"))
                    .map(|c| literal(&c));
            }
            None
        })
        .unwrap_or_default();
    let source = if let Some(source) = node.attr("data-markdown-source") {
        source.to_string()
    } else {
        let mut lines = vec![];
        node.find(|c| {
            if class(c, "post-code__line") {
                lines.push(literal(c));
            }
            false
        });
        if lines.is_empty() {
            literal(&node.find(|n| n.tag_name() == Some("code"))?)
        } else {
            lines.join("\n")
        }
    };
    Some(block(&source, &label).into())
}

/// Mattermost's table format uses the first row as the header even in a
/// headerless spreadsheet, with exactly three dashes and no column padding.
fn table(h: &dyn Handlers, el: &Element) -> Option<HandlerResult> {
    let mut rows = Vec::new();
    let mut width = 0;
    for section in el
        .node
        .children()
        .iter()
        .filter(|n| matches!(n.tag_name(), Some("thead" | "tbody" | "tfoot")))
    {
        for row in section
            .children()
            .iter()
            .filter(|n| n.tag_name() == Some("tr"))
        {
            let mut cells = Vec::new();
            for cell in row
                .children()
                .iter()
                .filter(|n| matches!(n.tag_name(), Some("td" | "th")))
            {
                let content = h.walk_children_content(&cell, Context::INLINE);
                let mut value = content.trim().replace('\n', "<br>");
                if value.contains('|') {
                    value = value.replace("\\|", "|").replace('|', "\\|");
                }
                cells.push(value);
                if let Some(span) = cell.attr("colspan").and_then(|s| s.parse::<usize>().ok()) {
                    cells.resize(cells.len() + span.clamp(1, 128) - 1, String::new());
                }
                if cells.len() > 128 {
                    return None;
                }
            }
            width = width.max(cells.len());
            if !cells.is_empty() {
                rows.push(cells);
            }
            if rows.len().saturating_mul(width) > 32_768 {
                return None;
            }
        }
    }
    if rows.is_empty() {
        return None;
    }
    let mut out = String::from("\n\n");
    for (i, mut cells) in rows.into_iter().enumerate() {
        cells.resize(width, String::new());
        out.push_str("| ");
        out.push_str(&cells.join(" | "));
        out.push_str(" |\n");
        if i == 0 {
            out.push_str(&"| --- ".repeat(width));
            out.push_str("|\n");
        }
    }
    out.push('\n');
    Some(out.into())
}

/// Convert clipboard HTML at the caret. The caller supplies plain text
/// independently, so unsupported contents or excessive nesting can fall
/// back to the original text without interpreting it as HTML.
#[must_use]
pub fn formatted(
    body: &str,
    selection: std::ops::Range<usize>,
    html: &str,
    plain: &str,
) -> Option<String> {
    let selected = body.get(selection.clone())?;
    if html.len() > LIMIT || html.is_empty() || super::enter::in_code(body, selection.start) {
        return None;
    }
    if !selected.is_empty() && destination(plain).is_some() {
        return None;
    }
    let converter = HtmlToMarkdown::builder()
        .options(Options {
            nesting_depth_limit: NestingDepthLimit::Error(64),
            preformatted_code: true,
            bare_pre_as_code_block: true,
            bullet_list_marker: BulletListMarker::Dash,
            ul_bullet_spacing: 1,
            ol_number_spacing: 1,
            pad_table_cells: false,
            ..Options::default()
        })
        .skip_tags(vec![
            "head", "script", "style", "title", "iframe", "svg", "object", "embed", "noscript",
            "template", "button", "textarea", "input",
        ])
        .add_handler(
            vec![
                "a", "span", "div", "b", "strong", "i", "em", "del", "strike", "s", "img",
            ],
            render_inline,
        )
        .add_handler(vec!["table"], table)
        .build();
    let tree = converter
        .html_to_tree(html.trim_matches(['\0', '\u{feff}']))
        .ok()?;
    let root = tree.root();
    if !plain.is_empty() && root.find(semantic).is_none() {
        return None;
    }
    let first = root.find(|n| n.tag_name() == Some("table"));
    let source = first.as_ref().is_some_and(|n| {
        n.attr("class").is_some_and(|s| {
            s.split_ascii_whitespace()
                .any(|c| c.starts_with("js-") || c.starts_with("blob-") || c.starts_with("diff-"))
        })
    }) && !plain.is_empty();
    let markdown = if source {
        block(plain, "")
    } else {
        converter.convert(&tree).ok()?
    };
    let mut out = markdown.trim().to_owned();
    if !out.contains('`') && out.contains("\\& ") {
        out = out.replace("\\& ", "& ");
    }
    if out.is_empty() || out.len() > LIMIT {
        return None;
    }
    let headerless = first.is_some_and(|t| t.find(|n| n.tag_name() == Some("th")).is_none());
    let prefix = &body[..selection.start];
    let suffix = &body[selection.end..];
    if out.starts_with('|') || out.starts_with("```") {
        if !prefix.is_empty() && !prefix.ends_with('\n') {
            out.insert(0, '\n');
        }
        if (headerless && !source) || (!suffix.is_empty() && !suffix.starts_with('\n')) {
            out.push('\n');
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn convert(html: &str) -> String {
        formatted("", 0..0, html, "fallback").unwrap_or_default()
    }

    #[test]
    fn headerless_sheet_and_code_tables_match_mattermost() {
        let html = "<table><tr><td>foo</td><td>bar</td></tr></table>";
        assert_eq!(convert(html), "| foo | bar |\n| --- | --- |\n");
        assert_eq!(
            formatted("left right", 4..5, html, "").as_deref(),
            Some("\n| foo | bar |\n| --- | --- |\n")
        );
        assert_eq!(
            convert(
                "<table><tr><th>Name</th><th>X</th></tr><tr><td>foo|bar</td><td><strong>Y</strong></td></tr></table>"
            ),
            "| Name | X |\n| --- | --- |\n| foo\\|bar | **Y** |"
        );
        assert_eq!(
            convert("<table><tr><td colspan='2'>A</td></tr><tr><td>€</td><td>2</td></tr></table>"),
            "| A |  |\n| --- | --- |\n| € | 2 |\n"
        );
        assert_eq!(
            formatted(
                "a b",
                1..2,
                "<table class='diff-table'><tr><td>num</td></tr></table>",
                "a\n```"
            )
            .as_deref(),
            Some("\n````\na\n```\n````\n")
        );
    }
    #[test]
    fn style_and_semantic_elements_keep_markdown() {
        assert_eq!(
            convert("<p><b>A</b> <em>B</em> <s>old</s> <code>foo</code></p>"),
            "**A** *B* ~~old~~ `foo`"
        );
        assert_eq!(
            convert("<h2>Title</h2><ul><li>A</li><li>B</li></ul>"),
            "## Title\n\n- A\n- B"
        );
        assert_eq!(
            convert("<strong style='font-weight: normal'><b>A</b> body</strong>"),
            "**A** body"
        );
        assert_eq!(
            convert(
                "<span style='font-weight:700'>bold</span> <span style='font-style: italic'>word</span>"
            ),
            "**bold** *word*"
        );
        assert_eq!(
            convert("<blockquote>one &amp; two</blockquote>"),
            "> one & two"
        );
        assert_eq!(
            convert("<a href='https://example.org/a(1)'>guide</a>"),
            "[guide](https://example.org/a%281%29)"
        );
        assert_eq!(
            convert("<pre><code class='language-rust'>fn x() {}\n</code></pre>"),
            "```rust\nfn x() {}\n```"
        );
    }

    #[test]
    fn mattermost_visible_labels_and_line_numbers_are_not_source() {
        assert_eq!(
            convert(
                "<span data-mention='alex'>Alex Smith</span> <a class='mention-link' data-channel-mention='dev'>Developers</a> <a class='mention-link'>#build</a>"
            ),
            "@alex ~dev #build"
        );
        let label = "<div class='post-code__overlay'><span class='post-code__language'>C++</span>Copy</div>";
        let code = "<code><span class='post-code__line'>a <b>&lt;</b> b</span><span class='post-code__line'>```</span></code>";
        assert_eq!(
            convert(&format!("<div class='post-code'>{label}42{code}</div>")),
            "````cpp\na < b\n```\n````"
        );
        assert_eq!(
            convert("<div class='post-code' data-markdown-source='raw&#10;text'>copy 42</div>"),
            "```\nraw\ntext\n```"
        );
        assert_eq!(
            convert("<div class='post-code'><code>raw</code></div>"),
            "```\nraw\n```"
        );
    }
    #[test]
    fn fall_back_without_escaping_plain_text_or_inserting_hidden_resources() {
        for html in [
            "",
            "<div>text *here*</div>",
            "<b style='font-weight:400'>word</b>",
            "<i style='font-style: normal'>letter</i>",
            "<button><em>Copy</em></button>",
            &format!("{}x{}", "<b>".repeat(100), "</b>".repeat(100)),
        ] {
            assert!(formatted("", 0..0, html, "word").is_none());
        }
        let html = "<b>word</b>";
        assert!(formatted("label", 0..5, html, "https://example.org").is_none());
        assert!(formatted("```\n", 4..4, html, "word").is_none());
        assert!(formatted("a `inline`", 4..4, html, "word").is_none());
        assert_eq!(
            formatted("`inline`a", 9..9, html, "word").as_deref(),
            Some("**word**")
        );
        assert_eq!(
            convert(
                "<div class='post-code' data-markdown-source='raw'><div><span class='post-code__language'>TypeScript</span></div></div>"
            ),
            "```\nraw\n```"
        );
        assert!(formatted("", 0..0, &"X".repeat(LIMIT + 1), "plain").is_none());
        assert_eq!(
            convert(
                "<a href='file:///home/hidden'>file</a> <a href='javascript:alert(1)'>label</a> <script>alert('no')</script><style>body { color: red }</style><img src='http://localhost/private' alt='image'><span hidden>secret</span>"
            ),
            "file label image"
        );
        assert_eq!(
            formatted("", 0..0, "<p>only HTML</p>", "").as_deref(),
            Some("only HTML")
        );
    }
}
