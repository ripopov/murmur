//! Count conversations across memberships, independent of which sidebar or
//! page of Activity is visible. No avatar, profile or history loads.
use crate::{Result, Session};
use std::collections::{BTreeSet, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Badge {
    pub attention: u32,
    pub unread: bool,
}
impl Badge {
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        Self {
            attention: self.attention.saturating_add(other.attention),
            unread: self.unread || other.unread,
        }
    }
}

impl Session {
    pub(super) fn badge(&self, teams: &[String], manual: &BTreeSet<String>) -> Result<Badge> {
        let rooms = self.activity_rooms(false)?;
        let mut badge = Badge::default();
        for (id, room) in &rooms {
            let state = &room.state;
            if state.muted
                || !state.attention()
                || (!room.team.is_empty() && !teams.contains(&room.team))
            {
                continue;
            }
            if state.direct() || state.mentions != 0 || manual.contains(id) {
                badge.attention = badge.attention.saturating_add(1);
            } else if matches!(state.kind.as_str(), "O" | "P") {
                badge.unread = true;
            }
        }
        if self.config.collapsed {
            let mut seen = HashSet::new();
            for team in teams {
                // A followed thread in a muted room is still independent.
                // DM/GM threads can also be returned for several teams.
                self.activity_threads(team, usize::MAX, true, |thread| {
                    if thread.state.attention()
                        && rooms
                            .get(&thread.root.channel)
                            .is_some_and(|room| room.team.is_empty() || room.team == *team)
                        && seen.insert(thread.root.id.clone())
                    {
                        badge.attention = badge.attention.saturating_add(1);
                    }
                })?;
            }
        }
        Ok(badge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Capabilities,
        activity::{Request, Response},
        fixture::{self, Exchange, Test},
    };
    use serde_json::json;

    #[test]
    fn aggregate_is_independent_of_order_and_retains_background_attention() {
        let first = Badge {
            attention: 3,
            unread: false,
        };
        let second = Badge {
            attention: 4,
            unread: true,
        };
        assert_eq!(first.merge(second), second.merge(first));
        assert_eq!(
            first.merge(second),
            Badge {
                attention: 7,
                unread: true
            }
        );
        assert_eq!(first.merge(Badge::default()), first);
        assert_eq!(
            Badge {
                attention: u32::MAX,
                unread: false
            }
            .merge(second),
            Badge {
                attention: u32::MAX,
                unread: true
            }
        );
    }

    #[test]
    fn count_memberships_once_and_preserve_unread_thread_mute_exception() -> Test {
        let rooms = [
            ("dm", "D", "", 0, false),
            ("group", "G", "", 0, false),
            ("design", "O", "one", 0, false),
            ("silent", "P", "one", 3, true),
            ("private", "P", "two", 3, false),
            ("manual", "O", "two", 0, false),
            ("gone", "O", "two", 10, false),
            ("notjoined", "P", "one", 20, false),
            ("foreign", "P", "other", 1, false),
            ("self", "D", "", 0, false),
        ];
        let channels: Vec<_> = rooms.iter().map(|(id,kind,team,_,_)| {
            let name=if *id=="dm" {"peer__reader"} else if *id=="self" {"reader__reader"} else {id};
            json!({"id":id,"type":kind,"name":name,"team_id":team,"total_msg_count":99,"total_msg_count_root":5,
                "delete_at":i32::from(*id=="gone")})
        }).collect();
        let members: Vec<_> = rooms
            .iter()
            .filter(|(id, ..)| *id != "notjoined")
            .map(|(id, _, _, mentions, muted)| {
                json!({"user_id":"reader","channel_id":id,"mention_count_root":mentions,
                   "notify_props":{"mark_unread":if *muted {"mention"} else {"all"}}})
            })
            .collect();
        let thread = |id: &str, room: &str, count: u64| json!({"id":id,"post":{"id":id,"channel_id":room},"unread_replies":count});
        let list = |team| {
            Exchange::new(
                "GET",
                &format!("users/me/teams/{team}/threads?per_page=50&extended=false&unread=true"),
                json!({"threads":[thread("p","dm",5),thread("t","silent",2),thread("x","gone",4),thread("r","manual",0)]}),
            )
        };
        fixture::run(
            vec![
                Exchange::new("GET", "users/me/channels", json!(channels)),
                super::super::tests::memberships(json!(members)),
                list("one"),
                list("two"),
            ],
            |s| {
                s.config = Capabilities::parse(&json!({"CollapsedThreads":"always_on"}), "");
                let Response::Badge(result) = s.activity(&Request::Badge {
                    teams: vec!["one".into(), "two".into()],
                    manual: BTreeSet::from(["manual".into()]),
                }) else {
                    return Err("Expected badge".into());
                };
                // Two direct conversations, a mention, one manual rewind and two unique threads.
                assert_eq!(
                    result?,
                    Badge {
                        attention: 6,
                        unread: true
                    }
                );
                Ok(())
            },
        )
    }
}
