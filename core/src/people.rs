//! Resolve only the users needed by this account. REST snapshots and live
//! status updates can arrive in either order.
use crate::{Command, Event, Preview, Result, Session, Status, field, files, response};
use reqwest::Method;
use serde_json::Value;
use std::{collections::HashMap, io::Read};

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Details {
    pub first: String,
    pub last: String,
    pub nickname: String,
    pub position: String,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    #[default]
    Member,
    Guest,
    Bot,
}
#[derive(Default, Clone)]
pub struct Profile {
    pub token_role: bool,
    pub keywords: Option<crate::alerts::Keywords>,
    pub alerts: crate::alerts::Preferences,
    pub id: String,
    pub username: String,
    pub details: Details,
    pub email: String,
    pub timezone: String,
    pub status: Status,
    pub presence: String,
    pub picture: i64,
    pub active: bool,
    pub role: Role,
}
impl Profile {
    pub(super) fn parse(row: &Value) -> Self {
        let tz = &row["timezone"];
        let auto = tz["useAutomaticTimezone"] != "false" && tz["useAutomaticTimezone"] != false;
        let props = &row["notify_props"];
        Self {
            keywords: None,
            alerts: crate::alerts::Preferences::parse(props),
            presence: String::new(),
            id: field(row, "id"),
            username: field(row, "username"),
            details: Details {
                first: field(row, "first_name"),
                last: field(row, "last_name"),
                nickname: field(row, "nickname"),
                position: field(row, "position"),
            },
            email: field(row, "email"),
            timezone: field(
                tz,
                if auto {
                    "automaticTimezone"
                } else {
                    "manualTimezone"
                },
            ),
            status: serde_json::from_str(&field(&row["props"], "customStatus")).unwrap_or_default(),
            picture: row["last_picture_update"].as_i64().unwrap_or_default(),
            active: row["delete_at"].as_i64().unwrap_or_default() == 0,
            token_role: crate::security::tokens::granted(row),
            role: if row["is_bot"] == true {
                Role::Bot
            } else if field(row, "roles")
                .split_whitespace()
                .any(|r| r == "system_guest")
            {
                Role::Guest
            } else {
                Role::Member
            },
        }
    }

    #[must_use]
    pub fn full_name(&self) -> String {
        format!("{} {}", self.details.first, self.details.last)
            .trim()
            .into()
    }
    #[must_use]
    pub fn matches(&self, term: &str) -> bool {
        self.username.to_lowercase().contains(term)
            || self.email.to_lowercase().contains(term)
            || self.details.nickname.to_lowercase().contains(term)
            || self.full_name().to_lowercase().contains(term)
    }
    #[must_use]
    pub fn display(&self) -> String {
        if !self.details.nickname.is_empty() {
            return self.details.nickname.clone();
        }
        let full = self.full_name();
        if full.is_empty() {
            self.username.clone()
        } else {
            full
        }
    }
}

pub struct Batch {
    ids: Vec<String>,
    epoch: u64,
}
pub struct Profiles {
    batch: Batch,
    profiles: Result<Vec<Profile>>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub user: String,
    pub version: i64,
}

#[derive(Default)]
pub struct People {
    rows: HashMap<String, Profile>,
    waiting: HashMap<String, u64>,
    live: HashMap<String, String>,
    epoch: u64,
}

impl People {
    pub fn values(&self) -> impl Iterator<Item = &Profile> {
        self.rows.values()
    }
    #[must_use]
    pub fn get(&self, user: &str) -> Option<&Profile> {
        self.rows.get(user)
    }
    #[must_use]
    pub fn username(&self, user: &str) -> &str {
        self.get(user).map_or("…", |p| &p.username)
    }
    #[must_use]
    pub fn loading(&self, id: &str) -> bool {
        self.waiting.contains_key(id)
    }
    #[must_use]
    pub fn known(&self, id: &str) -> bool {
        self.rows.contains_key(id) || self.loading(id)
    }
    pub fn presence(&mut self, user: String, status: String) {
        if let Some(row) = self.rows.get_mut(&user) {
            row.presence.clone_from(&status);
        }
        if self.waiting.contains_key(&user) {
            self.live.insert(user, status);
        }
    }
    pub fn queue<'a>(
        &mut self,
        users: impl IntoIterator<Item = &'a str>,
        refresh: bool,
    ) -> Vec<Command> {
        self.epoch = self.epoch.wrapping_add(1);
        let epoch = self.epoch;
        let mut ids = Vec::new();
        for user in users {
            if user.is_empty()
                || self.waiting.get(user) == Some(&epoch)
                || (!refresh && self.known(user))
            {
                continue;
            }
            self.live.remove(user);
            self.waiting.insert(user.into(), epoch);
            ids.push(user.to_owned());
        }
        ids.chunks(100)
            .map(|ids| {
                Command::Profiles(Batch {
                    ids: ids.to_vec(),
                    epoch,
                })
            })
            .collect()
    }
    /// # Errors
    /// Releases the batch for retry on network or format errors.
    pub fn resolve(&mut self, mut result: Profiles) -> Result<Vec<Picture>> {
        let mut photos = vec![];
        for id in result.batch.ids {
            if self.waiting.get(&id) != Some(&result.batch.epoch) {
                continue;
            }
            self.waiting.remove(&id);
            let live = self.live.remove(&id);
            let Ok(rows) = &mut result.profiles else {
                continue;
            };
            let Some(index) = rows.iter().position(|row| row.id == id) else {
                continue;
            };
            let mut row = rows.swap_remove(index);
            let old = self.rows.get(&id);
            if let Some(status) = live {
                row.presence = status;
            } else if row.presence.is_empty()
                && let Some(prev) = old
            {
                row.presence.clone_from(&prev.presence);
            }
            if row.picture != old.map_or(0, |p| p.picture) {
                photos.push(Picture {
                    user: id.clone(),
                    version: row.picture,
                });
            }
            self.rows.insert(id, row);
        }
        result.profiles.map(|_| photos)
    }
}

