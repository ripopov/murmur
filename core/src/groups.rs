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
