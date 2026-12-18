use super::{Batch, Source, pages::SIZE};
use crate::{Item, Membership, Result, Session, field, quote::safe_id, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashSet;

const MALFORMED: &str = "The server returned an invalid channel list. Try again.";
const RECHECK: &str = "Channel access changed. Refresh the list before joining.";

#[derive(Clone, Debug)]
pub struct Channel {
    pub item: Item,
    pub purpose: String,
    pub members: Option<u64>,
    pub private: bool,
    pub archived: bool,
    pub restricted: bool,
}
pub fn restricted(row: &Value) -> bool {
    row["group_constrained"] == true
        || if row["policy_actions"].is_object() {
            row["policy_actions"]["membership"] == true
        } else {
            row["policy_enforced"] == true
        }
}
impl Channel {
    #[must_use]
    pub const fn joinable(&self) -> bool {
        !self.private && !self.archived && !self.restricted
    }
    #[must_use]
    pub fn from_member(item: &Item, member: &Membership) -> Option<Self> {
        matches!(member.kind.as_str(), "O" | "P").then(|| Self {
            item: item.clone(),
            private: member.kind == "P",
            archived: false,
            restricted: false,
            members: None,
            purpose: member.purpose.clone(),
        })
    }
    fn parse(team: &str, row: &Value, source: Source) -> Result<Option<Self>> {
        let archived = row["delete_at"].as_i64().unwrap_or_default() > 0;
        if archived != (source == Source::Archived) || row["team_id"] != team {
            return Ok(None);
        }
        let private = row["type"] == "P";
        if row["type"] != "O" && (!private || source != Source::Archived) {
            return Ok(None);
        }
        let id = field(row, "id");
        let slug = field(row, "name");
        let name = field(row, "display_name");
        if !safe_id(&id) || slug.trim().is_empty() || name.trim().is_empty() {
            return Err(MALFORMED);
        }
        Ok(Some(Self {
            item: Item { slug, id, name },
            purpose: field(row, "purpose"),
            members: None,
            private,
            archived,
            restricted: restricted(row),
        }))
    }
    #[must_use]
    pub fn matches(&self, term: &str) -> bool {
        term.is_empty()
            || self.item.name.to_lowercase().contains(term)
            || self.item.slug.contains(term)
            || self.purpose.to_lowercase().contains(term)
    }
    /// For local and remote results use the same display-name precedence.
    #[must_use]
    pub fn rank(&self, term: &str) -> u8 {
        let name = self.item.name.to_lowercase();
        if name == term {
            0
        } else if name.starts_with(term) {
            1
        } else if name.contains(term) {
            2
        } else if self.item.slug == term {
            3
        } else if self.item.slug.starts_with(term) {
            4
        } else if self.item.slug.contains(term) {
            5
        } else {
            6
        }
    }
}

#[derive(Clone, Default)]
pub struct Creation {
    pub display: String,
    pub slug: String,
    pub purpose: String,
    pub private: bool,
}
impl Creation {
    #[must_use]
    pub fn address(&self) -> String {
        let slug = self.slug.trim();
        if slug.is_empty() {
            crate::teams::address(&self.display)
        } else {
            slug.into()
        }
    }
    /// # Errors
    /// Field checks mirror the server limits. Availability remains server-owned.
    pub fn validate(&self) -> Result<()> {
        if !(1..=64).contains(&self.display.trim().chars().count())
            || self.display.trim().chars().any(char::is_control)
        {
            return Err("Use a display name of 1–64 characters.");
        }
        let slug = self.address();
        if !(2..=64).contains(&slug.len())
            || !slug
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            || !slug
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
        {
            return Err(
                "Use 2–64 lowercase letters, digits, hyphens or underscores. Start with a letter or digit.",
            );
        }
        if self.purpose.trim().chars().count() > 250 {
            return Err("Keep the purpose within 250 characters.");
        }
        Ok(())
    }
}

impl Session {
    fn batch_counts(&self, rooms: &mut [Channel]) {
        for chunk in rooms.chunks_mut(SIZE) {
            let ids: Vec<_> = chunk.iter().map(|c| &c.item.id).collect();
            // Count permission may be stricter than directory access.
            if let Ok(counts) = response(
                self.request(Method::POST, "channels/stats/member_count")
                    .json(&ids),
            ) {
                for c in chunk {
                    c.members = counts[&c.item.id].as_u64();
                }
            }
        }
    }

    pub(super) fn discover_channels(
        &self,
        team: &str,
        source: Source,
        query: &str,
        page: usize,
    ) -> Result<Batch<Channel>> {
        if !safe_id(team) {
            return Err("Select a team to browse channels.");
        }
        let base = format!("teams/{team}/channels");
        let request = if query.is_empty() {
            let suffix = if source == Source::Archived {
                "/deleted"
            } else {
                ""
            };
            self.get(&format!("{base}{suffix}?page={page}&per_page={SIZE}"))
        } else {
            self.request(Method::POST, &format!("{base}/search"))
                .json(&json!({"term":query}))
        };
        let data = response(request)?;
        let entries = data.as_array().ok_or(MALFORMED)?;
        if query.is_empty() && entries.len() > SIZE {
            return Err(MALFORMED);
        }
        let mut rows = vec![];
        let mut seen = HashSet::new();
        for row in entries {
            if let Some(channel) = Channel::parse(team, row, source)?
                && seen.insert(channel.item.id.clone())
            {
                rows.push(channel);
            }
        }
        if !query.is_empty() {
            rows.sort_by_cached_key(|c| c.rank(query));
        }
        self.batch_counts(&mut rows);
        Ok(Batch {
            rows,
            extent: entries.len(),
        })
    }

    pub(crate) fn join_public(&self, team: &str, id: &str) -> Result<String> {
        if !safe_id(team) || !safe_id(id) {
            return Err(RECHECK);
        }
        let current = response(self.get(&format!("channels/{id}")))?;
        if current["id"] != id
            || !Channel::parse(team, &current, Source::Public)?.is_some_and(|c| c.joinable())
        {
            return Err(RECHECK);
        }
        self.join_channel(id)
    }
    pub(crate) fn join_channel(&self, id: &str) -> Result<String> {
        let result = response(
            self.request(Method::POST, &format!("channels/{id}/members"))
                .json(&json!({"user_id":self.me})),
        )?;
        if result["channel_id"] != id
            || result["user_id"] != self.me
            || result["delete_at"].as_i64().unwrap_or_default() != 0
        {
            return Err("Could not confirm membership. Refresh the channel list.");
        }
        Ok(id.into())
    }
    pub(crate) fn create_room(&self, team: &str, form: &Creation) -> Result<String> {
        form.validate()?;
        if !safe_id(team) {
            return Err("Select a team to create a channel.");
        }
        let address = form.address();
        let kind = if form.private { "P" } else { "O" };
        let row = response(self.request(Method::POST, "channels").json(&json!({
            "team_id":team,"display_name":form.display.trim(),"name":address,
            "purpose":form.purpose.trim(),"type":kind
        })))?;
        let id = field(&row, "id");
        if !safe_id(&id)
            || row["team_id"] != team
            || row["type"] != kind
            || row["name"] != address
            || row["delete_at"].as_i64().unwrap_or_default() != 0
        {
            return Err("Could not confirm the new channel. Refresh before trying again.");
        }
        Ok(id)
    }
}
