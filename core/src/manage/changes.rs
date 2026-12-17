//! Treat a directed removal separately from a channel-wide roster update.
//! Details from the wire only invalidate a view. REST owns the new snapshot.
use super::Scope;
use crate::{field, quote::safe_id};
use serde_json::Value;

#[derive(PartialEq, Eq)]
pub enum Change {
    Removed(Scope),
    Members(Scope),
    Teams,
    Channels(String),
}
fn id(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().filter(|s| safe_id(s)).map(str::to_owned)
}

impl Change {
    pub(crate) fn parse(v: &Value, me: &str) -> Option<Self> {
        let data = &v["data"];
        let dest = &v["broadcast"];
        let channel = || {
            id(data, "channel_id")
                .or_else(|| id(dest, "channel_id"))
                .map(Scope::Channel)
        };
        let team = || {
            id(data, "team_id")
                .or_else(|| id(dest, "team_id"))
                .map(Scope::Team)
        };
        let channels = || {
            Self::Channels(
                id(data, "team_id")
                    .or_else(|| id(dest, "team_id"))
                    .unwrap_or_default(),
            )
        };
        let own = dest["user_id"] == me || data["user_id"] == me;
        Some(match v["event"].as_str()? {
            "leave_team" if own => Self::Removed(team()?),
            "leave_team" | "memberrole_updated" => Self::Members(team()?),
            "delete_team" => {
                let t = serde_json::from_str::<Value>(&field(data, "team")).ok();
                team()
                    .or_else(|| id(t.as_ref()?, "id").map(Scope::Team))
                    .map_or(Self::Teams, Self::Removed)
            }
            "added_to_team" | "update_team" | "restore_team" => Self::Teams,
            "user_removed" if own => Self::Removed(channel()?),
            "channel_deleted" => Self::Removed(channel()?),
            "user_added" if own => channels(),
            "user_added" | "user_removed" => Self::Members(channel()?),
            "channel_created" | "channel_restored" | "channel_updated" | "channel_converted"
            | "direct_added" | "group_added" => channels(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn distinguishes_directed_removals_from_peer_changes() {
        let parse = |event: &str, data: Value, dest: Value| {
            Change::parse(&json!({"event":event,"data":data,"broadcast":dest}), "me")
        };
        let channel = Scope::Channel("c".into());
        let team = Scope::Team("t".into());
        let dest = json!({"channel_id":"c","team_id":"t"});
        let me = json!({"user_id":"me"});
        for event in ["user_removed", "user_added"] {
            assert!(
                parse(event, json!({"user_id":"other"}), dest.clone())
                    == Some(Change::Members(channel.clone()))
            );
        }
        assert!(
            parse(
                "user_removed",
                json!({"channel_id":"c","remover_id":"other"}),
                me.clone()
            ) == Some(Change::Removed(channel.clone()))
        );
        assert!(parse("user_removed", json!({"channel_id":"../c"}), me.clone()).is_none());
        assert!(
            parse("leave_team", me.clone(), dest.clone()) == Some(Change::Removed(team.clone()))
        );
        assert!(
            parse("leave_team", json!({"user_id":"other"}), dest.clone())
                == Some(Change::Members(team.clone()))
        );
        assert!(
            parse("delete_team", json!({"team":"{\"id\":\"t\"}"}), Value::Null)
                == Some(Change::Removed(team))
        );
        assert!(parse("delete_team", Value::Null, Value::Null) == Some(Change::Teams));
        assert!(parse("added_to_team", me.clone(), dest.clone()) == Some(Change::Teams));
        assert!(
            parse("channel_deleted", Value::Null, dest.clone()) == Some(Change::Removed(channel))
        );
        assert!(parse("user_added", me, dest.clone()) == Some(Change::Channels("t".into())));
        assert!(parse("channel_restored", Value::Null, dest) == Some(Change::Channels("t".into())));
        assert!(
            parse("direct_added", Value::Null, Value::Null)
                == Some(Change::Channels(String::new()))
        );
    }
}
