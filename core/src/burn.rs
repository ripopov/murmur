//! Never put disappearing content into a regular Post. Posts travel through
//! history, search, desktop notifications, quoted replies and the disk cache.
mod requests;
use crate::{Post, field, quote::safe_id};
pub use requests::{AttachmentRead, Letter, Opened, Reply, Request, View};
use serde_json::{Value, json};

const DISAPPEARING: &str = "burn_on_read";
const WITHHELD: &str = "murmur_restricted";

#[derive(Clone)]
pub struct Stamp {
    pub expires: Option<i64>,
    pub opened_until: Option<i64>,
    pub duration_ms: Option<i64>,
    pub readers: usize,
}

pub(super) fn positive(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| *n > 0)
}
fn flagged(raw: &Value) -> bool {
    ["restricted", "redacted"]
        .iter()
        .any(|&key| raw[key] == true || raw[key] == "true")
}
fn withheld(raw: &Value) -> bool {
    flagged(raw) || flagged(&raw["metadata"]) || raw["type"] == WITHHELD
}
pub(super) fn protected(raw: &Value) -> bool {
    withheld(raw) || raw["type"] == DISAPPEARING || raw["metadata"]["burn_on_read"].is_object()
}
impl Post {
    #[must_use]
    pub fn protected(&self) -> bool {
        matches!(self.kind.as_str(), DISAPPEARING | WITHHELD)
    }
    pub(super) fn placeholder(raw: &Value) -> Self {
        let denied = withheld(raw);
        let mut post = Self::plain(&json!({
            "id":field(raw,"id"), "channel_id":field(raw,"channel_id"),
            "user_id":field(raw,"user_id"), "root_id":field(raw,"root_id"),
            "create_at":raw["create_at"], "update_at":raw["update_at"],
            "type":if denied {WITHHELD} else {DISAPPEARING},
            "message":if denied {"Message restricted"} else {"Disappearing message"}
        }));
        if !denied {
            post.burn = Some(Box::new(Stamp {
                expires: positive(&raw["props"]["expire_at"]),
                opened_until: positive(&raw["metadata"]["expire_at"]),
                duration_ms: positive(&raw["props"]["read_duration"]),
                readers: raw["metadata"]["recipients"].as_array().map_or(0, Vec::len),
            }));
        }
        post
    }
}

impl Stamp {
    #[must_use]
    pub fn deadline(&self) -> Option<i64> {
        self.opened_until.or(self.expires)
    }
    #[must_use]
    pub fn expired(&self, now: i64) -> bool {
        self.deadline().is_some_and(|at| at <= now)
    }
    // A replayed reveal, or a stale history response racing it, must never
    // restart the timer or reduce the sender's count of recipients.
    pub(crate) fn merge(&mut self, other: &Self) {
        self.expires = self.expires.or(other.expires);
        self.duration_ms = self.duration_ms.or(other.duration_ms);
        self.readers = self.readers.max(other.readers);
        self.opened_until = self
            .opened_until
            .into_iter()
            .chain(other.opened_until)
            .min();
    }
}

pub enum Change {
    Removed(String),
    Countdown {
        id: String,
        until: i64,
        sender: bool,
    },
    Readers {
        id: String,
        count: usize,
    },
}

