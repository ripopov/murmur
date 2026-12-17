//! Priorities, acknowledgements and reminders. Reminders use Unix seconds.
//! Scheduled posts and the ordinary post metadata use milliseconds.
use crate::{Capabilities, Event, Feature, Post, Result, Session, field, quote::safe_id, response};
use jiff::{Timestamp, ToSpan, Zoned, civil::DateTime};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    #[default]
    Standard,
    Important,
    Urgent,
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Priority {
    pub level: Level,
    pub ack: bool,
    pub persistent: bool,
}
impl Priority {
    #[must_use]
    pub const fn active(self) -> bool {
        !matches!(self.level, Level::Standard) || self.ack
    }
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self.level {
            Level::Standard => "Standard",
            Level::Important => "Important",
            Level::Urgent => "Urgent",
        }
    }
    pub(super) fn parse(data: &Value) -> Self {
        let level = match data["priority"].as_str() {
            Some("urgent") => Level::Urgent,
            Some("important") => Level::Important,
            Some("") | None => Level::Standard,
            _ => return Self::default(),
        };
        Self {
            level,
            ack: data["requested_ack"] == true,
            persistent: level == Level::Urgent && data["persistent_notifications"] == true,
        }
    }
    pub(super) fn json(self) -> Value {
        if !self.active() {
            return Value::Null;
        }
        let name = match self.level {
            Level::Standard => "",
            Level::Important => "important",
            Level::Urgent => "urgent",
        };
        let mut data = json!({"priority":name,"requested_ack":self.ack});
        if self.level == Level::Urgent && self.persistent {
            data["persistent_notifications"] = json!(true);
        }
        data
    }
    #[must_use]
    pub fn problem(self, config: &Capabilities, root: &str, body: &str) -> Option<&'static str> {
        if !self.active() {
            return None;
        }
        if !root.is_empty() {
            return Some("Message priority is only available for new conversations");
        }
        if !config.enabled(Feature::Priority) {
            return Some("Message priority is disabled on this server");
        }
        if self.ack && !config.enabled(Feature::Acknowledgements) {
            return Some("Acknowledgements are unavailable on this server");
        }
        if self.persistent {
            if !config.enabled(Feature::Persistent) || self.level != Level::Urgent {
                return Some("Persistent notifications are unavailable");
            }
            return check_mentions(body, config.recipient_limit);
        }
        None
    }
}
fn check_mentions(body: &str, limit: usize) -> Option<&'static str> {
    let mut names = HashSet::new();
    for (at, _) in body.match_indices('@') {
        if body[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        let name = body[at + 1..]
            .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
            .next()
            .unwrap_or_default()
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if matches!(name.as_str(), "channel" | "all" | "here") {
            return Some("Persistent notifications need individual mentions");
        }
        if !name.is_empty() {
            names.insert(name);
        }
    }
    if names.is_empty() {
        Some("Mention a person to use persistent notifications")
    } else if names.len() > limit {
        Some("Too many recipients for persistent notifications")
    } else {
        None
    }
}

#[derive(Clone, Copy)]
pub enum When<'a> {
    Minutes(i32),
    Tomorrow,
    Monday,
    Custom(&'a str),
}
impl When<'_> {
    /// Interpret a preset in the user's time zone, rejecting skipped or
    /// ambiguous wall times so the user can choose another minute.
    ///
    /// # Errors
    /// Returns an error for an invalid or elapsed time.
    pub fn resolve(self, now: &Zoned) -> Result<Timestamp> {
        let at = match self {
            Self::Minutes(n) => now.checked_add(n.minutes()),
            Self::Tomorrow | Self::Monday => {
                let offset = if matches!(self, Self::Monday) {
                    7 - now.weekday().to_monday_zero_offset()
                } else {
                    1
                };
                now.date().checked_add(offset.days()).and_then(|date| {
                    now.time_zone()
                        .to_ambiguous_zoned(date.at(9, 0, 0, 0))
                        .unambiguous()
                })
            }
            Self::Custom(local) => DateTime::strptime("%Y-%m-%d %H:%M", local.trim())
                .and_then(|t| now.time_zone().to_ambiguous_zoned(t).unambiguous()),
        }
        .map_err(|_| "Enter an unambiguous local time as YYYY-MM-DD HH:MM")?;
        if at <= *now {
            return Err("Choose a time in the future");
        }
        Ok(at.timestamp())
    }
}
pub type Acknowledgements = BTreeMap<String, i64>;

