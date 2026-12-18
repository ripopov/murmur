//! Group DMs have at most eight participants. Resolve by ID, never by
//! splitting display names, which can contain commas or coincide.
use super::{People, Role};
use crate::{Event, Result, Session, field, quote::safe_id, response};
use serde_json::Value;
use std::collections::BTreeSet;

const INVALID: &str = "Could not verify the group conversation roster";

impl Role {
    pub(crate) fn parse(row: &Value) -> Self {
        if row["is_bot"] == true {
            Self::Bot
        } else if row["scheme_guest"] == true
            || field(row, "roles")
                .split_ascii_whitespace()
                .any(|r| matches!(r, "system_guest" | "team_guest" | "channel_guest"))
        {
            Self::Guest
        } else {
            Self::Member
        }
    }
    #[must_use]
    pub const fn label(self) -> Option<&'static str> {
        match self {
            Self::Guest => Some("Guest"),
            Self::Bot => Some("Bot"),
            Self::Member => None,
        }
    }
}

pub struct Participants {
    members: Vec<(String, Role)>,
}
impl Participants {
    fn parse(data: &Value, room: &str, me: &str) -> Result<Self> {
        let rows = data.as_array().filter(|v| v.len() <= 8).ok_or(INVALID)?;
        let mut unique = BTreeSet::new();
        let mut members = vec![];
        for row in rows {
            let id = row["user_id"]
                .as_str()
                .filter(|id| safe_id(id))
                .ok_or(INVALID)?;
            if row["channel_id"] != room
                || !unique.insert(id)
                || row["delete_at"].as_i64().unwrap_or_default() != 0
            {
                return Err(INVALID);
            }
            members.push((id.to_owned(), Role::parse(row)));
        }
        if !unique.contains(me) {
            return Err(INVALID);
        }
        Ok(Self { members })
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.members.iter().map(|(id, _)| id.as_str())
    }

    /// Keep a role beside its own name, even when two people share a nickname.
    #[must_use]
    pub fn title(&self, people: &People, me: &str) -> Option<String> {
        let mut entries = Vec::new();
        for (id, role) in &self.members {
            if id == me {
                continue;
            }
            let p = people.get(id)?;
            let role = if *role == Role::Guest { *role } else { p.role };
            entries.push((p.display(), &p.username, role.label()));
        }
        entries.sort_by_cached_key(|(name, username, _)| {
            (name.to_lowercase(), username.to_lowercase())
        });
        let mut names = vec![];
        for (name, user, label) in &entries {
            let mut display = name.clone();
            if entries.iter().filter(|(other, ..)| other == name).count() > 1 {
                display.push_str(" @");
                display.push_str(user);
            }
            if let Some(label) = label {
                display.push_str(" (");
                display.push_str(label);
                display.push(')');
            }
            names.push(display);
        }
        (!names.is_empty()).then(|| names.join(", "))
    }
}

impl Session {
    pub(crate) fn roster(&self, room: &str) -> Result<Participants> {
        if !safe_id(room) {
            return Err(INVALID);
        }
        let data = response(self.get(&format!("channels/{room}/members?page=0&per_page=9")))?;
        Participants::parse(&data, room, &self.me)
    }
    pub(crate) fn roster_event(&self, revision: u64, room: String) -> Event {
        let result = self.roster(&room);
        Event::Participants(revision, room, result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Command, Profile,
        fixture::{self, Exchange, Test},
    };
    use serde_json::json;

    #[test]
    fn guest_and_bot_labels_come_from_discrete_roles() {
        assert_eq!(
            Role::parse(&json!({"roles":"system_guest_extra"})).label(),
            None
        );
        for roles in ["team_guest", "system_user system_guest", "channel_guest"] {
            assert_eq!(Role::parse(&json!({"roles":roles})).label(), Some("Guest"));
        }
        assert_eq!(
            Role::parse(&json!({"is_bot":true,"roles":"system_guest"})).label(),
            Some("Bot")
        );
    }

    #[test]
    fn missing_self_wrong_room_deleted_and_duplicate_members_fail_closed() {
        let own = json!({"user_id":"me","channel_id":"g"});
        for bad in [
            json!({}),
            json!([]),
            json!([own, own]),
            json!([own,{"user_id":"peer","channel_id":"x"}]),
            json!([own,{"channel_id":"g","user_id":"../bad"}]),
            json!([own,{"channel_id":"g","user_id":"u","delete_at":2}]),
            json!(vec![&own; 9]),
        ] {
            assert!(Participants::parse(&bad, "g", "me").is_err());
        }
    }

    #[test]
    fn group_roles_follow_identities_across_duplicate_names() -> Test {
        let data = json!([{"channel_id":"g","user_id":"b","scheme_guest":true},
            {"channel_id":"g","user_id":"reader"},{"channel_id":"g","user_id":"a"},
            {"channel_id":"g","user_id":"bot"}]);
        fixture::run(
            vec![Exchange::new(
                "GET",
                "channels/g/members?page=0&per_page=9",
                data,
            )],
            |s| {
                assert!(matches!(
                    s.roster_event(1, "bad/room".into()),
                    Event::Participants(1, _, Err(_))
                ));
                let Event::Participants(42, room, Ok(group)) =
                    s.execute(Command::Participants(42, "g".into()))?
                else {
                    return Err(INVALID.into());
                };
                assert_eq!(room, "g");
                assert_eq!(group.ids().count(), 4);
                let mut people = People::default();
                assert!(group.title(&people, "reader").is_none());
                for id in ["a", "b", "bot"] {
                    let p = Profile::parse(&json!({"id":id,"username":id,"is_bot":id=="bot",
                    "nickname":if id=="bot"{"Build"}else{"Alex"}}));
                    people.rows.insert(id.into(), p);
                }
                assert_eq!(
                    group.title(&people, "reader").as_deref(),
                    Some("Alex @a, Alex @b (Guest), Build (Bot)")
                );
                Ok(())
            },
        )
    }
}
