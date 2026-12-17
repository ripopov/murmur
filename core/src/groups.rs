//! User groups have a stable identity independent of the display name. Some
//! directory groups have no mention handle, and archived groups retain theirs.
use crate::{field, quote::safe_id};
use serde_json::Value;

#[derive(Clone, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub display: String,
    pub description: String,
    pub source: String,
    pub count: Option<u64>,
    pub here: Option<u64>,
    pub archived: bool,
    pub references: bool,
}

#[must_use]
pub fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !matches!(name, "all" | "here" | "channel")
        && name.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-' | b'.')
        })
}
impl Group {
    pub(crate) fn parse(row: &Value) -> Option<Self> {
        let id = field(row, "id");
        let source = field(row, "source");
        if !safe_id(&id) || !matches!(source.as_str(), "ldap" | "custom") {
            return None;
        }
        let name = field(row, "name");
        let display = field(row, "display_name");
        let archived = row["delete_at"].as_i64()? != 0;
        Some(Self {
            id,
            display,
            source,
            description: field(row, "description"),
            archived,
            count: row["member_count"].as_u64(),
            here: row["channel_member_count"].as_u64(),
            references: !archived && row["allow_reference"] == true && valid_name(&name),
            name,
        })
    }

    #[must_use]
    pub fn custom(&self) -> bool {
        self.source == "custom"
    }
}

pub(crate) fn changed(name: &str) -> bool {
    matches!(
        name,
        "received_group"
            | "received_group_associated_to_team"
            | "received_group_not_associated_to_team"
            | "received_group_associated_to_channel"
            | "received_group_not_associated_to_channel"
            | "group_member_add"
            | "group_member_deleted"
            | "role_updated"
            | "user_role_updated"
            | "channel_scheme_updated",
    )
}

mod directory;
#[cfg(test)]
mod tests;
mod write;

use crate::{Feature, Profile, Result, Session};
use std::collections::HashSet;
pub use write::{Change, Fields};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Active,
    Mine,
    Archived,
}

#[derive(Default)]
pub struct Rights(HashSet<String>);
impl Rights {
    fn load(session: &Session) -> Self {
        if session.config.enabled(Feature::CustomGroups) {
            Self(session.scope_permissions(None, None).unwrap_or_default())
        } else {
            Self::default()
        }
    }
    #[must_use]
    pub fn create(&self) -> bool {
        self.0.contains("create_custom_group")
    }
    #[must_use]
    pub fn allowed(&self, group: &Group, change: Change) -> bool {
        group.custom()
            && group.archived == matches!(change, Change::Restore)
            && self.0.contains(change.permission())
    }
}
pub enum Request {
    Browse(Filter, String, u32),
    Inspect(String),
    Members(String, String, u32),
    Candidates(Option<String>, String),
    Create(Fields, Vec<String>),
    Update(Box<Group>, Fields),
    Archive(Box<Group>),
    Restore(Box<Group>),
    Add(String, Vec<String>),
    Remove(String, String),
}

#[derive(Default)]
pub struct Page {
    pub rows: Vec<Group>,
    pub more: bool,
    pub rights: Rights,
}

pub struct Details {
    pub group: Group,
    pub rights: Rights,
    pub joined: Option<bool>,
}
#[derive(Default)]
pub struct People {
    pub rows: Vec<Profile>,
    pub more: bool,
    pub truncated: bool,
}
pub enum Reply {
    Groups(Page),
    Details(Details),
    People(People),
    Changed(Group),
    Membership(String),
}

impl Request {
    #[must_use]
    pub const fn writing(&self) -> bool {
        matches!(
            self,
            Self::Create(..)
                | Self::Update(..)
                | Self::Archive(_)
                | Self::Restore(_)
                | Self::Add(..)
                | Self::Remove(..)
        )
    }
    pub(crate) fn execute(&self, session: &Session) -> Result<Reply> {
        if !session.config.enabled(Feature::GroupMentions) {
            return Err("User groups are unavailable on this server");
        }
        match self {
            Self::Browse(filter, term, page) => session
                .browse_groups(*filter, term, *page)
                .map(Reply::Groups),
            Self::Inspect(id) => session.inspect_group(id).map(Reply::Details),
            Self::Members(id, term, page) => {
                session.group_people(id, term, *page).map(Reply::People)
            }
            Self::Candidates(id, term) => {
                session.other_people(id.as_deref(), term).map(Reply::People)
            }
            Self::Create(fields, users) => session.create_group(fields, users).map(Reply::Changed),
            Self::Update(base, fields) => session.update_group(base, fields).map(Reply::Changed),
            Self::Archive(base) | Self::Restore(base) => session
                .archive_group(base, matches!(self, Self::Archive(_)))
                .map(Reply::Changed),
            Self::Add(group, ids) => session.change_members(group, ids, true),
            Self::Remove(group, user) => {
                session.change_members(group, std::slice::from_ref(user), false)
            }
        }
    }
}

fn path(id: &str) -> Result<String> {
    if !safe_id(id) {
        return Err("Invalid group identifier");
    }
    Ok(format!("groups/{id}"))
}

const MISMATCH: &str = "The server returned a different group. Reload and try again.";
fn checked(raw: &Value, id: &str) -> Result<Group> {
    Group::parse(raw).filter(|g| g.id == id).ok_or(MISMATCH)
}
