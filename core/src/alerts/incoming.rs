use super::{Context, Preview};
use crate::{Post, Profile, activity, field, quote::safe_id};
use serde_json::Value;

/// Early extraction keeps notification processing independent of the timeline.
#[derive(Clone)]
pub struct Incoming {
    pub channel: String,
    pub kind: String,
    pub team: String,
    pub id: String,
    pub root: String,
    pub time: i64,
    pub(super) silent: bool,
    pub(super) mentioned: bool,
    pub(super) followed: bool,
    sender: String,
    room: String,
    message: Option<String>,
    plain: String,
}

fn contains(list: &Value, me: &str) -> bool {
    let parsed;
    let value = if let Some(text) = list.as_str() {
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return false;
        };
        parsed = value;
        &parsed
    } else {
        list
    };
    value
        .as_array()
        .is_some_and(|ids| ids.iter().any(|id| id == me))
}

fn clean(text: &str, limit: usize) -> String {
    let safe: String = text
        .chars()
        .take(limit)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .collect();
    safe.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn attached(raw: &Value) -> &str {
    raw["props"]["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .take(10)
        .flat_map(|row| {
            ["fallback", "pretext", "text", "title"]
                .into_iter()
                .filter_map(|f| row[f].as_str())
        })
        .find(|t| !t.is_empty())
        .unwrap_or_default()
}

pub(super) fn complete_word(text: &str, range: std::ops::Range<usize>) -> bool {
    let boundary = |c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-' | '@');
    let rest = &text[range.end..];
    let continuing = text[range.clone()].starts_with('@')
        && rest
            .strip_prefix('.')
            .and_then(|r| r.chars().next())
            .is_some_and(char::is_alphanumeric);
    !continuing
        && text[..range.start].chars().next_back().is_none_or(boundary)
        && rest.chars().next().is_none_or(boundary)
}
fn word(text: &str, needle: &str) -> bool {
    !needle.is_empty()
        && text
            .match_indices(needle)
            .any(|(i, _)| complete_word(text, i..i + needle.len()))
}

// A username inside code, an image or a link is not a personal
// mention. Parse it here on the socket worker, before delivery.
fn message_text(body: &str) -> String {
    use markdown::mdast::Node;
    fn collect(node: &Node, out: &mut String) {
        match node {
            Node::Text(t) => {
                out.push_str(&t.value);
                out.push(' ');
            }
            Node::Link(_) | Node::LinkReference(_) => {}
            _ => {
                if let Some(children) = node.children() {
                    for child in children {
                        collect(child, out);
                    }
                }
            }
        }
    }
    let text: String = body.chars().take(16384).collect();
    if !text.contains(['@', '[', '`']) {
        return text;
    }
    let mut out = String::new();
    if let Ok(doc) = markdown::to_mdast(&text, &markdown::ParseOptions::gfm()) {
        collect(&doc, &mut out);
    }
    out
}

impl Incoming {
    pub(crate) fn parse(data: &Value, raw: &Value, p: &Post, me: &str) -> Self {
        let props = &raw["props"];
        let restricted = raw["restricted"] == true
            || raw["redacted"] == true
            || p.kind == "burn_on_read"
            || raw["metadata"]["burn_on_read"].is_object();
        let added = p.kind == "system_add_to_channel" && props["addedUserId"] == me;
        let hidden = p.kind.starts_with("system_") && !added;
        let prohibited = hidden
            || raw["delete_at"].as_i64().unwrap_or_default() > 0
            || (props["silent_notification"] == true && props["force_notification"] != true);
        let body = if restricted {
            ""
        } else if p.body.trim().is_empty() {
            attached(raw)
        } else {
            p.body.as_str()
        };
        let preview = clean(&activity::snippet(body), 120);
        let message = (!restricted).then(|| {
            if !preview.is_empty() {
                preview
            } else if data["image"] == true {
                "Shared an image".into()
            } else if data["otherFile"] == true || !p.files.is_empty() {
                "Shared a file".into()
            } else {
                "New message".into()
            }
        });
        let name = clean(&field(data, "sender_name"), 80);
        let room = clean(&field(data, "channel_display_name"), 90);
        Self {
            channel: p.channel.clone(),
            kind: field(data, "channel_type"),
            team: field(data, "team_id"),
            id: p.id.clone(),
            root: p.root.clone(),
            time: p.time,
            silent: prohibited,
            mentioned: added || contains(&data["mentions"], me),
            followed: contains(&data["followers"], me),
            sender: if name.is_empty() {
                "Someone".into()
            } else {
                name
            },
            room: if room.is_empty() {
                "a channel".into()
            } else {
                room
            },
            plain: message_text(body),
            message,
        }
    }

    #[must_use]
    pub fn fresh(&self, now: i64) -> bool {
        now > 0
            && self.time > 0
            && (-60_000..=300_000).contains(&now.saturating_sub(self.time))
            && safe_id(&self.id)
            && safe_id(&self.channel)
            && (self.team.is_empty() || safe_id(&self.team))
            && (self.root.is_empty() || safe_id(&self.root))
    }

    pub(super) fn personal(&self, user: &Profile) -> bool {
        !user.username.is_empty()
            && word(
                &self.plain.to_lowercase(),
                &format!("@{}", user.username.to_lowercase()),
            )
    }

    pub(super) fn explicit_group_mention(&self, cx: &Context<'_>) -> bool {
        let user = cx.profile;
        let channel = !cx
            .room
            .alerts
            .ignore_channel
            .unwrap_or(!user.alerts.mentions.channel);
        let body = self.plain.to_lowercase();
        self.personal(user)
            || (user.alerts.mentions.mention_first && word(&self.plain, &user.details.first))
            || user
                .alerts
                .mentions
                .mention_keys
                .split(',')
                .any(|key| word(&body, &key.trim().to_lowercase()))
            || (channel
                && ["@all", "@channel", "@here"]
                    .iter()
                    .any(|key| word(&body, key)))
    }

    pub(super) fn text(&self, preview: Preview, kind: &str) -> (String, String) {
        if preview == Preview::Private || self.message.is_none() {
            return ("Murmur".into(), "You have a new message".into());
        }
        let title = if !self.root.is_empty() {
            if self.mentioned {
                format!("{} mentioned you in a thread", self.sender)
            } else {
                format!("{} replied in a thread", self.sender)
            }
        } else if kind == "D" {
            format!("{} messaged you", self.sender)
        } else {
            format!("{} in {}", self.sender, self.room)
        };
        let body = if preview == Preview::Sender {
            "New message".to_owned()
        } else {
            self.message.clone().unwrap_or_default()
        };
        (title, body)
    }
}
