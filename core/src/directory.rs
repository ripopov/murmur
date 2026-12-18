use crate::{Event, Item, Result, Session, field, items, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone)]
pub struct Membership {
    pub alerts: crate::alerts::Override,
    pub unread: u64,
    pub mentions: u64,
    pub muted: bool,
    pub favorite: bool,
    pub suppressed: bool,
    pub kind: String,
    pub peer: String,
    pub slug: String,
    pub header: String,
    pub purpose: String,
    pub last_post: i64,
    pub last_viewed: i64,
    pub category: String,
}
impl Membership {
    /// An exact DM match should precede group names containing that username.
    pub(crate) fn exact_person(
        &self,
        row: &Item,
        term: &str,
        people: Option<&crate::People>,
    ) -> bool {
        self.kind == "D"
            && !term.is_empty()
            && (row.name.trim_start_matches('@').eq_ignore_ascii_case(term)
                || people.and_then(|all| all.get(&self.peer)).is_some_and(|p| {
                    p.username.eq_ignore_ascii_case(term) || p.display().to_lowercase() == term
                }))
    }
    #[must_use]
    pub const fn attention(&self) -> bool {
        self.mentions > 0 || self.unread > 0 && !self.muted
    }
    #[must_use]
    pub fn direct(&self) -> bool {
        matches!(self.kind.as_str(), "G" | "D")
    }
}
pub type Memberships = HashMap<String, Membership>;
#[derive(Clone, PartialEq, Eq)]
pub enum Directory {
    Browse(String),
    People(String),
    Join(String),
    Direct(Vec<String>),
    Create(String, bool),
    Favorite(String, bool, bool),
    Mute(String, bool),
    Read(Vec<String>),
}
impl Session {
    pub(super) fn counter(&self, v: &Value, key: &str) -> u64 {
        if self.config.collapsed
            && let Some(n) = v[format!("{key}_root")].as_u64()
        {
            return n;
        }
        v[key].as_u64().unwrap_or_default()
    }
    pub(super) fn last_post(&self, v: &Value) -> i64 {
        if self.config.collapsed
            && let Some(at) = v["last_root_post_at"].as_i64()
        {
            return at;
        }
        v["last_post_at"].as_i64().unwrap_or_default()
    }
    pub(super) fn memberships(&self, team: &str, data: &Value) -> Result<Memberships> {
        let path = format!("users/me/teams/{team}/channels");
        let members = response(self.get(&format!("{path}/members")))?;
        self.membership_index(data, members.as_array().ok_or("Malformed memberships")?)
    }
    pub(super) fn membership_index(&self, data: &Value, members: &[Value]) -> Result<Memberships> {
        let mut map = HashMap::new();
        for v in data.as_array().ok_or("Malformed channel list")? {
            map.insert(
                field(v, "id"),
                Membership {
                    unread: self.counter(v, "total_msg_count"),
                    kind: field(v, "type"),
                    slug: field(v, "name"),
                    header: field(v, "header"),
                    purpose: field(v, "purpose"),
                    last_post: self.last_post(v),
                    peer: if v["type"] == "D" {
                        field(v, "name")
                            .split("__")
                            .find(|s| *s != self.me)
                            .unwrap_or(&self.me)
                            .into()
                    } else {
                        String::new()
                    },
                    ..Membership::default()
                },
            );
        }
        for member in members {
            if let Some(row) = map.get_mut(&field(member, "channel_id")) {
                row.unread = row.unread.saturating_sub(self.counter(member, "msg_count"));
                row.last_viewed = member["last_viewed_at"].as_i64().unwrap_or_default();
                row.mentions = self.counter(member, "mention_count");
                row.muted = member["notify_props"]["mark_unread"] == "mention";
                row.alerts = crate::alerts::Override::parse(&member["notify_props"]);
            }
        }
        Ok(map)
    }
    pub(super) fn directory(&self, team: String, action: Directory) -> Result<Event> {
        let opened = match &action {
            Directory::Browse(query) => {
                let path = format!("teams/{team}/channels");
                let req = if query.is_empty() {
                    self.get(&format!("{path}?per_page=100"))
                } else {
                    self.request(Method::POST, &format!("{path}/search"))
                        .json(&json!({"term":query}))
                };
                let rows = items(&response(req)?);
                return Ok(Event::Found(team, action, rows));
            }
            Directory::People(query) => {
                let data = response(
                    self.request(Method::POST, "users/search")
                        .json(&json!({"term":query,"limit":50,"allow_inactive":false})),
                )?;
                let rows = data
                    .as_array()
                    .ok_or("Malformed profiles")?
                    .iter()
                    .map(|u| Item {
                        slug: field(u, "username"),
                        id: field(u, "id"),
                        name: field(u, "username"),
                    })
                    .collect();
                return Ok(Event::Found(team, action, rows));
            }
            Directory::Join(id) => {
                response(
                    self.request(Method::POST, &format!("channels/{id}/members"))
                        .json(&json!({"user_id":self.me})),
                )?;
                id.clone()
            }
            Directory::Direct(ids) => {
                let group = ids.len() > 1;
                let mut peers = ids.clone();
                peers.push(self.me.clone());
                if group && peers.iter().collect::<HashSet<_>>().len() != peers.len() {
                    return Err("Choose distinct group members");
                }
                let path = if group {
                    "channels/group"
                } else {
                    "channels/direct"
                };
                field(
                    &response(self.request(Method::POST, path).json(&peers))?,
                    "id",
                )
            }
            Directory::Create(name, private) => {
                let slug = name
                    .to_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>();
                let data=response(self.request(Method::POST,"channels").json(&json!({"display_name":name,"name":slug.trim_matches('-'),"team_id":team,"type":if *private{"P"}else{"O"}})))?;
                field(&data, "id")
            }
            Directory::Favorite(id, enable, direct) => {
                self.favorite(&team, id, *enable, *direct)?;
                return Ok(Event::Updated(team, action));
            }
            Directory::Mute(id, muted) => {
                response(
                    self.request(
                        Method::PUT,
                        &format!("channels/{id}/members/{}/notify_props", self.me),
                    )
                    .json(&json!({"mark_unread":if *muted{"mention"}else{"all"}})),
                )?;
                return Ok(Event::Updated(team, action));
            }
            Directory::Read(ids) => {
                let req = if ids.len() == 1 {
                    self.request(Method::POST, "channels/members/me/view").json(
                        &json!({"channel_id":ids[0],"collapsed_threads_supported":self.config.collapsed}),
                    )
                } else {
                    self.request(Method::POST, "channels/members/me/mark_read")
                        .json(ids)
                };
                response(req)?;
                return Ok(Event::Updated(team, action));
            }
        };
        Ok(Event::Opened(team, opened))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub fn exercise(s: &Session, team: &str, username: &str) -> Result<()> {
        let run = |cmd| s.directory(team.into(), cmd);
        let Event::Found(_, _, people) = run(Directory::People(username.into()))? else {
            return Err("people");
        };
        assert!(people.iter().any(|u| u.id == s.me));
        let Event::Opened(_, direct) = run(Directory::Direct(vec![s.me.clone()]))? else {
            return Err("direct");
        };
        let Event::Opened(_, channel) = run(Directory::Create("Example topic".into(), false))?
        else {
            return Err("create");
        };
        let Event::Found(_, _, rows) = run(Directory::Browse("example".into()))? else {
            return Err("search");
        };
        assert!(rows.iter().any(|r| r.id == channel));
        run(Directory::Browse(String::new()))?;
        run(Directory::Join(channel.clone()))?;
        run(Directory::Create("Other topic".into(), true))?;
        run(Directory::Favorite(channel.clone(), true, false))?;
        run(Directory::Mute(channel.clone(), true))?;
        let Event::Channels(_, _, _, members, _) = s.channels(0, team.into())? else {
            return Err("channels");
        };
        assert!(members[&channel].favorite && members[&channel].muted);
        run(Directory::Favorite(channel.clone(), false, false))?;
        run(Directory::Mute(channel.clone(), false))?;
        crate::sidebar::tests::exercise(s, team, &channel, &direct)?;
        crate::manage::tests::exercise(s, team)?;
        run(Directory::Read(vec![channel.clone()]))?;
        run(Directory::Read(vec![channel.clone(), direct]))?;
        assert!(matches!(
            s.execute(crate::Command::Unread(channel))?,
            Event::Counts(_, 0, 0)
        ));
        assert!(run(Directory::Direct(vec![s.me.clone(), s.me.clone()])).is_err());
        Ok(())
    }
}
