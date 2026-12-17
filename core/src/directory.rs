use crate::{Event, Item, Result, Session, field, items, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone)]
pub struct Membership {
    pub unread: u64,
    pub mentions: u64,
    pub muted: bool,
    pub favorite: bool,
    pub kind: String,
    pub peer: String,
    pub slug: String,
    pub category: String,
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
    pub(super) fn memberships(&self, team: &str, data: &Value) -> Result<Memberships> {
        let path = format!("users/me/teams/{team}/channels");
        let members = response(self.get(&format!("{path}/members")))?;
        let categories = response(self.get(&format!("{path}/categories"))).unwrap_or_default();
        let mut map = HashMap::new();
        for v in data.as_array().ok_or("Malformed channel list")? {
            map.insert(
                field(v, "id"),
                Membership {
                    unread: v["total_msg_count"].as_u64().unwrap_or_default(),
                    kind: field(v, "type"),
                    slug: field(v, "name"),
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
        for member in members.as_array().ok_or("Malformed memberships")? {
            if let Some(row) = map.get_mut(&field(member, "channel_id")) {
                row.unread = row
                    .unread
                    .saturating_sub(member["msg_count"].as_u64().unwrap_or_default());
                row.mentions = member["mention_count"].as_u64().unwrap_or_default();
                row.muted = member["notify_props"]["mark_unread"] == "mention";
            }
        }
        for group in categories["categories"].as_array().into_iter().flatten() {
            for id in group["channel_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if let Some(row) = map.get_mut(id) {
                    row.favorite = group["type"] == "favorites";
                    row.category = field(group, "display_name");
                }
            }
        }
        Ok(map)
    }
    fn favorite(&self, team: &str, channel: &str, enable: bool, direct: bool) -> Result<()> {
        let path = format!("users/me/teams/{team}/channels/categories");
        let mut value = response(self.get(&path))?;
        let groups = value["categories"]
            .as_array_mut()
            .ok_or("No categories available")?;
        let target = if enable {
            "favorites"
        } else if direct {
            "direct_messages"
        } else {
            "channels"
        };
        let mut found = false;
        for group in &mut *groups {
            let selected = group["type"] == target;
            if group["channel_ids"].is_null() {
                group["channel_ids"] = json!([]);
            }
            let ids = group["channel_ids"]
                .as_array_mut()
                .ok_or("Invalid category")?;
            ids.retain(|v| v != channel);
            if selected {
                ids.push(json!(channel));
                found = true;
            }
        }
        if !found {
            return Err("No matching category");
        }
        response(self.request(Method::PUT, &path).json(groups))?;
        Ok(())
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
                    self.request(Method::POST, "channels/members/me/view")
                        .json(&json!({"channel_id":ids[0]}))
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
        let Event::Channels(_, _, members) = s.channels(team.into())? else {
            return Err("channels");
        };
        assert!(members[&channel].favorite && members[&channel].muted);
        run(Directory::Favorite(channel.clone(), false, false))?;
        run(Directory::Mute(channel.clone(), false))?;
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
