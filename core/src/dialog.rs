//! Interactive dialogs from existing integrations. Both the authenticated
//! reply to an action and the corresponding socket event must be present.
//!
//! An inbox and its consumed triggers belong to a single live account.
mod dates;
mod form;
mod request;
#[cfg(test)]
mod tests;
mod values;

use crate::{Result, field, links::web_url, quote::safe_id};
use serde_json::Value;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub use dates::DateSpec;
pub use form::{Element, Form, Kind, TextKind};
pub use request::{Action, Reply, Request};
pub use values::{Answers, Issues};

pub const MAX_OPEN: usize = 3;
const INVALID: &str = "The integration returned an invalid form";
const LIMIT: usize = 32;
const LIFETIME: Duration = Duration::from_secs(60);

fn endpoint(value: &str) -> bool {
    web_url(value, 8192)
        || (value.starts_with("/plugins/")
            && !value.contains("..")
            && !value.contains("//")
            && !value.contains('\\')
            && value.len() <= 8192
            && !value.chars().any(|c| c.is_control() || c.is_whitespace()))
}

pub struct Open {
    trigger: String,
    raw: Value,
}
impl Open {
    pub(super) fn parse(data: &Value) -> Option<Self> {
        let raw = match &data["dialog"] {
            Value::String(s) if s.len() <= 1_048_576 => serde_json::from_str::<Value>(s).ok()?,
            object @ Value::Object(_) => object.clone(),
            _ => return None,
        };
        let trigger = field(&raw, "trigger_id");
        safe_id(&trigger).then_some(Self { trigger, raw })
    }
}

struct Scope {
    team: String,
    channel: String,
}

pub struct Dialog {
    scope: Scope,
    url: String,
    pub form: Form,
    previous: Answers,
    files: Vec<String>,
}

impl Dialog {
    fn open(scope: Scope, raw: &Value) -> Result<Self> {
        let url = field(raw, "url");
        let channel = field(raw, "channel_id");
        if !endpoint(&url) || (!channel.is_empty() && channel != scope.channel) {
            return Err(INVALID);
        }
        Ok(Self {
            scope,
            url,
            form: Form::parse(&raw["dialog"])?,
            previous: Answers::default(),
            files: vec![],
        })
    }
    #[must_use]
    pub fn team(&self) -> &str {
        &self.scope.team
    }
    #[must_use]
    pub fn channel(&self) -> &str {
        &self.scope.channel
    }
}

enum Part {
    Event(Value),
    Permit(Scope),
    Consumed,
}
struct Waiting {
    key: String,
    at: Instant,
    half: Part,
}

#[derive(Default)]
pub struct Inbox {
    waiting: VecDeque<Waiting>,
}
impl Inbox {
    /// # Errors
    /// A matching command may have supplied an invalid or unsupported form.
    pub fn received(&mut self, event: Open) -> Result<Option<Dialog>> {
        self.pair(event.trigger, Part::Event(event.raw), Instant::now())
    }
    /// # Errors
    /// Rejects mismatched channels or invalid dialog definitions.
    pub fn authorize(
        &mut self,
        trigger: &str,
        team: &str,
        channel: &str,
    ) -> Result<Option<Dialog>> {
        if !safe_id(trigger) || !safe_id(team) || !safe_id(channel) {
            return Ok(None);
        }
        self.pair(
            trigger.into(),
            Part::Permit(Scope {
                team: team.into(),
                channel: channel.into(),
            }),
            Instant::now(),
        )
    }
    fn pair(&mut self, key: String, part: Part, now: Instant) -> Result<Option<Dialog>> {
        self.waiting
            .retain(|row| now.saturating_duration_since(row.at) < LIFETIME);
        if let Some(row) = self.waiting.iter_mut().find(|row| row.key == key) {
            let existing = std::mem::replace(&mut row.half, Part::Consumed);
            return match (existing, part) {
                (Part::Permit(scope), Part::Event(raw))
                | (Part::Event(raw), Part::Permit(scope)) => Dialog::open(scope, &raw).map(Some),
                (original, _) => {
                    row.half = original;
                    Ok(None)
                }
            };
        }
        if self.waiting.len() >= LIMIT {
            self.waiting.pop_front();
        }
        self.waiting.push_back(Waiting {
            key,
            at: now,
            half: part,
        });
        Ok(None)
    }
}