#[derive(Clone)]
pub struct Receipt {
    pub post: String,
    pub user: String,
    pub time: Option<i64>,
}
impl Receipt {
    pub(super) fn parse(data: &Value, added: bool) -> Option<Self> {
        let post = field(data, "post_id");
        let user = field(data, "user_id");
        if !safe_id(&post) || !safe_id(&user) {
            return None;
        }
        let time = if added {
            Some(data["acknowledged_at"].as_i64()?)
        } else {
            None
        };
        Some(Self { post, user, time })
    }
}
impl Post {
    pub(super) fn acknowledgements(v: &Value) -> Acknowledgements {
        v["metadata"]["acknowledgements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| Receipt::parse(row, true))
            .filter(|a| v["id"] == a.post)
            .filter_map(|a| Some((a.user, a.time?)))
            .collect()
    }
    pub fn receipt(&mut self, receipt: &Receipt) {
        if self.id == receipt.post {
            if let Some(at) = receipt.time {
                self.acknowledgements.insert(receipt.user.clone(), at);
            } else {
                self.acknowledgements.remove(&receipt.user);
            }
        }
    }
}
impl Session {
    pub(super) fn remind(&self, id: &str, time: i64) -> Result<()> {
        if !safe_id(id) || time <= Timestamp::now().as_second() {
            return Err("Choose a future reminder time");
        }
        response(
            self.request(
                Method::POST,
                &format!("users/{}/posts/{id}/reminder", self.me),
            )
            .json(&json!({"target_time":time})),
        )?;
        Ok(())
    }
    pub(super) fn acknowledge(&self, id: String, add: bool) -> Result<Event> {
        if !safe_id(&id) || !self.config.enabled(Feature::Acknowledgements) {
            return Err("Acknowledgements unavailable");
        }
        let route = format!("users/{}/posts/{id}/ack", self.me);
        let receipt = if add {
            Receipt::parse(&response(self.request(Method::POST, &route))?, true)
                .ok_or("Malformed acknowledgement")?
        } else {
            response(self.request(Method::DELETE, &route))?;
            Receipt {
                post: id,
                user: self.me.clone(),
                time: None,
            }
        };
        Ok(Event::Acknowledged(receipt))
    }
}

/// A server-generated, viewer-only message. Never part of persisted history.
pub struct Ephemeral {
    pub id: String,
    pub channel: String,
    pub message: String,
    pub reminder: Option<(String, Timestamp)>,
    pub presentation: Option<std::sync::Arc<crate::integration::Presentation>>,
}
impl Ephemeral {
    pub(super) fn parse(raw: &Value) -> Option<Self> {
        if crate::burn::protected(raw) {
            return None;
        }
        let id = field(raw, "id");
        let channel = field(raw, "channel_id");
        let message = field(raw, "message");
        let presentation = crate::integration::Presentation::parse(raw);
        if !safe_id(&id)
            || !safe_id(&channel)
            || (message.trim().is_empty() && presentation.is_none())
        {
            return None;
        }
        let props = &raw["props"];
        let reminder = (props["type"] == "reminder")
            .then(|| {
                let post = field(props, "post_id");
                let time = Timestamp::from_second(props["target_time"].as_i64()?).ok()?;
                safe_id(&post).then_some((post, time))
            })
            .flatten();
        Some(Self {
            id,
            channel,
            message,
            reminder,
            presentation,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{Command, Workspace, outgoing};

    #[test]
    fn protected_ephemeral_posts_never_become_plain_alerts() {
        let mut v = json!({"id":"p","channel_id":"c","message":"text","restricted":true});
        assert!(Ephemeral::parse(&v).is_none());
        v["restricted"] = json!(false);
        v["type"] = json!("burn_on_read");
        assert!(Ephemeral::parse(&v).is_none());
    }
    #[test]
    fn priority_metadata_is_canonical() {
        assert_eq!(Priority::default().json(), Value::Null);
        let invalid =
            json!({"priority":"invalid","requested_ack":true,"persistent_notifications":true});
        assert_eq!(Priority::parse(&invalid).json(), Value::Null);
        let important = Priority {
            level: Level::Important,
            ack: true,
            persistent: true,
        };
        assert_eq!(important.label(), "Important");
        assert_eq!(
            important.json(),
            json!({"priority":"important","requested_ack":true})
        );
        let urgent = Priority {
            level: Level::Urgent,
            ack: false,
            persistent: true,
        };
        assert_eq!(urgent.label(), "Urgent");
        assert_eq!(
            urgent.json(),
            json!({"priority":"urgent","requested_ack":false,"persistent_notifications":true})
        );
        assert_eq!(Priority::default().label(), "Standard");
        assert!(Priority::parse(&urgent.json()) == urgent);
    }
    #[test]
    fn validate_before_consuming_draft() {
        let limited = Capabilities::parse(&json!({"PostPriority":true}), "");
        let full = Capabilities::parse(
            &json!({"PostPriority":true,"PostAcknowledgements":true,"AllowPersistentNotifications":true,"PersistentNotificationMaxRecipients":"2"}),
            "",
        );
        let mut p = Priority {
            level: Level::Urgent,
            ack: true,
            persistent: true,
        };
        assert!(p.problem(&Capabilities::default(), "", "text").is_some());
        assert!(p.problem(&limited, "", "text").is_some());
        assert!(p.problem(&full, "thread", "@peer").is_some());
        p.ack = false;
        assert!(p.problem(&limited, "", "@peer").is_some());
        for text in [
            "mail@work.test",
            "@",
            "@all",
            "@here.",
            "@channel!",
            "@one @two @three",
        ] {
            assert!(p.problem(&full, "", text).is_some());
        }
        assert!(p.problem(&full, "", "@One, @one @two").is_none());
    }
    #[test]
    fn reject_skipped_or_repeated_clock_times() -> Result<()> {
        let now = "2026-03-07T08:30:00-05:00[America/New_York]"
            .parse::<Zoned>()
            .map_err(|_| "fixture")?;
        assert_eq!(
            When::Minutes(30).resolve(&now)?.as_second(),
            now.timestamp().as_second() + 1800
        );
        assert!(When::Minutes(-1).resolve(&now).is_err());
        assert_eq!(
            When::Tomorrow.resolve(&now)?,
            When::Custom("2026-03-08 09:00").resolve(&now)?
        );
        assert_eq!(
            When::Monday.resolve(&now)?,
            When::Custom("2026-03-09 09:00").resolve(&now)?
        );
        for t in [
            "2026-03-08 02:15",
            "2026-11-01 01:15",
            "2026-03-07 08:29",
            "none",
        ] {
            assert!(When::Custom(t).resolve(&now).is_err());
        }
        Ok(())
    }
    #[test]
    fn acknowledgement_updates_scope_and_replay() -> Result<()> {
        let row = json!({"post_id":"abc","user_id":"peer","acknowledged_at":123});
        let mut p = Post::parse(
            &json!({"id":"abc","metadata":{"acknowledgements":[row,{"post_id":"other","user_id":"another","acknowledged_at":14}]}}),
        );
        let add = Receipt::parse(&row, true).ok_or("miss")?;
        p.receipt(&add);
        assert_eq!(p.acknowledgements.len(), 1);
        assert_eq!(p.acknowledgements["peer"], 123);
        p.receipt(&Receipt::parse(&row, false).ok_or("miss")?);
        assert!(p.acknowledgements.is_empty());
        assert!(Receipt::parse(&json!({}), true).is_none());
        Ok(())
    }
    #[test]
    fn licensed_requests_and_rejected_undo() -> crate::fixture::Test {
        use crate::fixture::Exchange;
        let config = json!({"PostPriority":"true","PostAcknowledgements":"true","AllowPersistentNotifications":"true","ScheduledPosts":"true"});
        let ack = "users/reader/posts/post/ack";
        let client = "config/client?format=old";
        let license = "license/client?format=old";
        let now = Timestamp::now().as_second() + 600;
        let changes = vec![
            Exchange::new("GET", client, config.clone()),
            Exchange::new("GET", license, json!({"IsLicensed":"false"})),
            Exchange::new("GET", client, config),
            Exchange::new("GET", license, json!({"IsLicensed":true})),
            Exchange::new(
                "POST",
                ack,
                json!({"post_id":"post","user_id":"reader","acknowledged_at":1_797_512_404_507_i64}),
            ),
            Exchange::new("DELETE", ack, json!({"status":"OK"})),
            Exchange::new("DELETE", ack, json!({})).status(403),
            Exchange::new(
                "POST",
                "users/reader/posts/post/reminder",
                json!({"status":"OK"}),
            )
            .expect(json!({"target_time":now})),
        ];
        crate::fixture::run(changes, |s| {
            s.config = s.configure();
            for key in [
                Feature::Scheduled,
                Feature::Bookmarks,
                Feature::Acknowledgements,
                Feature::Persistent,
            ] {
                assert!(!s.config.enabled(key));
            }
            s.config = s.configure();
            for key in [
                Feature::Scheduled,
                Feature::Bookmarks,
                Feature::Acknowledgements,
                Feature::Persistent,
            ] {
                assert!(s.config.enabled(key));
            }
            let job = |flag| s.execute(Command::Acknowledge("post".into(), flag));
            assert!(
                matches!(job(true)?, Event::Acknowledged(row) if row.time==Some(1_797_512_404_507_i64))
            );
            assert!(matches!(job(false)?, Event::Acknowledged(row) if row.time.is_none()));
            assert!(job(false).is_err());
            let p = Priority {
                ack: true,
                ..Priority::default()
            };
            assert_eq!(p.json(), json!({"priority":"","requested_ack":true}));
            s.remind("post", now)?;
            Ok(())
        })
    }
    pub fn exercise(s: &Session, p: &Post) -> Result<()> {
        let mut state = Workspace::default();
        for level in [Level::Important, Level::Urgent] {
            let priority = Priority {
                level,
                ..Priority::default()
            };
            state.priorities.insert(p.channel.clone(), priority);
            state.quotes.insert(
                p.channel.clone(),
                Box::new(crate::Quote::from_post(p, "Alice").ok_or("no quote")?),
            );
            let mut send = outgoing(
                p.channel.clone(),
                s.me.clone(),
                "Priority message".into(),
                String::new(),
            );
            state.submit(&mut send);
            assert!(
                state
                    .pending(&p.channel)
                    .any(|msg| msg.priority == priority && msg.quote.is_some())
            );
            s.send(&mut send)?;
            assert!(state.reconcile(&send));
            assert!(send.priority == priority);
            assert_eq!(send.quote.as_ref().ok_or("missing quote")?.id, p.id);
            assert!(state.priorities.is_empty());
        }
        assert!(matches!(
            s.execute(Command::Remind(1, p.id.clone(), 0))?,
            Event::Reminded(1, Err(_))
        ));
        let t = When::Minutes(60).resolve(&Zoned::now())?.as_second();
        assert!(matches!(
            s.execute(Command::Remind(2, p.id.clone(), t))?,
            Event::Reminded(2, Ok(()))
        ));
        assert!(s.execute(Command::Acknowledge("..".into(), false)).is_err());
        Ok(())
    }
}
