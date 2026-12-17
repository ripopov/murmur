//! Server-provided Slack-compatible message attachments. Treat action cookies
//! as opaque and pass them only to the account's own Mattermost API.
mod action;
#[cfg(test)]
mod tests;
use crate::{Capabilities, Feature, field, links::web_url, quote::safe_id};
pub use action::{Action, Choice, Lookup, Press, Source};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Color {
    Default,
    Primary,
    Good,
    Warning,
    Danger,
    Hex(u32),
}

impl Color {
    fn parse(value: &Value) -> Self {
        match value.as_str().unwrap_or_default() {
            "primary" => Self::Primary,
            "success" | "good" => Self::Good,
            "warning" => Self::Warning,
            "danger" => Self::Danger,
            s if s.len() == 7
                && s.starts_with('#')
                && s[1..].bytes().all(|c| c.is_ascii_hexdigit()) =>
            {
                u32::from_str_radix(&s[1..], 16).map_or(Self::Default, Self::Hex)
            }
            _ => Self::Default,
        }
    }
}

fn label(row: &Value, key: &str) -> String {
    row[key]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(512)
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .collect::<String>()
        .trim()
        .to_owned()
}

fn link(row: &Value, key: &str) -> Option<String> {
    let s = row[key].as_str()?.trim();
    web_url(s, 8192).then(|| s.to_owned())
}
fn on(flag: &Value) -> bool {
    flag == true || flag == "true"
}

pub struct Presentation {
    pub webhook: bool,
    name: String,
    avatar: Option<String>,
    emoji: String,
    pub cards: Vec<Card>,
}
impl Presentation {
    pub(super) fn parse(raw: &Value) -> Option<Arc<Self>> {
        let props = &raw["props"];
        let webhook = on(&props["from_webhook"]);
        let items = props["attachments"].as_array();
        if (!webhook && items.is_none()) || crate::burn::protected(raw) {
            return None;
        }
        let post = raw["id"].as_str().filter(|id| safe_id(id))?;
        let cards: Vec<_> = items
            .into_iter()
            .flatten()
            .take(100)
            .filter_map(|a| Card::parse(a, post))
            .collect();
        if cards.is_empty() && !webhook {
            return None;
        }
        Some(Arc::new(Self {
            webhook,
            name: label(props, "override_username"),
            avatar: link(props, "override_icon_url"),
            emoji: label(props, "override_icon_emoji"),
            cards,
        }))
    }
    #[must_use]
    pub fn username(&self, caps: &Capabilities) -> Option<&str> {
        (self.webhook && caps.enabled(Feature::OverrideUsername) && !self.name.is_empty())
            .then_some(self.name.as_str())
    }
    #[must_use]
    pub fn icon_url(&self, caps: &Capabilities) -> Option<&str> {
        (self.webhook && caps.enabled(Feature::OverrideIcon))
            .then_some(self.avatar.as_deref())
            .flatten()
    }
    #[must_use]
    pub fn icon_emoji(&self, caps: &Capabilities) -> Option<&str> {
        let name = self.emoji.trim_matches(':');
        (self.webhook && caps.enabled(Feature::OverrideIcon) && safe_id(name)).then_some(name)
    }
}

pub struct Field {
    pub title: String,
    pub value: String,
    pub short: bool,
}
impl Field {
    fn parse(raw: &Value) -> Option<Self> {
        let title = label(raw, "title");
        let value = match &raw["value"] {
            Value::String(s) => s.clone(),
            Value::Number(_) | Value::Bool(_) => raw["value"].to_string(),
            _ => String::new(),
        };
        if title.is_empty() && value.trim().is_empty() {
            return None;
        }
        Some(Self {
            title,
            value,
            short: on(&raw["short"]),
        })
    }
}

pub struct Card {
    pub color: Color,
    pub pretext: String,
    pub author: String,
    pub author_link: Option<String>,
    pub author_icon: Option<String>,
    pub title: String,
    pub title_link: Option<String>,
    pub text: String,
    pub image: Option<String>,
    pub thumb: Option<String>,
    pub fields: Vec<Field>,
    pub footer: String,
    pub footer_icon: Option<String>,
    pub timestamp: Option<i64>,
    pub actions: Vec<Action>,
}
impl Card {
    fn parse(raw: &Value, post: &str) -> Option<Self> {
        if !raw.is_object() || crate::burn::protected(raw) {
            return None;
        }
        let fields = raw["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .take(100)
            .filter_map(Field::parse)
            .collect();
        let actions = raw["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .take(100)
            .filter_map(|a| Action::parse(a, post))
            .collect();
        let timestamp = crate::positive(&raw["ts"])
            .and_then(|seconds| seconds.checked_mul(1000))
            .filter(|&t| jiff::Timestamp::from_millisecond(t).is_ok());
        let mut row = Self {
            color: Color::parse(&raw["color"]),
            pretext: field(raw, "pretext"),
            author: label(raw, "author_name"),
            author_link: link(raw, "author_link"),
            author_icon: link(raw, "author_icon"),
            title: field(raw, "title"),
            title_link: link(raw, "title_link"),
            text: field(raw, "text"),
            image: link(raw, "image_url"),
            thumb: link(raw, "thumb_url"),
            fields,
            actions,
            footer: field(raw, "footer"),
            footer_icon: link(raw, "footer_icon"),
            timestamp,
        };
        if row.pretext.trim().is_empty()
            && row.author.is_empty()
            && row.title.trim().is_empty()
            && row.text.trim().is_empty()
            && row.fields.is_empty()
            && row.actions.is_empty()
            && row.image.is_none()
            && row.thumb.is_none()
            && row.footer.trim().is_empty()
        {
            row.text = field(raw, "fallback");
            if row.text.trim().is_empty() {
                return None;
            }
        }
        Some(row)
    }
}