impl Session {
    pub(super) fn users(&self, ids: &[String]) -> Result<Vec<Profile>> {
        // Bulk profile results omit even our own notification preferences.
        // Do not infer the user's rules from another account's public profile.
        let others: Vec<_> = ids.iter().filter(|id| *id != &self.me).collect();
        let mut users = if others.is_empty() {
            vec![]
        } else {
            let Value::Array(rows) =
                response(self.request(Method::POST, "users/ids").json(&others))?
            else {
                return Err("Malformed profiles");
            };
            rows
        };
        if others.len() != ids.len() {
            let private = response(self.get("users/me"))?;
            if private["id"] != self.me {
                return Err("Profile does not match this account");
            }
            users.retain(|row| row["id"] != self.me);
            users.push(private);
        }
        let statuses =
            response(self.request(Method::POST, "users/status/ids").json(ids)).unwrap_or_default();
        let statuses: HashMap<_, _> = statuses
            .as_array()
            .into_iter()
            .flatten()
            .map(|u| (field(u, "user_id"), field(u, "status")))
            .collect();
        let mut rows = Vec::new();
        for user in &users {
            let mut row = Profile::parse(user);
            if row.id == self.me {
                row.keywords = crate::alerts::Keywords::compile(&row);
            }
            if let Some(s) = statuses.get(&row.id) {
                row.presence.clone_from(s);
            }
            rows.push(row);
        }
        Ok(rows)
    }
    pub(super) fn profiles(&self, batch: Batch) -> Event {
        let profiles = self.users(&batch.ids);
        Event::Profiles(Profiles { batch, profiles })
    }
    pub(super) fn picture(&self, picture: &Picture) -> Option<Preview> {
        let mut data = Vec::new();
        self.get(&format!("users/{}/image", picture.user))
            .query(&[("_", picture.version)])
            .send()
            .ok()?
            .error_for_status()
            .ok()?
            .take(1_048_577)
            .read_to_end(&mut data)
            .ok()?;
        match files::decode_preview(String::new(), data).ok()? {
            Event::Preview(_, v @ (Preview::Jpeg(_) | Preview::Png(_))) => Some(v),
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn overlays_newer_live_state_and_bounds_requests() -> Result<()> {
        let mut people = People::default();
        let ids: Vec<_> = (0..213).map(|i| i.to_string()).collect();
        assert_eq!(people.queue(ids.iter().map(String::as_str), false).len(), 3);
        assert!(people.queue(["1", "2"], false).is_empty());
        let next = |p: &mut People| match p.queue(["1", "1", ""], true).pop() {
            Some(Command::Profiles(batch)) => Ok(batch),
            _ => Err("missing batch"),
        };
        let stale = next(&mut people)?;
        let current = next(&mut people)?;
        assert_eq!(current.ids.len(), 1);
        people.presence("1".into(), "dnd".into());
        let row = Profile::parse(
            &json!({"id":"1","username":"r","first_name":"R","last_name":"Lee","nickname":"Ren","last_picture_update":77,"timezone":{"useAutomaticTimezone":"false","manualTimezone":"Asia/Tokyo"}}),
        );
        assert_eq!(row.display(), "Ren");
        assert_eq!(row.timezone, "Asia/Tokyo");
        assert_eq!(row.full_name(), "R Lee");
        assert!(
            people
                .resolve(Profiles {
                    batch: stale,
                    profiles: Ok(vec![row.clone()])
                })?
                .is_empty()
        );
        assert_eq!(people.username("1"), "…");
        let pics = people.resolve(Profiles {
            batch: current,
            profiles: Ok(vec![row.clone()]),
        })?;
        assert_eq!(pics[0].version, 77);
        assert_eq!(
            people
                .values()
                .map(|p| p.username.as_str())
                .collect::<Vec<_>>(),
            ["r"]
        );
        let batch = next(&mut people)?;
        assert!(
            people
                .resolve(Profiles {
                    batch,
                    profiles: Ok(vec![row])
                })?
                .is_empty()
        );
        assert_eq!(people.get("1").ok_or("missing")?.presence, "dnd");
        people.presence("1".into(), "online".into());
        assert_eq!(people.username("1"), "r");
        let batch = next(&mut people)?;
        assert!(
            people
                .resolve(Profiles {
                    batch,
                    profiles: Err("offline")
                })
                .is_err()
        );
        assert_eq!(people.get("1").ok_or("missing")?.presence, "online");
        assert_eq!(Profile::parse(&json!({"username":"j"})).display(), "j");
        Ok(())
    }
}
