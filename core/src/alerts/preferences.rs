//! Mattermost treats user notification properties as one preference map,
//! and accepts a partial update for a channel. Save only intentional edits.
use super::{Level, Override, switch};
use crate::{Membership, Result, Session, field, quote::safe_id, response};
use reqwest::Method;
use serde_json::{Value, json};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushWhen {
    Online,
    #[default]
    Away,
    Offline,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comments {
    #[default]
    Never,
    Own,
    Any,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mail {
    pub enabled: bool,
    pub threads: Level,
}
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct MentionRules {
    pub channel: bool,
    pub auto_follow: bool,
    pub mention_first: bool,
    pub mention_keys: String,
    pub highlights: String,
}
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    pub desktop: Level,
    pub threads: Level,
    pub sound: bool,
    pub mentions: MentionRules,
    pub comments: Comments,
    pub push: Level,
    pub push_threads: Level,
    pub when: PushWhen,
    pub email: Mail,
}

impl Preferences {
    pub(crate) fn parse(props: &Value) -> Self {
        Self {
            desktop: Level::parse(&props["desktop"]),
            threads: Level::parse(&props["desktop_threads"]),
            sound: switch(&props["desktop_sound"]).unwrap_or(true),
            mentions: MentionRules {
                channel: switch(&props["channel"]).unwrap_or(true),
                mention_first: switch(&props["first_name"]).unwrap_or(false),
                mention_keys: field(props, "mention_keys"),
                highlights: field(props, "highlight_keys"),
                auto_follow: switch(&props["channel_mention_auto_follow_threads"]).unwrap_or(true),
            },
            comments: match props["comments"].as_str() {
                Some("any") => Comments::Any,
                Some("root") => Comments::Own,
                _ => Comments::Never,
            },
            push: Level::parse(&props["push"]),
            push_threads: Level::parse(&props["push_threads"]),
            when: match props["push_status"].as_str() {
                Some("online") => PushWhen::Online,
                Some("offline") => PushWhen::Offline,
                _ => PushWhen::Away,
            },
            email: Mail {
                enabled: switch(&props["email"]).unwrap_or(true),
                threads: Level::parse(&props["email_threads"]),
            },
        }
    }
    fn fields(&self) -> Value {
        json!({
            "desktop":self.desktop.value(),
            "desktop_threads":self.threads.value(),
            "desktop_sound":self.sound.to_string(),
            "channel":self.mentions.channel.to_string(),
            "first_name":self.mentions.mention_first.to_string(),
            "mention_keys":self.mentions.mention_keys,
            "highlight_keys":self.mentions.highlights,
            "channel_mention_auto_follow_threads":self.mentions.auto_follow.to_string(),
            "comments":match self.comments {Comments::Any=>"any",Comments::Own=>"root",Comments::Never=>"never"},
            "push":self.push.value(),
            "push_threads":self.push_threads.value(),
            "push_status":match self.when {PushWhen::Online=>"online",PushWhen::Away=>"away",PushWhen::Offline=>"offline"},
            "email":self.email.enabled.to_string(),
            "email_threads":self.email.threads.value(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub muted: bool,
    pub alerts: Override,
}
impl From<&Membership> for Room {
    fn from(m: &Membership) -> Self {
        Self {
            muted: m.muted,
            alerts: m.alerts,
        }
    }
}
const fn flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "on",
        Some(false) => "off",
        None => "default",
    }
}
impl Room {
    fn fields(self) -> Value {
        json!({
            "mark_unread":if self.muted {"mention"}else{"all"},
            "desktop":self.alerts.desktop.value(),
            "desktop_threads":self.alerts.threads.value(),
            "desktop_sound":flag(self.alerts.sound),
            "ignore_channel_mentions":flag(self.alerts.ignore_channel),
            "channel_auto_follow_threads":flag(Some(self.alerts.follow)),
            "push":self.alerts.push.value(),
            "push_threads":self.alerts.push_threads.value()
        })
    }
}
#[derive(Clone)]
pub struct Save {
    pub original: Preferences,
    pub account: Preferences,
    pub room: Option<(String, Room, Room)>,
}
pub enum Edit {
    Save(Save),
    Test,
}
fn diff(old: &Value, mut updated: Value) -> Value {
    if let Some(fields) = updated.as_object_mut() {
        fields.retain(|name, value| old[name] != *value);
    }
    updated
}

impl Session {
    fn update_alerts(&self, edit: &Save) -> Result<()> {
        if let Some((id, _, _)) = &edit.room
            && !safe_id(id)
        {
            return Err("Invalid channel");
        }
        if edit.account != edit.original {
            let changes = diff(&edit.original.fields(), edit.account.fields());
            let mut row = response(self.get("users/me"))?;
            if row["id"] != self.me {
                return Err("Account changed");
            }
            let props = row["notify_props"]
                .as_object_mut()
                .ok_or("Cannot load notification preferences")?;
            if let Value::Object(map) = changes {
                props.extend(map);
            }
            response(
                self.request(Method::PUT, "users/me/patch")
                    .json(&json!({"notify_props":props})),
            )?;
        }
        if let Some((id, original, current)) = &edit.room
            && original != current
        {
            let path = format!("channels/{id}/members/{}/notify_props", self.me);
            response(
                self.request(Method::PUT, &path)
                    .json(&diff(&original.fields(), current.fields())),
            )?;
        }
        Ok(())
    }
    pub(crate) fn edit_alerts(&self, edit: &Edit) -> Result<()> {
        match edit {
            Edit::Test => {
                let reply = response(self.request(Method::POST, "notifications/test"))?;
                if reply["status"] != "OK" {
                    return Err("The server could not send a test notification");
                }
                Ok(())
            }
            Edit::Save(changes) => self.update_alerts(changes),
        }
    }
}
