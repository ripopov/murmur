//! Prepare display text without changing the editable Markdown or wire body.
mod mentions;
use crate::theme::icon;
use gpui_kit::{
    ClipboardItem, ElementId, SharedString,
    assets::IconName as I,
    component::{Sizable, text::TextView},
};
use mentions::Mentions;

use crate::Murmur;
use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, markdown_ast::Node,
};
use gpui_kit::{App, Image, ObjectFit, Window, img, prelude::*};
use std::{collections::HashMap, fmt::Write as _, sync::Arc};
struct ImageMarks {
    owner: gpui_kit::WeakEntity<Murmur>,
    refs: std::sync::OnceLock<HashMap<String, String>>,
    key: String,
}
struct Picture {
    url: Option<String>,
    key: SharedString,
}
impl MarkdownPlugin for ImageMarks {
    fn name(&self) -> &'static str {
        "account-image"
    }
    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let (url, alt) = match node {
            Node::Image(raw) => (Some(&raw.url), &raw.alt),
            Node::ImageReference(raw) => (
                self.refs
                    .get_or_init(|| murmur_core::media::inline::definitions(cx.source()))
                    .get(&raw.identifier),
                &raw.alt,
            ),
            _ => return None,
        };
        let url = url
            .filter(|url| murmur_core::media::inline::candidate(url))
            .cloned();
        let offset = cx.offset() + node.position()?.start.offset;
        let key = format!("{}-image-{offset}", self.key).into();
        let alt = if alt.is_empty() { "Image" } else { alt };
        Some(
            MarkdownNode::new(self.name(), Picture { url, key })
                .text(alt.to_owned())
                .markdown(cx.node_source(node).unwrap_or_default().to_owned()),
        )
    }
    fn render_inline(
        &self,
        node: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let pic = node.data::<Picture>()?;
        if let Some(source) = &pic.url {
            return self
                .owner
                .update(cx, |v, cx| {
                    InlineElement::new(
                        gpui_kit::div()
                            .id(format!("{}-alt", pic.key))
                            .role(gpui_kit::Role::Image)
                            .aria_label(node.as_text().to_owned())
                            .child(v.card_picture(pic.key.clone(), source, false, cx)),
                    )
                })
                .ok();
        }
        Some(InlineElement::new(
            gpui_kit::div().child(node.as_text().to_owned()),
        ))
    }
}
#[derive(Default)]
struct EmojiMarks(HashMap<String, Arc<Image>>);
impl MarkdownPlugin for EmojiMarks {
    fn name(&self) -> &'static str {
        "server-emoji"
    }
    fn parse(&self, node: &Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Image(raw) = node else { return None };
        let name = raw.url.strip_prefix("murmur-emoji:")?;
        if !self.0.contains_key(name) {
            return None;
        }
        let alias = format!(":{name}:");
        Some(
            MarkdownNode::new(self.name(), name.to_owned())
                .text(alias.clone())
                .markdown(alias),
        )
    }
    fn render_inline(
        &self,
        node: &MarkdownNode,
        style: &InlineRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        let key = node.data::<String>()?;
        let image = self.0.get(key)?;
        let size = style.font_size() * 1.25;
        Some(
            InlineElement::new(img(image.clone()).size(size).object_fit(ObjectFit::Contain))
                .with_baseline(style.font_size()),
        )
    }
}

use gpui_kit::{
    Entity, Hsla, WeakEntity,
    component::{
        ActiveTheme,
        text::{RangeHighlight, RenderedText, TextViewState},
    },
};
use murmur_core::alerts::Keywords;

#[derive(gpui_kit::IntoElement)]
pub struct Formatted {
    owner: WeakEntity<Murmur>,
    host: String,
    id: ElementId,
    text: String,
    marks: EmojiMarks,
    words: Option<Keywords>,
    searching: bool,
}

// Keep only the rendered document for each visible message. Highlight ranges
// address the text produced by Kit, so neither Markdown nor copy buffers change.
struct Highlighted {
    view: Entity<TextViewState>,
    source: String,
    last: Option<(RenderedText, Keywords, Hsla)>,
    revision: u64,
    personal: Option<Keywords>,
    mentions: Option<Mentions>,
}

