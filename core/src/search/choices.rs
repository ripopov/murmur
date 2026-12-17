use super::{Filter, Token};
use crate::{Result, Session, Suggestion, field, file_search, quote::safe_id, response};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    User,
    Public,
    Private,
    Direct,
    Group,
    Extension,
}
pub struct Choice {
    pub kind: Kind,
    pub value: String,
    pub title: String,
    pub id: String,
}

impl Token {
    #[must_use]
    pub fn extensions(&self) -> Vec<Choice> {
        if self.field != Filter::Extension {
            return vec![];
        }
        let prefix = self.term.trim_start_matches('.').to_ascii_lowercase();
        let mut choices = vec![];
        for kind in file_search::Kind::ALL {
            for ext in kind
                .extensions()
                .split_whitespace()
                .filter(|e| e.starts_with(&prefix))
            {
                choices.push(Choice {
                    kind: Kind::Extension,
                    value: ext.into(),
                    title: kind.title().into(),
                    id: String::new(),
                });
            }
        }
        choices.sort_by_key(|row| row.value != prefix);
        choices
    }
    #[must_use]
    pub fn lookup(&self, team: &str) -> Option<Lookup> {
        if !matches!(self.field, Filter::In | Filter::From)
            || !safe_id(team)
            || self.term.len() > 128
        {
            return None;
        }
        let name = self.term.trim_start_matches(['~', '@']);
        if name.contains(['"', ':', '/', '?', '#']) || name.contains(char::is_whitespace) {
            return None;
        }
        Some(Lookup {
            team: team.into(),
            term: name.into(),
            users: self.field == Filter::From,
            direct: self.field == Filter::In && self.term.starts_with('@'),
        })
    }
}
pub struct Lookup {
    team: String,
    term: String,
    users: bool,
    direct: bool,
}
fn safe_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
}
fn user(row: &Value) -> Option<Choice> {
    let s = Suggestion::person(row, false);
    safe_name(&s.value).then_some(Choice {
        kind: Kind::User,
        value: s.value,
        title: s.detail,
        id: s.id,
    })
}
fn channel(row: &Value, team: &str, direct: bool) -> Option<Choice> {
    let id = field(row, "id");
    let title = field(row, "display_name");
    let (kind, value) = match row["type"].as_str()? {
        "O" | "P" if !direct && row["team_id"] == team => {
            let value = field(row, "name");
            if !safe_name(&value) {
                return None;
            }
            (
                if row["type"] == "P" {
                    Kind::Private
                } else {
                    Kind::Public
                },
                value,
            )
        }
        "D" | "G" => {
            let names = title
                .split(',')
                .map(|n| n.trim().trim_start_matches('@'))
                .collect::<Vec<_>>();
            if !names.iter().all(|name| safe_name(name)) || row["type"] == "D" && names.len() != 1 {
                return None;
            }
            let kind = if row["type"] == "G" {
                Kind::Group
            } else {
                Kind::Direct
            };
            (kind, format!("@{}", names.join(",")))
        }
        _ => return None,
    };
    Some(Choice {
        kind,
        value,
        title,
        id,
    })
}
impl Lookup {
    pub(crate) fn find(&self, s: &Session) -> Result<Vec<Choice>> {
        let data = if self.users {
            response(s.get("users/autocomplete").query(&[
                ("in_team", &*self.team),
                ("name", &self.term),
                ("limit", "40"),
            ]))?
        } else {
            response(
                s.get(&format!("teams/{}/channels/search_autocomplete", self.team))
                    .query(&[("name", &self.term)]),
            )?
        };
        let raw = if self.users { &data["users"] } else { &data };
        let mut ids = HashSet::new();
        let mut rows: Vec<_> = raw
            .as_array()
            .ok_or("Malformed search suggestions")?
            .iter()
            .filter(|r| r["delete_at"].as_i64().unwrap_or_default() == 0)
            .filter_map(|r| {
                if self.users {
                    user(r)
                } else {
                    channel(r, &self.team, self.direct)
                }
            })
            .filter(|r| safe_id(&r.id) && ids.insert(r.id.clone()))
            .take(80)
            .collect();
        rows.sort_by_cached_key(|r| {
            (
                r.kind,
                !r.value
                    .trim_start_matches('@')
                    .eq_ignore_ascii_case(&self.term),
                r.title.to_lowercase(),
            )
        });
        Ok(rows)
    }
}
