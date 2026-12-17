//! Decide what may reach the desktop from verified, account-local events.
//! Keep raw payloads and navigation identifiers out of notification text.
mod incoming;
mod keywords;
pub use keywords::Keywords;
mod preferences;
pub mod sounds;
pub use preferences::{Comments, Edit, Mail, MentionRules, Preferences, PushWhen, Room, Save};
#[cfg(test)]
mod tests;

use crate::{Membership, Profile};
pub use incoming::Incoming;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub enum Level {
    #[default]
    Inherit,
    All,
    Mentions,
    None,
}
impl Level {
    fn parse(value: &Value) -> Self {
        match value.as_str() {
            Some("all") => Self::All,
            Some("mention") => Self::Mentions,
            Some("none") => Self::None,
            _ => Self::Inherit,
        }
    }
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mentions => "mention",
            Self::None => "none",
            Self::Inherit => "default",
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Override {
    pub desktop: Level,
    pub threads: Level,
    pub push: Level,
    pub push_threads: Level,
    pub follow: bool,
    pub sound: Option<bool>,
    pub ignore_channel: Option<bool>,
}
fn switch(v: &Value) -> Option<bool> {
    v.as_bool().or_else(|| match v.as_str() {
        Some("true" | "on") => Some(true),
        Some("false" | "off") => Some(false),
        _ => None,
    })
}
impl Override {
    pub(super) fn parse(props: &Value) -> Self {
        Self {
            desktop: Level::parse(&props["desktop"]),
            threads: Level::parse(&props["desktop_threads"]),
            push: Level::parse(&props["push"]),
            push_threads: Level::parse(&props["push_threads"]),
            follow: switch(&props["channel_auto_follow_threads"]).unwrap_or(false),
            sound: switch(&props["desktop_sound"]),
            ignore_channel: switch(&props["ignore_channel_mentions"]),
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preview {
    #[default]
    Full,
    Sender,
    Private,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Channels {
    pub mentions: bool,
    pub favorites: bool,
    pub all: bool,
}
impl Default for Channels {
    fn default() -> Self {
        Self {
            mentions: true,
            favorites: true,
            all: false,
        }
    }
}
impl Channels {
    #[must_use]
    pub const fn legacy(mode: i32) -> Self {
        Self {
            mentions: true,
            favorites: mode != 0,
            all: mode == 2,
        }
    }
    const fn includes(self, mentioned: bool, favorite: bool) -> bool {
        (self.mentions && mentioned) || (self.favorites && favorite) || self.all
    }
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub sounds: bool,
    pub followed: bool,
    pub channels: Channels,
    pub preview: Preview,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            sounds: true,
            followed: true,
            channels: Channels::default(),
            preview: Preview::Full,
        }
    }
}

pub struct Context<'a> {
    pub local: Settings,
    pub profile: &'a Profile,
    pub room: &'a Membership,
    pub followed: Option<&'a Membership>,
    pub visible: bool,
    pub collapsed: bool,
    pub now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Sound {
    Sent,
    Personal,
    Mention,
    Favorite,
    Message,
}

#[derive(Clone)]
pub struct Banner {
    pub title: String,
    pub body: String,
    pub sound: Option<Sound>,
}

impl Context<'_> {
    fn allows(&self, post: &Incoming, mentioned: bool) -> bool {
        let user = &self.profile.alerts;
        let channel = self.room.alerts.desktop;
        let level = if channel == Level::Inherit {
            user.desktop
        } else {
            channel
        };
        if level == Level::None {
            return false;
        }
        if !post.root.is_empty() {
            let subscribed = post.followed || self.followed.is_some();
            let threads = match self.room.alerts.threads {
                Level::Inherit => user.threads,
                value => value,
            };
            return threads != Level::None
                && (mentioned
                    || (self.local.followed && subscribed && threads != Level::Mentions));
        }
        match self.room.kind.as_str() {
            "D" => true,
            "G" => channel != Level::Mentions || post.explicit_group_mention(self),
            _ => match channel {
                Level::All => true,
                Level::Mentions => mentioned,
                _ => {
                    level == Level::All
                        || self.local.channels.includes(mentioned, self.room.favorite)
                }
            },
        }
    }
    fn unread(&self, post: &Incoming) -> bool {
        let thread = !post.root.is_empty();
        if thread && self.followed.is_some_and(|t| t.last_viewed >= post.time) {
            return false;
        }
        (thread && self.collapsed) || self.room.last_viewed < post.time
    }
    #[must_use]
    pub fn decide(&self, post: &Incoming) -> Option<Banner> {
        if !self.local.enabled
            || self.visible
            || self.room.muted
            || matches!(
                self.profile.presence.as_str(),
                "dnd" | "ooo" | "out_of_office"
            )
            || post.silent
            || !post.fresh(self.now)
            || !self.unread(post)
        {
            return None;
        }
        let mentioned = post.mentioned;
        if !self.allows(post, mentioned) {
            return None;
        }
        let play = self.local.sounds && self.room.alerts.sound.unwrap_or(self.profile.alerts.sound);
        let event = if mentioned && post.personal(self.profile) {
            Sound::Personal
        } else if mentioned {
            Sound::Mention
        } else if self.room.favorite {
            Sound::Favorite
        } else {
            Sound::Message
        };
        let (title, body) = post.text(self.local.preview, &self.room.kind);
        Some(Banner {
            title,
            body,
            sound: play.then_some(event),
        })
    }
}

/// Membership for a channel outside the open team. An event does not grant
/// permission to display a notification by itself.
pub struct Resolved {
    pub post: Box<Incoming>,
    pub room: Membership,
}

impl crate::Session {
    pub(super) fn alert_context(&self, post: Box<Incoming>) -> crate::Result<Resolved> {
        if !post.fresh(jiff::Timestamp::now().as_millisecond()) || post.silent {
            return Err("Stale notification");
        }
        let row = crate::response(self.get(&format!("channels/{}/members/me", post.channel)))?;
        if row["user_id"] != self.me || row["channel_id"] != post.channel {
            return Err("Membership changed");
        }
        let props = &row["notify_props"];
        let mut room = Membership {
            kind: post.kind.clone(),
            last_viewed: row["last_viewed_at"].as_i64().unwrap_or_default(),
            muted: props["mark_unread"] == "mention",
            alerts: Override::parse(props),
            ..Membership::default()
        };
        if !room.muted
            && !room.direct()
            && !post.team.is_empty()
            && post.root.is_empty()
            && !post.mentioned
        {
            room.favorite = self
                .categories(&post.team)
                .unwrap_or_default()
                .iter()
                .any(|c| c.kind == "favorites" && c.channels.contains(&post.channel));
        }
        Ok(Resolved { post, room })
    }
}
