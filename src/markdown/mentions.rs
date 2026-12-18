//! Native inline mentions keep their original text for selection and copying.
//! Only tokens generated for the current text and account have a matching entry.
use super::{
    InlineElement, InlineRenderContext, Keywords, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, Node,
};
use crate::theme;
use gpui_kit::{App, Window, div, prelude::*};
use std::{collections::BTreeMap, fmt::Write as _, sync::Arc};

#[derive(Clone)]
pub(super) struct Mentions(Arc<BTreeMap<usize, String>>);

impl Mentions {
    pub(super) fn prepare(source: &str, keys: &Keywords) -> Option<(String, Self)> {
        let spans = keys.mentions(source);
        if spans.is_empty() {
            return None;
        }
        let mut labels = BTreeMap::new();
        let mut tagged = String::with_capacity(source.len());
        let mut start = 0;
        for span in spans {
            let label = &source[span.clone()];
            tagged.push_str(&source[start..span.start]);
            let offset = tagged.len();
            labels.insert(offset, label.to_owned());
            let _ = write!(tagged, "![{label}](murmur-mention:{offset})");
            start = span.end;
        }
        tagged.push_str(&source[start..]);
        Some((tagged, Self(Arc::new(labels))))
    }
}

impl MarkdownPlugin for Mentions {
    fn name(&self) -> &'static str {
        "themed-mention"
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Image(raw) = node else { return None };
        let offset = cx.offset() + node.position()?.start.offset;
        let label = self.0.get(&offset)?;
        if raw.alt != *label
            || raw
                .url
                .strip_prefix("murmur-mention:")?
                .parse::<usize>()
                .ok()?
                != offset
        {
            return None;
        }
        Some(
            MarkdownNode::new(self.name(), ())
                .text(label.clone())
                .markdown(label.clone())
                .accessibility_label(label.clone()),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        style: &InlineRenderContext,
        w: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let p = theme::server_colors(cx)?;
        let label = gpui_kit::SharedString::from(node.as_text().to_owned());
        let run = style.text_style().to_run(label.len());
        let line = w
            .text_system()
            .shape_line(label.clone(), style.font_size(), &[run], None);
        // Match Kit's centered baseline for the surrounding shaped text,
        // including fonts with different ascender and descender metrics.
        let baseline = (style.line_height() - line.ascent - line.descent) / 2. + line.ascent;
        let bg = p.mention_highlight_bg;
        let fg = p.mention_highlight_link.readable_on(bg);
        Some(
            InlineElement::new(
                div()
                    .rounded_sm()
                    .px_0p5()
                    .bg(theme::color(bg))
                    .text_color(theme::color(fg))
                    .text_size(style.font_size())
                    .line_height(style.line_height())
                    .whitespace_nowrap()
                    .child(label),
            )
            .with_baseline(baseline),
        )
    }
}
