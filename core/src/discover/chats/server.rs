//! Mattermost conversation endpoints. The group name is a server-defined
//! identifier. Compare it to the full member list to reject truncated replies.
use super::{Batch, MAX, Profile};
use crate::{Result, Session, discover::pages::SIZE, field, quote::safe_id, response};
use reqwest::Method;
use serde_json::json;
use sha1::{Digest, Sha1};
use std::collections::HashSet;

const INVALID: &str = "The conversation did not match the requested participants.";
const BAD_USERS: &str = "The server returned an invalid list of people.";
const LIMIT: usize = 100;

fn slug(ids: &[String], me: &str) -> String {
    let mut peers: Vec<_> = ids.iter().map(String::as_str).chain([me]).collect();
    peers.sort_unstable();
    if peers.len() == 2 {
        return peers.join("__");
    }
    // Match model.GetGroupNameFromUserIds. Authorization always stays on the server.
    let mut hash = Sha1::new();
    for peer in peers {
        hash.update(peer.as_bytes());
    }
    data_encoding::HEXLOWER.encode(&hash.finalize())
}
impl Session {
    pub(in crate::discover) fn find_people(
        &self,
        term: &str,
        page: usize,
    ) -> Result<Batch<Profile>> {
        let (request, limit) = if term.is_empty() {
            (
                self.get(&format!("users?page={page}&per_page={SIZE}&active=true")),
                SIZE,
            )
        } else {
            (
                self.request(Method::POST, "users/search")
                    .json(&json!({"term":term,"limit":LIMIT,"allow_inactive":false})),
                LIMIT,
            )
        };
        let raw = response(request)?;
        let users = raw
            .as_array()
            .filter(|r| r.len() <= limit)
            .ok_or(BAD_USERS)?;
        let mut seen = HashSet::new();
        let mut rows = vec![];
        for user in users {
            let profile = Profile::parse(user);
            if !safe_id(&profile.id) || profile.username.trim().is_empty() {
                return Err(BAD_USERS);
            }
            if profile.id != self.me && profile.active && seen.insert(profile.id.clone()) {
                rows.push(profile);
            }
        }
        Ok(Batch {
            rows,
            extent: users.len(),
        })
    }
    pub(in crate::discover) fn group_ids(&self, room: &str, name: &str) -> Result<Vec<String>> {
        let roster = self.roster(room)?;
        let ids: Vec<_> = roster
            .ids()
            .filter(|i| *i != self.me)
            .map(str::to_owned)
            .collect();
        if !(2..=MAX).contains(&ids.len()) || slug(&ids, &self.me) != name {
            return Err(INVALID);
        }
        Ok(ids)
    }
    pub(crate) fn direct(&self, ids: &[String]) -> Result<String> {
        if !(1..=MAX).contains(&ids.len()) || !ids.iter().all(|id| safe_id(id)) {
            return Err("Choose one to seven participants.");
        }
        let (path, kind) = if ids.len() == 1 {
            ("channels/direct", "D")
        } else {
            if ids.contains(&self.me) || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
                return Err("Choose distinct group members");
            }
            ("channels/group", "G")
        };
        let peers: Vec<_> = ids.iter().chain([&self.me]).collect();
        let room = response(self.request(Method::POST, path).json(&peers))?;
        let id = field(&room, "id");
        if !safe_id(&id)
            || room["type"] != kind
            || room["name"] != slug(ids, &self.me)
            || room["delete_at"].as_i64().unwrap_or_default() != 0
        {
            return Err(INVALID);
        }
        Ok(id)
    }
}
