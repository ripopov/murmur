//! Render only snapshots supplied in permission-checked permalink embeds.
//! Never fetch a withheld post to construct a preview.
use crate::{Attachment, Post, field, quote::safe_id};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone)]
pub struct Embed {
    pub id: String,
    pub author: String,
    pub channel: String,
    pub message: String,
    pub files: Vec<Attachment>,
}

#[derive(Default)]
struct Lines {
    fence: Option<(u8, usize)>,
}
impl Lines {
    fn prose(&mut self, line: &str) -> bool {
        let start = line.trim_start_matches(' ');
        if line.len() - start.len() > 3 {
            return false;
        }
        if let Some((c, n)) = self.fence {
            let count = start.bytes().take_while(|b| *b == c).count();
            if count >= n && start[count..].trim().is_empty() {
                self.fence = None;
            }
            return false;
        }
        if let Some(&c @ (b'\x60' | b'~')) = start.as_bytes().first() {
            let count = start.bytes().take_while(|b| *b == c).count();
            if count >= 3 {
                self.fence = Some((c, count));
                return false;
            }
        }
        !start.starts_with(['>', '\t'])
    }
}

fn references(line: &str, id: &str) -> bool {
    line.split("/pl/")
        .skip(1)
        .filter_map(|s| s.strip_prefix(id))
        .any(|tail| {
            tail.as_bytes()
                .first()
                .is_none_or(|b| !b.is_ascii_alphanumeric() && !matches!(b, b'_' | b'/' | b'-'))
        })
}

impl Embed {
    pub(super) fn read(raw: &Value) -> Vec<Self> {
        let message = raw["message"].as_str().unwrap_or_default();
        let mut seen = HashSet::new();
        raw["metadata"]["embeds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| {
                if v["type"] != "permalink" {
                    return None;
                }
                let data = &v["data"];
                let post = &data["post"];
                if crate::burn::protected(post)
                    || post.as_object().is_none_or(serde_json::Map::is_empty)
                    || post["delete_at"].as_i64().unwrap_or_default() != 0
                {
                    return None;
                }
                let body_id = field(post, "id");
                let id = data["post_id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&body_id);
                if !safe_id(id)
                    || (!body_id.is_empty() && id != body_id)
                    || !seen.insert(id.to_owned())
                {
                    return None;
                }
                let mut lines = Lines::default();
                if !message
                    .lines()
                    .any(|line| lines.prose(line) && references(line, id))
                {
                    return None;
                }
                Some(Self {
                    id: id.to_owned(),
                    author: field(post, "user_id"),
                    channel: field(data, "channel_display_name"),
                    message: field(post, "message"),
                    files: Attachment::parse(post),
                })
            })
            .take(10)
            .collect()
    }
}
impl Post {
    /// Keep the full source for copy, searching and edits.
    #[must_use]
    pub fn display_body(&self) -> &str {
        if self.embeds.is_empty() {
            return &self.body;
        }
        let (before, last) = self.body.rsplit_once('\n').unwrap_or(("", &self.body));
        let Ok(url) = reqwest::Url::parse(last.trim()) else {
            return &self.body;
        };
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || last.trim().chars().any(char::is_whitespace)
            || !self
                .embeds
                .iter()
                .any(|e| url.path().ends_with(&format!("/pl/{}", e.id)))
        {
            return &self.body;
        }
        let mut lines = Lines::default();
        for line in before.lines() {
            lines.prose(line);
        }
        if lines.prose(last) {
            before
        } else {
            &self.body
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_a_matching_server_snapshot_in_prose_hides_the_link() {
        let id = "abcdefghijklmnopqrstuvwx12";
        let url = format!("https://canonical.example/team/pl/{id}");
        let mut embed = json!({"type":"permalink","data":{"post_id":id,"post":{"id":id,"message":"original text"}}});
        let parse = |text: &str, embeds: Value| {
            Post::parse(&json!({"message":text,"metadata":{"embeds":embeds}}))
        };
        let quote = format!("> [User A](/_redirect/pl/{id})\n> excerpt");
        let fence = "~~~";
        for text in [
            quote.clone(),
            format!("> > {url}"),
            format!("{quote}\n\n{fence}\n{url}\n{fence}"),
            format!("{fence}\n{url}"),
            format!("{url}-other"),
            format!("    {url}"),
        ] {
            let p = parse(&text, json!([embed]));
            assert!(p.embeds.is_empty());
            assert_eq!(p.display_body(), text);
        }
        for before in [
            "Comment".to_owned(),
            format!("{quote}\n"),
            format!("{fence}\n> {url}\n{fence}\n"),
        ] {
            let text = format!("{before}\n{url}");
            let p = parse(&text, json!([embed, embed]));
            assert_eq!(p.embeds.len(), 1);
            assert_eq!(p.display_body(), before);
            assert_eq!(p.body, text);
            assert_eq!(parse(&text, json!([])).display_body(), text);
        }
        assert_eq!(parse(&url, json!([embed])).display_body(), "");
        let another = "https://canonical.example/team/pl/other";
        assert_eq!(parse(another, json!([embed])).display_body(), another);
        for text in [
            format!("{url}\n{fence}\n{url}"),
            format!("{url}\nsome text"),
            format!("{url}\nhttps://unrelated.example/test"),
        ] {
            assert_eq!(parse(&text, json!([embed])).display_body(), text);
        }
        let apostrophe = "\x60\x60\x60";
        let code = format!("{url}\n{apostrophe}\n{url}");
        assert_eq!(parse(&code, json!([embed])).display_body(), code);
        assert!(
            parse(&url, json!([{"type":"image","data":null}]))
                .embeds
                .is_empty()
        );
        embed["data"]["post"]["id"] = json!("unrelated");
        assert_eq!(parse(&url, json!([embed])).display_body(), url);
        embed["data"]["post"] = Value::Null;
        assert_eq!(parse(&url, json!([embed])).display_body(), url);
    }
}