impl Highlighted {
    fn build(
        id: &ElementId,
        text: String,
        words: Keywords,
        searching: bool,
        w: &mut Window,
        cx: &mut App,
    ) -> (TextView, Option<Mentions>, u64) {
        let palette = crate::theme::server_colors(cx).filter(|_| !searching);
        let color = palette.map_or_else(
            || cx.theme().primary.opacity(0.23),
            |p| {
                crate::theme::color(
                    p.mention_highlight_bg
                        .readable_on(p.center_channel_color.readable_on(p.center_channel_bg)),
                )
            },
        );
        let personal = palette.is_some() && text.contains('@');
        let state = w.use_keyed_state(
            SharedString::from(format!("highlights/{id}")),
            cx,
            |_, cx| Self {
                view: cx.new(|cx| TextViewState::markdown("", cx)),
                source: String::new(),
                revision: 3,
                personal: None,
                mentions: None,
                last: None,
            },
        );
        let view = state.read(cx).view.clone();
        let cached = state.read(cx);
        if cached.source != text
            || cached
                .personal
                .as_ref()
                .map_or(personal, |old| !personal || !words.same(old))
        {
            let marked = if personal {
                Mentions::prepare(&text, &words)
            } else {
                None
            };
            let source = marked
                .as_ref()
                .map_or(text.as_str(), |(text, _)| text.as_str());
            view.update(cx, |v, cx| v.set_text(source, cx));
            state.update(cx, |s, _| {
                // The inline parser captures a table of valid source offsets.
                // Reparse after edits even if the set of plugins is unchanged.
                s.revision = s.revision.wrapping_add(1);
                s.source = text;
                s.personal = personal.then(|| words.clone());
                s.mentions = marked.map(|(_, marks)| marks);
                s.last = None;
            });
        }
        let rendered = view.read(cx).rendered_text();
        let same = state
            .read(cx)
            .last
            .as_ref()
            .is_some_and(|(previous, keys, background)| {
                *previous == rendered && *background == color && words.same(keys)
            });
        if !same {
            let hits = words
                .ranges(rendered.as_str())
                .filter(|range| !personal || !rendered.as_str()[range.clone()].starts_with('@'))
                .map(|range| RangeHighlight::new(range, color));
            view.update(cx, |v, cx| {
                let _ = v.set_range_highlights(hits, cx);
            });
            state.update(cx, |s, _| s.last = Some((rendered, words, color)));
        }
        let active = state.read(cx);
        (
            TextView::new(&view),
            active.mentions.clone(),
            active.revision,
        )
    }
}
impl Murmur {
    pub fn markdown(
        &self,
        id: impl Into<ElementId>,
        source: &str,
        cx: &Context<Self>,
    ) -> Formatted {
        let mut marks = EmojiMarks::default();
        let text = prepare(source, &mut |name| {
            if let Some(image) = self.picture(name) {
                marks.0.insert(name.into(), image);
                return true;
            }
            false
        });
        Formatted {
            owner: cx.weak_entity(),
            host: self.host.clone(),
            id: id.into(),
            text,
            marks,
            searching: false,
            words: self
                .contacts
                .people
                .get(&self.me)
                .and_then(|p| p.keywords.clone()),
        }
    }
}
impl Formatted {
    pub fn search_highlights(mut self, words: Option<Keywords>) -> Self {
        self.words = words;
        self.searching = true;
        self
    }
}
impl RenderOnce for Formatted {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            owner: weak,
            host,
            id,
            text,
            marks,
            words,
            searching,
        } = self;
        let pictures = text.contains("![").then(|| ImageMarks {
            owner: weak.clone(),
            refs: std::sync::OnceLock::new(),
            key: format!("{id}"),
        });
        let (view, mentions, revision) = if let Some(words) = words {
            Highlighted::build(&id, text, words, searching, w, cx)
        } else {
            (TextView::markdown(id, text), None, 3)
        };
        let view = if pictures.is_some() || mentions.is_some() {
            let mut extensions = MarkdownExtensions::default();
            if let Some(tags) = mentions {
                extensions = extensions.plugin(tags);
            }
            if let Some(images) = pictures {
                extensions = extensions.plugin(marks).plugin(images);
            }
            view.markdown_extensions(extensions.parser_revision(revision))
        } else {
            view
        };
        // The account-aware renderer above owns all network image requests.
        // Raw HTML and embedded data must never bypass the decoder limits.
        let (family, size) = crate::theme::fonts::chat(cx);
        view.font_family(family)
            .text_size(size)
            .when(crate::theme::server_colors(cx).is_some(), |v| {
                v.style(crate::theme::code_style(
                    gpui_kit::component::ActiveTheme::theme(cx),
                ))
            })
            // MatterLeast tints inline code from the current text color,
            // independent of the syntax profile for fenced blocks.
            .inline_code_style(
                gpui_kit::StyleRefinement::default().bg(w.text_style().color.opacity(22. / 255.)),
            )
            .image_source(|_| gpui_kit::ImageSource::Custom(Arc::new(|_, _| None)))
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
            .on_link_click(move |url, _, _, cx| {
                let _ = weak.update(cx, |v, cx| {
                    if url.starts_with("/_redirect/pl/") {
                        if let Some(id) = murmur_core::quote::linked_post(&host, url) {
                            v.locate(id, cx);
                        }
                    } else if url.starts_with("https://")
                        || url.starts_with("http://")
                        || url.starts_with("mattermost://")
                    {
                        cx.emit(crate::AccountEvent::Link(url.to_string()));
                    }
                });
            })
    }
}
#[cfg(test)]
fn display(source: &str) -> String {
    prepare(source, &mut |_| false)
}
fn prepare(source: &str, custom: &mut impl FnMut(&str) -> bool) -> String {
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
            inline(line, &mut result, &mut code, custom);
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
fn inline(
    mut text: &str,
    out: &mut String,
    code: &mut usize,
    custom: &mut impl FnMut(&str) -> bool,
) {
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
            && let Some(name) = alias(&text[1..])
        {
            if let Some(symbol) = murmur_core::emoji::lookup(name) {
                out.push_str(symbol.glyph);
            } else if murmur_core::custom::allowed(name) && custom(name) {
                let _ = write!(out, "![{name}](murmur-emoji:{name})");
            } else {
                out.push(':');
                text = &text[1..];
                continue;
            }
            text = &text[name.len() + 2..];
        } else {
            out.push_str(&text[..1]);
            text = &text[1..];
        }
    }
}
fn alias(after: &str) -> Option<&str> {
    let end = after
        .bytes()
        .take(80)
        .position(|c| !c.is_ascii_alphanumeric() && !matches!(c, b'+' | b'-' | b'_' | b'.'))?;
    (end > 0 && after.as_bytes()[end] == b':').then_some(&after[..end])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_images_use_exact_identifiers_outside_code_only() {
        let text = prepare("hello :orbit-ok: `:orbit-ok:` :other: :wave:", &mut |n| {
            n == "orbit-ok"
        });
        assert_eq!(
            text,
            "hello ![orbit-ok](murmur-emoji:orbit-ok) `:orbit-ok:` :other: 👋"
        );
    }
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
