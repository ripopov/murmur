//! Server acceptance is independent of reactions, acknowledgements and read state.
use crate::Post;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delivery {
    Sending,
    Unconfirmed,
    Accepted,
}

// Preserve authorship across encrypted restarts without serializing webhook
// credentials or action cookies. Older cache entries have no such evidence.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Unknown,
    User,
    Webhook,
    Deleted,
}

impl Source {
    pub fn parse(raw: &Value) -> Self {
        if raw["delete_at"].as_i64().is_some_and(|ts| ts > 0) {
            Self::Deleted
        } else if crate::integration::webhook(raw) {
            Self::Webhook
        } else {
            Self::User
        }
    }
}

impl Post {
    #[must_use]
    pub fn authored_by(&self, user: &str) -> bool {
        !user.is_empty()
            && self.author == user
            && !matches!(self.source, Source::Webhook | Source::Deleted)
    }

    #[must_use]
    pub fn delivery(&self, user: &str) -> Option<Delivery> {
        if !self.authored_by(user) || !self.kind.is_empty() || self.channel.is_empty() {
            return None;
        }
        if self.id.is_empty() {
            return (!self.pending.is_empty()).then_some(if self.failed {
                Delivery::Unconfirmed
            } else {
                Delivery::Sending
            });
        }
        (self.source == Source::User
            && self.time > 0
            && !self.failed
            && crate::quote::safe_id(&self.id))
        .then_some(Delivery::Accepted)
    }

    /// The client-generated key alone cannot identify an outgoing message.
    /// The same rule is used for both the durable outbox and the live timeline.
    pub(super) fn same_send(&self, other: &Self) -> bool {
        !self.pending.is_empty()
            && self.pending == other.pending
            && self.author == other.author
            && self.channel == other.channel
            && self.root == other.root
            && self.kind.is_empty()
            && other.kind.is_empty()
            && !matches!(self.source, Source::Webhook | Source::Deleted)
            && !matches!(other.source, Source::Webhook | Source::Deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Timeline, Workspace, outgoing};
    use serde_json::json;

    fn sent(key: &str) -> Value {
        json!({"channel_id":"room","user_id":"me","message":"hi","id":"confirmed",
            "create_at":42,"pending_post_id":key})
    }

    #[test]
    fn only_a_server_post_by_the_author_can_show_acceptance() -> crate::fixture::Test {
        let local = outgoing("room".into(), "me".into(), "hi".into(), String::new());
        assert_eq!(local.delivery("me"), Some(Delivery::Sending));
        assert_eq!(local.delivery("stranger"), None);
        let wire = sent(local.key());
        let row = Post::parse(&wire);
        assert_eq!(row.delivery("me"), Some(Delivery::Accepted));
        assert_eq!(row.delivery(""), None);
        let mut saved = serde_json::to_value(row)?;
        assert_eq!(
            serde_json::from_value::<Post>(saved.clone())?.delivery("me"),
            Some(Delivery::Accepted)
        );
        saved
            .as_object_mut()
            .ok_or("invalid post")?
            .remove("source");
        assert_eq!(serde_json::from_value::<Post>(saved)?.delivery("me"), None);
        for (field, value) in [
            ("delete_at", json!(43)),
            ("create_at", json!(0)),
            ("user_id", json!("somebody")),
            ("id", json!("not/an/id")),
            ("type", json!("system_join_channel")),
            ("channel_id", json!("")),
            ("type", json!("burn_on_read")),
            ("props", json!({"from_webhook":true})),
            ("props", json!({"from_webhook":"true"})),
        ] {
            let mut raw = wire.clone();
            raw[field] = value;
            let parsed = Post::parse(&raw);
            assert_eq!(parsed.delivery("me"), None, "{field}");
            let cached: Post = serde_json::from_slice(&serde_json::to_vec(&parsed)?)?;
            assert_eq!(cached.delivery("me"), None, "cached {field}");
        }
        Ok(())
    }

    #[test]
    fn outbox_and_timeline_agree_on_scope_retry_and_late_errors() {
        let mut local = outgoing("room".into(), "me".into(), "hi".into(), String::new());
        let wire = sent(local.key());
        for (field, value) in [
            ("user_id", json!("other")),
            ("channel_id", json!("other")),
            ("root_id", json!("different")),
            ("props", json!({"from_webhook":"true"})),
            ("type", json!("system_header_change")),
            ("delete_at", json!(42)),
        ] {
            let mut raw = wire.clone();
            raw[field] = value;
            raw["id"] = json!("unrelated");
            let unrelated = Post::parse(&raw);
            let mut state = Workspace::default();
            let mut timeline = Timeline::default();
            state.enqueue(&local);
            timeline.merge(local.clone());
            assert!(!state.reconcile(&unrelated));
            timeline.merge(unrelated);
            assert_eq!(timeline.rows.len(), 2, "{field}");
            local.failed = true;
            assert!(state.reconcile(&local));
            timeline.merge(local.clone());
            assert_eq!(local.delivery("me"), Some(Delivery::Unconfirmed));
            assert_eq!(timeline.rows.len(), 2);
            let retry = state.retry_pending(local.key());
            assert_eq!(
                retry.as_ref().and_then(|p| p.delivery("me")),
                Some(Delivery::Sending)
            );
            let ack = Post::parse(&wire);
            assert!(state.reconcile(&ack));
            timeline.merge(ack.clone());
            timeline.merge(ack);
            assert!(!state.reconcile(&local));
            timeline.merge(local.clone());
            assert_eq!(timeline.rows.len(), 2);
            assert_eq!(
                timeline
                    .rows
                    .iter()
                    .filter(|r| r.delivery("me") == Some(Delivery::Accepted))
                    .count(),
                usize::from(matches!(field, "channel_id" | "root_id")) + 1
            );
            assert!(timeline.rows.iter().all(|p| !p.id.is_empty()));
            local.failed = false;
        }
    }
}
