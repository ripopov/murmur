//! Evaluate effective grants per channel. A private role in one channel
//! must never enable invitations to another channel.
use super::{Channel, Info};
use crate::{Result, Session, field, quote::safe_id, response};
use reqwest::Method;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

const ROOMS: &str = "Could not verify channels. Reload before inviting people.";

fn guest_access(row: &Value) -> bool {
    if row["policy_actions"].is_object() {
        row["policy_actions"]["membership"] != true
    } else {
        row["policy_enforced"] != true
    }
}

impl Session {
    pub(super) fn invitable_channels(&self, info: &Info) -> Result<Vec<Channel>> {
        let path = format!("users/me/teams/{}/channels", info.team_id);
        let rows = response(self.get(&path))?;
        let members = response(self.get(&format!("{path}/members")))?;
        let assigned: HashMap<&str, &str> = members
            .as_array()
            .ok_or(ROOMS)?
            .iter()
            .filter(|m| {
                m["user_id"] == self.me
                    && m["delete_at"].as_i64().unwrap_or_default() == 0
                    && m["scheme_guest"] != true
            })
            .filter_map(|m| Some((m["channel_id"].as_str()?, m["roles"].as_str()?)))
            .collect();
        let candidates: Vec<_> = rows
            .as_array()
            .ok_or(ROOMS)?
            .iter()
            .filter(|row| {
                row["team_id"] == info.team_id
                    && row["delete_at"].as_i64().unwrap_or_default() == 0
                    && row["group_constrained"] != true
                    && matches!(row["type"].as_str(), Some("O" | "P"))
            })
            .filter_map(|row| {
                let id = row["id"].as_str().filter(|id| safe_id(id))?;
                Some((row, *assigned.get(id)?))
            })
            .collect();
        let names: BTreeSet<_> = candidates
            .iter()
            .flat_map(|(_, roles)| roles.split_ascii_whitespace().map(str::to_owned))
            .collect();
        let roles = if names.is_empty() {
            HashMap::new()
        } else {
            let result = response(self.request(Method::POST, "roles/names").json(&names))?;
            super::super::permissions::role_map(&names, &result).ok_or(ROOMS)?
        };
        let mut seen = HashSet::new();
        let mut rooms = Vec::new();
        for (row, assigned) in candidates {
            let private = row["type"] == "P";
            let grant = if private {
                "manage_private_channel_members"
            } else {
                "manage_public_channel_members"
            };
            if !info.grants.has(grant)
                && !assigned
                    .split_ascii_whitespace()
                    .any(|name| roles.get(name).is_some_and(|p| p.contains(grant)))
            {
                continue;
            }
            let id = field(row, "id");
            let name = field(row, "display_name");
            if name.trim().is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            rooms.push(Channel {
                id,
                name,
                slug: field(row, "name"),
                private,
                guest_allowed: guest_access(row),
            });
        }
        rooms.sort_by_cached_key(|r| (r.name.to_lowercase(), r.slug.clone()));
        Ok(rooms)
    }
}