impl Change {
    pub(super) fn parse(event: &str, data: &Value, me: &str) -> Option<Self> {
        let id = field(data, "post_id");
        match event {
            "post_burned" if safe_id(&id) => Some(Self::Removed(id)),
            "burn_on_read_all_revealed" if safe_id(&id) => Some(Self::Countdown {
                id,
                until: positive(&data["sender_expire_at"])?,
                sender: true,
            }),
            "post_revealed" => {
                let serialized;
                let post = if let Some(text) = data["post"].as_str() {
                    serialized = serde_json::from_str::<Value>(text).ok()?;
                    &serialized
                } else {
                    &data["post"]
                };
                let id = field(post, "id");
                if !safe_id(&id) {
                    return None;
                }
                if post["user_id"] == me || data["recipients"].is_array() {
                    Some(Self::Readers {
                        id,
                        count: data["recipients"].as_array()?.len(),
                    })
                } else {
                    Some(Self::Countdown {
                        id,
                        until: positive(&post["metadata"]["expire_at"])?,
                        sender: false,
                    })
                }
            }
            _ => None,
        }
    }
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Removed(id) | Self::Countdown { id, .. } | Self::Readers { id, .. } => id,
        }
    }
    pub fn apply(&self, post: &mut Post, me: &str) {
        if post.id != self.id() {
            return;
        }
        let Some(stamp) = post.burn.as_mut() else {
            return;
        };
        let mine = post.author == me;
        match self {
            Self::Readers { count, .. } if mine => stamp.readers = stamp.readers.max(*count),
            Self::Countdown { until, sender, .. } if mine == *sender => {
                stamp.opened_until = Some(stamp.opened_until.map_or(*until, |old| old.min(*until)));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Action, Quote, Revision, RevisionResult, Timeline, Workspace,
        fixture::{self, Exchange},
    };

    fn sample() -> Value {
        json!({"channel_id":"c","id":"p","user_id":"u","type":"burn_on_read",
            "message":"HIDDEN body","pending_post_id":"HIDDEN token","file_ids":["file"],
            "props":{"isForwarded":true, "originalPostId":"HIDDEN source","read_duration":30000,"expire_at":"7567"},
            "metadata":{"files":[{"id":"file","name":"HIDDEN.png"}], "expire_at":6555,
            "recipients":["HIDDEN reader"],"reactions":[{"emoji_name":"HIDDEN emoji","user_id":"u"}]}})
    }
    #[test]
    fn protected_bodies_do_not_escape_to_regular_messages_embeds_or_storage() -> fixture::Test {
        let mut v = sample();
        let p = Post::parse(&v);
        let stamp = p.burn.as_ref().ok_or("missing expiry")?;
        assert_eq!(
            (
                stamp.expires,
                stamp.opened_until,
                stamp.duration_ms,
                stamp.readers
            ),
            (Some(7567), Some(6555), Some(30000), 1)
        );
        let mut w = Workspace::default();
        for marker in [
            json!({"type":"burn_on_read"}),
            json!({"restricted":"true"}),
            json!({"redacted":true}),
            json!({"metadata":{"restricted":true}}),
            json!({"metadata":{"burn_on_read":{}}}),
        ] {
            v["type"] = Value::Null;
            let mut raw = v.clone();
            raw.as_object_mut()
                .ok_or("object")?
                .extend(marker.as_object().ok_or("marker")?.clone());
            let p = Post::parse(&raw);
            assert!(p.protected() && !p.ordinary() && p.files.is_empty() && p.original.is_none());
            assert!(Quote::from_post(&p, "reader").is_none());
            assert!(!serde_json::to_string(&p)?.contains("HIDDEN"));
            let link = Post::parse(
                &json!({"message":"https://example.test/t/pl/p","metadata":{"embeds":[{"type":"permalink","data":{"post":raw}}]}}),
            );
            assert!(link.embeds.is_empty());
            w.cache("c", &[p]);
            assert!(w.cached("c").is_empty());
        }
        let visible = Post::parse(&v);
        w.cache("c", &[visible]);
        let old = serde_json::to_string(&w)?.replace("recent_v2", "recent");
        assert!(old.contains("HIDDEN"));
        assert!(
            serde_json::from_str::<Workspace>(&old)?
                .cached("c")
                .is_empty()
        );
        Ok(())
    }
    #[test]
    fn newly_restricted_content_overrides_an_in_flight_page_and_blocks_actions() -> fixture::Test {
        let mut v = sample();
        v["redacted"] = json!(true);
        let hidden = Post::parse(&v);
        assert!(hidden.burn.is_none());
        let ordinary = Post::parse(&json!({"id":"p","update_at":100,"message":"HIDDEN"}));
        let mut t = Timeline::default();
        for post in [&ordinary, &hidden, &ordinary, &Post::parse(&sample())] {
            t.merge(post.clone());
        }
        assert_eq!(t.rows[0].body, "Message restricted");
        fixture::run(vec![Exchange::new("GET", "posts/p", v)], |s| {
            assert!(s.action(hidden, Action::Save(true)).is_err());
            assert!(
                matches!(s.revise(&Revision::new(&ordinary,"Edited",&[]))?,RevisionResult::Conflict(p) if p.protected())
            );
            Ok(())
        })
    }
    #[test]
    fn unrelated_signals_do_not_change_a_visible_row() {
        let mut p = Post::parse(&sample());
        Change::Countdown {
            id: "other".into(),
            until: 1,
            sender: true,
        }
        .apply(&mut p, "u");
        assert!(p.burn.is_some_and(|s| s.opened_until == Some(6555)));
        let mut normal = Post::parse(&json!({"id":"p"}));
        Change::Readers {
            id: "p".into(),
            count: 2,
        }
        .apply(&mut normal, "me");
        assert!(normal.burn.is_none());
        assert!(Change::parse("post_revealed", &json!({"post":{"id":"../"}}), "me").is_none());
    }

    #[test]
    fn missing_metadata_cannot_bypass_file_redaction() {
        let p = Post::parse(
            &json!({"message":"visible","file_ids":["a","b"],"metadata":{
            "redacted_file_count":1,"files":[{"id":"a","name":"shown.txt"}]}}),
        );
        assert_eq!(p.body, "visible");
        assert_eq!(p.withheld_files, 1);
        assert_eq!(p.files.len(), 1);
        assert_eq!(p.files[0].id, "a");
    }
}
