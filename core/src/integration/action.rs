use super::{Color, label, link, on, safe_id};
use crate::{CommandReply, Result, Session, field, response, transfer::Id};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Choice {
    pub text: String,
    pub value: String,
}
impl Choice {
    fn parse(raw: &Value) -> Option<Self> {
        let text = label(raw, "text");
        let value = raw["value"].as_str()?;
        if text.is_empty() || value.is_empty() {
            return None;
        }
        Some(Self {
            text,
            value: value.into(),
        })
    }
}
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Source {
    Button,
    Static(Vec<Choice>),
    Users,
    Channels,
}
impl Source {
    fn permits(&self, value: &str) -> bool {
        match self {
            Self::Button => value.is_empty(),
            Self::Static(choices) => choices.iter().any(|o| o.value == value),
            Self::Users | Self::Channels => safe_id(value),
        }
    }
    pub(super) fn select(raw: &Value) -> Option<Self> {
        match raw["data_source"].as_str().unwrap_or_default() {
            "" => {
                let mut seen = HashSet::new();
                let rows = raw["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(1000)
                    .filter_map(Choice::parse)
                    .filter(|o| seen.insert(o.value.clone()))
                    .collect();
                Some(Self::Static(rows))
            }
            "users" => Some(Self::Users),
            "channels" => Some(Self::Channels),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Action {
    post: String,
    id: String,
    cookie: String,
    pub name: String,
    pub color: Color,
    pub tooltip: String,
    pub source: Source,
    pub disabled: bool,
    pub default: String,
}
impl Action {
    #[must_use]
    pub fn post(&self) -> &str {
        &self.post
    }
    pub(super) fn parse(raw: &Value, post: &str) -> Option<Self> {
        let id = field(raw, "id");
        let name = label(raw, "name");
        if !safe_id(&id) || name.is_empty() {
            return None;
        }
        let source = match raw["type"].as_str().unwrap_or_default() {
            "button" | "" => Source::Button,
            "select" => Source::select(raw)?,
            _ => return None,
        };
        let cookie = field(raw, "cookie");
        Some(Self {
            post: post.into(),
            id,
            name,
            color: Color::parse(&raw["style"]),
            tooltip: label(raw, "tooltip"),
            disabled: on(&raw["disabled"])
                || matches!(&source,Source::Static(v) if v.is_empty())
                || cookie.len() > 65536,
            default: field(raw, "default_option"),
            cookie,
            source,
        })
    }
    #[must_use]
    pub fn caption(&self) -> &str {
        if let Source::Static(options) = &self.source
            && let Some(choice) = options.iter().find(|o| o.value == self.default)
        {
            return &choice.text;
        }
        &self.name
    }
    #[must_use]
    pub fn press(&self, value: &str) -> Option<Press> {
        if self.disabled || !self.source.permits(value) {
            return None;
        }
        Some(Press {
            ticket: Id::new_v4(),
            post: self.post.clone(),
            id: self.id.clone(),
            cookie: self.cookie.clone(),
            value: value.into(),
        })
    }
}

pub struct Press {
    ticket: Id,
    post: String,
    id: String,
    cookie: String,
    value: String,
}
impl Press {
    #[must_use]
    pub const fn ticket(&self) -> Id {
        self.ticket
    }
    #[must_use]
    pub fn post(&self) -> &str {
        &self.post
    }
}

impl Session {
    pub(crate) fn interact(&self, press: &Press) -> Result<CommandReply> {
        let path = format!("posts/{}/actions/{}", press.post, press.id);
        let mut payload = json!({"selected_option":press.value,"integration_format":"attachment"});
        if !press.cookie.is_empty() {
            payload["cookie"] = json!(press.cookie);
        }
        let reply = response(self.request(Method::POST, &path).json(&payload))?;
        if reply["status"] != "OK" {
            return Err("The integration did not confirm the action");
        }
        Ok(CommandReply {
            message: String::new(),
            trigger: field(&reply, "trigger_id"),
            redirect: link(&reply, "goto_location").unwrap_or_default(),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    Users,
    Channels,
}

impl Session {
    pub(crate) fn integration_choices(
        &self,
        team: String,
        kind: Lookup,
        query: String,
    ) -> Result<Vec<crate::Item>> {
        let error = "Could not load choices";
        if !safe_id(&team) || query.len() > 1024 {
            return Err(error);
        }
        let action = match kind {
            Lookup::Users => crate::Directory::People(query),
            Lookup::Channels => crate::Directory::Browse(query),
        };
        let crate::Event::Found(_, _, mut rows) = self.directory(team, action)? else {
            return Err(error);
        };
        rows.retain(|r| safe_id(&r.id) && !r.name.trim().is_empty());
        Ok(rows)
    }
}
