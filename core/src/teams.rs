//! Team discovery and enrollment are scoped to one authenticated server.
//! A pasted invitation never determines where the HTTP request is sent.
pub mod icon;
mod invite;
use crate::{Item, Result, Session, field, quote::safe_id, response};
pub(crate) use invite::registration;
pub use invite::{Offer, invite_link};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashSet;

const PAGE: usize = 40;

#[derive(Clone)]
pub enum Request {
    Browse {
        term: String,
        page: u32,
    },
    Create {
        display: String,
        slug: String,
        open: bool,
    },
    Join(String),
    Preview(String),
    Accept(Offer),
}
#[derive(Clone)]
pub struct Team {
    pub item: Item,
    pub description: String,
    pub icon_version: i64,
}
impl Team {
    fn parse(row: &Value) -> Option<Self> {
        let id = field(row, "id");
        let name = field(row, "display_name");
        let slug = field(row, "name");
        if !safe_id(&id)
            || !safe_id(&slug)
            || name.trim().is_empty()
            || row["delete_at"].as_i64().unwrap_or_default() != 0
        {
            return None;
        }
        Some(Self {
            item: Item { slug, id, name },
            description: field(row, "description"),
            icon_version: icon::version(row),
        })
    }
}
pub enum Reply {
    List { rows: Vec<Team>, more: bool },
    Joined(String),
    Review(Offer),
}

#[must_use]
pub fn address(display: &str) -> String {
    let mut slug = String::new();
    for c in display.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 64 {
            break;
        }
    }
    slug.truncate(slug.trim_end_matches('-').len());
    slug
}
/// Check a proposed name and address before submitting team creation.
///
/// # Errors
/// Returns the first invalid field or reserved address prefix.
pub fn validate(display: &str, slug: &str) -> Result<()> {
    if !(2..=64).contains(&display.trim().chars().count()) {
        return Err("Use a team name between 2 and 64 characters");
    }
    if !(2..=64).contains(&slug.len())
        || slug.ends_with('-')
        || !slug.as_bytes()[0].is_ascii_lowercase()
        || !slug
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return Err(
            "Start the address with a letter. Use 2–64 lowercase letters, digits or internal hyphens.",
        );
    }
    if [
        "signup",
        "login",
        "admin",
        "channel",
        "post",
        "api",
        "oauth",
        "error",
        "help",
        "plugins",
        "playbooks",
        "boards",
    ]
    .iter()
    .any(|prefix| slug.starts_with(prefix))
    {
        return Err("This address begins with a reserved word. Choose another address.");
    }
    Ok(())
}

impl Session {
    fn find_teams(&self, term: &str, page: u32) -> Result<Reply> {
        let browse = term.is_empty();
        let data = if browse {
            response(self.get(&format!(
                "teams?page={page}&per_page={PAGE}&for_directory=true"
            )))?
        } else {
            // The public-only endpoint rejects pagination parameters.
            response(
                self.request(Method::POST, "teams/search")
                    .json(&json!({"term":term,"allow_open_invite":true,"for_directory":true})),
            )?
        };
        let raw = data
            .as_array()
            .or_else(|| data["teams"].as_array())
            .ok_or("Malformed team directory")?;
        let mut ids = HashSet::new();
        let mut candidates = raw
            .iter()
            .filter(|row| row["allow_open_invite"] == true && row["group_constrained"] != true)
            .filter_map(Team::parse)
            .filter(|t| ids.insert(t.item.id.clone()));
        let (rows, more) = if browse {
            (candidates.collect(), raw.len() >= PAGE)
        } else {
            let offset = usize::try_from(page)
                .unwrap_or(usize::MAX)
                .saturating_mul(PAGE);
            let rows = candidates.by_ref().skip(offset).take(PAGE).collect();
            (rows, candidates.next().is_some())
        };
        Ok(Reply::List { rows, more })
    }
    pub(super) fn enroll(&self, request: &Request) -> Result<Reply> {
        let team = match request {
            Request::Browse { term, page } => return self.find_teams(term.trim(), *page),
            Request::Preview(raw) => return self.preview_invite(raw).map(Reply::Review),
            Request::Create {
                display,
                slug,
                open,
            } => {
                validate(display, slug)?;
                let body = json!({"name":slug,"display_name":display.trim(),"type":"O","allow_open_invite":open});
                let result = self
                    .request(Method::POST, "teams")
                    .json(&body)
                    .send()
                    .map_err(
                        |_| "Check your team list before retrying. The server did not respond.",
                    )?;
                if matches!(result.status().as_u16(), 400 | 409) {
                    return Err(
                        "The server rejected this name or address. Check if it is already taken.",
                    );
                }
                let row = crate::decode_response(result)?;
                Team::parse(&row).ok_or("Invalid team response")?.item.id
            }
            Request::Join(team) if safe_id(team) => {
                let row = response(
                    self.request(Method::POST, &format!("teams/{team}/members"))
                        .json(&json!({"team_id":team,"user_id":self.me})),
                )?;
                self.joined(&row, Some(team))?
            }
            Request::Join(_) => return Err("Invalid team"),
            Request::Accept(offer) => self.accept_invite(offer)?,
        };
        Ok(Reply::Joined(team))
    }

    fn joined(&self, row: &Value, expected: Option<&str>) -> Result<String> {
        let team = field(row, "team_id");
        if !safe_id(&team)
            || expected.is_some_and(|id| id != team)
            || row["user_id"] != self.me
            || row["delete_at"].as_i64().unwrap_or_default() != 0
        {
            return Err("Could not verify your membership. Refresh your team list.");
        }
        Ok(team)
    }
}
#[cfg(test)]
pub(crate) mod tests;
