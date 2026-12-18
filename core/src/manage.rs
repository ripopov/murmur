//! Ordinary member-facing team and channel controls. All writes address the
//! original scope. A server permission change is authoritative on every request.
mod archived;
mod changes;
pub use archived::ArchiveMembership;
mod invite;
mod selection;
mod targets;
pub use selection::{Pick, Selection};
pub use targets::{Candidates, Target};
pub mod mail;
mod members;
pub use invite::{Invitations, SELECTION_LIMIT};
mod permissions;
use crate::{Result, Session, field, quote::safe_id, response};
pub use changes::Change;
pub use members::{Member, Page, Query};
pub use permissions::Right;
use reqwest::Method;
use serde_json::{Value, json};

#[derive(Clone, PartialEq, Eq)]
pub enum Scope {
    Channel(String),
    Team(String),
}
impl Scope {
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Channel(id) | Self::Team(id) => id,
        }
    }
    #[must_use]
    pub const fn team(&self) -> bool {
        matches!(self, Self::Team(_))
    }
    fn path(&self) -> Result<String> {
        if !safe_id(self.id()) {
            return Err("Invalid team or channel");
        }
        Ok(format!(
            "{}/{}",
            if self.team() { "teams" } else { "channels" },
            self.id()
        ))
    }
}

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Fields {
    pub display: String,
    pub slug: String,
    pub header: String,
    pub purpose: String,
    pub discoverable: bool,
}
impl Fields {
    fn parse(row: &Value, team: bool) -> Self {
        Self {
            display: field(row, "display_name"),
            slug: field(row, "name"),
            header: field(row, "header"),
            purpose: field(row, if team { "description" } else { "purpose" }),
            discoverable: row["allow_open_invite"] == true,
        }
    }
    fn patch(&self, base: &Self, current: &Self, team: bool) -> Result<Value> {
        let mut changes = json!({});
        for (key, next, old, remote) in [
            (
                "display_name",
                &self.display,
                &base.display,
                &current.display,
            ),
            ("name", &self.slug, &base.slug, &current.slug),
            ("header", &self.header, &base.header, &current.header),
            (
                if team { "description" } else { "purpose" },
                &self.purpose,
                &base.purpose,
                &current.purpose,
            ),
        ] {
            if next == old || next == remote || team && matches!(key, "header" | "name") {
                continue;
            }
            if old != remote {
                return Err(CONFLICT);
            }
            if key == "display_name" && next.trim().is_empty() {
                return Err("Enter a display name");
            }
            if key == "name" {
                validate_slug(next)?;
            }
            changes[key] = json!(next);
        }
        if team
            && self.discoverable != base.discoverable
            && self.discoverable != current.discoverable
        {
            changes["allow_open_invite"] = json!(self.discoverable);
        }
        Ok(changes)
    }
}
const CONFLICT: &str = "Someone else changed these details. Reload and review before saving.";
fn validate_slug(slug: &str) -> Result<()> {
    if slug.len() < 2
        || !slug
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
    {
        return Err(
            "Use at least two lowercase letters, digits, hyphens or underscores for the address",
        );
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Outside,
    Guest,
    Member,
    Admin,
}
pub struct Info {
    pub fields: Fields,
    pub team_id: String,
    pub icon_version: i64,
    pub kind: String,
    pub count: Option<u64>,
    pub access: Access,
    pub grouped: bool,
    pub archived: bool,
    pub archive_membership: Option<ArchiveMembership>,
    pub invite: String,
    grants: permissions::Grants,
}
impl Info {
    #[must_use]
    pub fn channel(&self) -> bool {
        matches!(self.kind.as_str(), "O" | "P")
    }
}
#[derive(Clone)]
pub enum Request {
    Inspect,
    Edit {
        base: Box<Fields>,
        fields: Box<Fields>,
    },
    Members(Query),
    Roster {
        group: String,
        team: String,
        page: u32,
    },
    Archives(u32),
    Add(Vec<String>),
    Remove(String),
    Admin(String, bool),
    Leave,
    ArchiveMembership(ArchiveMembership),
    Archive,
    Restore,
    ResetInvite,
    EmailOptions,
    SendEmail(Box<mail::Invitation>),
    Icon(i64, Option<crate::teams::icon::Prepared>),
    Privacy(bool),
    Convert {
        team: String,
        display: String,
        slug: String,
    },
}
pub enum Reply {
    Info(Box<Info>),
    Members(Page),
    Roster(String, Candidates),
    Archives(Vec<crate::Item>, bool),
    Changed,
    NewInvite(String),
    Audience(mail::Audience),
    Delivery(mail::Report),
    Icon(i64),
    Invited(Invitations),
    Left,
    Archived,
    Converted(String),
}

impl Session {
    pub(crate) fn managed_event(
        &self,
        ticket: u64,
        scope: Scope,
        request: &Request,
    ) -> crate::Event {
        let result = self.manage(&scope, request);
        crate::Event::Managed(ticket, scope, result)
    }
    pub(crate) fn count_event(&self, id: String) -> crate::Event {
        let count = self.member_count(&id);
        crate::Event::MemberCount(id, count)
    }
    pub(super) fn inspect(&self, scope: &Scope, path: &str) -> Result<Info> {
        let row = response(self.get(path))?;
        if row["id"] != scope.id() {
            return Err("Unexpected server response");
        }
        let team = scope.team();
        let stats = response(self.get(&format!("{path}/stats"))).unwrap_or_default();
        let request = self.get(&format!("{path}/members/{}", self.me));
        let (membership, absent) = archived::membership(request);
        let joined = membership["user_id"] == self.me
            && membership[if team { "team_id" } else { "channel_id" }]
                .as_str()
                .is_none_or(|id| id == scope.id())
            && membership["delete_at"].as_i64().unwrap_or_default() == 0;
        let mut info = Info {
            icon_version: crate::teams::icon::version(&row),
            fields: Fields::parse(&row, team),
            team_id: field(&row, if team { "id" } else { "team_id" }),
            kind: if team {
                "team".into()
            } else {
                field(&row, "type")
            },
            invite: field(&row, "invite_id"),
            count: stats[if team {
                "active_member_count"
            } else {
                "member_count"
            }]
            .as_u64(),
            access: if !joined {
                Access::Outside
            } else if membership["scheme_guest"] == true {
                Access::Guest
            } else if membership["scheme_admin"] == true {
                Access::Admin
            } else {
                Access::Member
            },
            grouped: row["group_constrained"] == true,
            archive_membership: None,
            archived: row["delete_at"].as_i64().unwrap_or_default() != 0,
            grants: permissions::Grants::default(),
        };
        info.grants = self.grants(&info, &membership);
        info.archive_membership = ArchiveMembership::available(&row, &info, absent);
        Ok(info)
    }
    fn edit_scope(
        &self,
        scope: &Scope,
        path: &str,
        base: &Fields,
        fields: &Fields,
    ) -> Result<Reply> {
        let latest = response(self.get(path))?;
        if latest["id"] != scope.id() || latest["delete_at"].as_i64().unwrap_or_default() != 0 {
            return Err("This team or channel is no longer available");
        }
        let current = Fields::parse(&latest, scope.team());
        let delta = fields.patch(base, &current, scope.team())?;
        if delta != json!({}) {
            response(
                self.request(Method::PUT, &format!("{path}/patch"))
                    .json(&delta),
            )?;
        }
        Ok(Reply::Changed)
    }
    fn archives(&self, scope: &Scope, path: &str, page: u32) -> Result<Reply> {
        let raw = response(self.get(&format!("{path}/channels/deleted?page={page}&per_page=50")))?;
        let rows = raw.as_array().ok_or("Malformed archive list")?;
        let items = rows
            .iter()
            .filter(|v| {
                v["team_id"] == scope.id()
                    && v["delete_at"].as_i64().is_some_and(|t| t > 0)
                    && v["id"].as_str().is_some_and(safe_id)
            })
            .map(|r| crate::Item {
                id: field(r, "id"),
                slug: field(r, "name"),
                name: field(r, "display_name"),
            })
            .collect();
        Ok(Reply::Archives(items, rows.len() == 50))
    }
    pub(super) fn manage(&self, scope: &Scope, request: &Request) -> Result<Reply> {
        let path = scope.path()?;
        match request {
            Request::EmailOptions if scope.team() => {
                return self.mail_audience(scope, &path).map(Reply::Audience);
            }
            Request::SendEmail(invite) if scope.team() => {
                return self
                    .send_invitations(scope, &path, invite)
                    .map(Reply::Delivery);
            }
            Request::Icon(expected, image) if scope.team() => {
                return self
                    .change_team_icon(&path, scope.id(), *expected, image.as_ref())
                    .map(Reply::Icon);
            }
            Request::Inspect => return self.inspect(scope, &path).map(Box::new).map(Reply::Info),
            Request::Edit { base, fields } => return self.edit_scope(scope, &path, base, fields),
            Request::Archives(page) if scope.team() => return self.archives(scope, &path, *page),
            Request::Members(query) => {
                return self
                    .managed_members(scope, &path, query)
                    .map(Reply::Members);
            }
            Request::Roster { group, team, page } => {
                let roster = self.invite_roster(scope, team, group, *page)?;
                return Ok(Reply::Roster(group.clone(), roster));
            }
            Request::Add(users) => return self.invite_people(&path, scope, users),
            Request::Remove(user) if safe_id(user) && *user != self.me => {
                self.verify_member_action(scope, &path, user, None)?;
                response(self.request(Method::DELETE, &format!("{path}/members/{user}")))?;
            }
            Request::Admin(user, on) if safe_id(user) && *user != self.me => {
                let endpoint = format!("{path}/members/{user}");
                self.verify_member_action(scope, &path, user, Some(*on))?;
                response(
                    self.request(Method::PUT, &format!("{endpoint}/schemeRoles"))
                        .json(&json!({"scheme_user":true,"scheme_guest":false,"scheme_admin":on})),
                )?;
            }
            Request::ArchiveMembership(change) => {
                return self.archive_membership(scope, &path, change);
            }
            Request::Leave => {
                response(self.request(Method::DELETE, &format!("{path}/members/{}", self.me)))?;
                return Ok(Reply::Left);
            }
            Request::Archive if !scope.team() => {
                response(self.request(Method::DELETE, &path))?;
                return Ok(Reply::Archived);
            }
            Request::ResetInvite if scope.team() => {
                let row =
                    response(self.request(Method::POST, &format!("{path}/regenerate_invite_id")))?;
                if row["id"] != scope.id()
                    || row["invite_id"].as_str().is_none_or(|id| !safe_id(id))
                {
                    return Err("Check the current invitation link before trying again");
                }
                return Ok(Reply::NewInvite(field(&row, "invite_id")));
            }
            Request::Restore if !scope.team() => {
                response(self.request(Method::POST, &format!("{path}/restore")))?;
            }
            Request::Privacy(private) if !scope.team() => {
                response(
                    self.request(Method::PUT, &format!("{path}/privacy"))
                        .json(&json!({"privacy":if *private{"P"}else{"O"}})),
                )?;
            }
            Request::Convert {
                team,
                display,
                slug,
            } if !scope.team() && safe_id(team) => {
                validate_slug(slug)?;
                if display.trim().is_empty() {
                    return Err("Enter a display name");
                }
                let row=response(self.request(Method::POST,&format!("{path}/convert_to_channel"))
                    .query(&[("team_id",team)]).json(&json!({"channel_id":scope.id(),"team_id":team,"name":slug,"display_name":display})))?;
                let id = field(&row, "id");
                if !safe_id(&id) || row["team_id"] != *team {
                    return Err("Unexpected conversion response");
                }
                return Ok(Reply::Converted(id));
            }
            _ => return Err("Unavailable action for this team or channel"),
        }
        Ok(Reply::Changed)
    }
}
#[cfg(test)]
pub(crate) mod tests;
