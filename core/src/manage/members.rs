use super::{Scope, Target};
use crate::{Profile, Result, Session, field, quote::safe_id, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const PAGE: usize = 40;
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub team: String,
    pub term: String,
    pub invite: bool,
    pub page: u32,
}
pub struct Member {
    pub profile: Profile,
    pub admin: bool,
    pub guest: bool,
}
#[derive(Default)]
pub struct Page {
    pub rows: Vec<Member>,
    pub groups: Vec<Target>,
    pub warning: Option<&'static str>,
    pub more: bool,
    pub truncated: bool,
}
impl Query {
    pub(crate) fn fetch(&self, scope: &Scope, session: &Session) -> Result<Value> {
        let id = scope.id();
        if self.invite && !scope.team() && !safe_id(&self.team) {
            return Err("Choose a team to invite from");
        }
        let term = self.term.trim().trim_start_matches(['@', '＠']);
        let key = match (scope.team(), self.invite) {
            (true, true) => "not_in_team",
            (true, false) => "in_team",
            (false, true) => "not_in_channel",
            (false, false) => "in_channel",
        };
        let request = if term.is_empty() {
            let mut query = session
                .get("users")
                .query(&[
                    ("page", self.page.to_string()),
                    ("per_page", PAGE.to_string()),
                ])
                .query(&[("active", "true"), (key, id)]);
            if self.invite && !scope.team() {
                query = query.query(&[("in_team", &self.team)]);
            }
            query
        } else {
            let filter = if key == "in_team" {
                "team_id".into()
            } else {
                format!("{key}_id")
            };
            let mut body = json!({"term":term,"limit":100,"allow_inactive":false});
            body[filter] = json!(id);
            if self.invite && !scope.team() {
                body["team_id"] = json!(self.team);
            }
            session.request(Method::POST, "users/search").json(&body)
        };
        response(request)
    }
}
impl Session {
    pub(super) fn managed_members(&self, scope: &Scope, path: &str, q: &Query) -> Result<Page> {
        let users = q.fetch(scope, self)?;
        let rows = users.as_array().ok_or("Malformed users")?;
        let mut ids = HashSet::new();
        let people: Vec<_> = rows
            .iter()
            .map(Profile::parse)
            .filter(|p| {
                p.active
                    && safe_id(&p.id)
                    && (!q.invite || p.id != self.me)
                    && ids.insert(p.id.clone())
            })
            .collect();
        let roles = if q.invite || people.is_empty() {
            HashMap::new()
        } else {
            let selected: Vec<_> = people.iter().map(|p| &p.id).collect();
            let memberships = response(
                self.request(Method::POST, &format!("{path}/members/ids"))
                    .json(&selected),
            )?;
            memberships
                .as_array()
                .ok_or("Malformed members")?
                .iter()
                .filter(|m| {
                    m[if scope.team() {
                        "team_id"
                    } else {
                        "channel_id"
                    }] == scope.id()
                        && m["delete_at"].as_i64().unwrap_or_default() == 0
                })
                .map(|m| {
                    (
                        field(m, "user_id"),
                        (m["scheme_admin"] == true, m["scheme_guest"] == true),
                    )
                })
                .collect()
        };
        let entries = people
            .into_iter()
            .filter_map(|profile| {
                let (admin, guest) = if q.invite {
                    (false, false)
                } else {
                    *roles.get(&profile.id)?
                };
                let guest = guest || profile.role == crate::Role::Guest;
                Some(Member {
                    profile,
                    admin: admin && !guest,
                    guest,
                })
            })
            .collect();
        let (groups, warning) = self.invite_groups(scope, q);
        Ok(Page {
            rows: entries,
            groups,
            warning,
            more: q.term.trim().is_empty() && rows.len() == PAGE,
            truncated: !q.term.trim().is_empty() && rows.len() >= 100,
        })
    }
}
