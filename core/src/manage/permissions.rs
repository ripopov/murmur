//! Resolve the effective grants in the current team or channel. Scheme flags
//! describe a member's badge. A role assignment alone never grants a right.
use super::{Access, Info};
use crate::{Session, field, quote::safe_id, response};
use reqwest::Method;
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};

#[derive(Clone, Copy)]
pub enum Right {
    Edit,
    Add,
    Remove,
    Roles,
    Privacy,
    Archive,
    Restore,
    Share,
    ResetInvite,
    Guest,
}

#[derive(Default)]
pub(super) struct Grants(Option<HashSet<String>>);
pub(super) fn role_map(
    roles: &BTreeSet<String>,
    result: &Value,
) -> Option<std::collections::HashMap<String, HashSet<String>>> {
    let mut missing = roles.clone();
    let mut map = std::collections::HashMap::new();
    for row in result.as_array()? {
        let name = row["name"].as_str()?;
        if !missing.remove(name) || row["delete_at"].as_i64().unwrap_or_default() != 0 {
            return None;
        }
        let mut grants = HashSet::new();
        for p in row["permissions"].as_array()? {
            grants.insert(p.as_str()?.to_owned());
        }
        map.insert(name.to_owned(), grants);
    }
    missing.is_empty().then_some(map)
}

impl Grants {
    fn resolve(roles: &BTreeSet<String>, result: &Value) -> Option<HashSet<String>> {
        Some(role_map(roles, result)?.into_values().flatten().collect())
    }
    pub(super) fn has(&self, permission: &str) -> bool {
        self.0.as_ref().is_some_and(|p| p.contains(permission))
    }
}
impl Session {
    fn permissions(&self, info: &Info, membership: &Value) -> Option<HashSet<String>> {
        self.scope_permissions(
            info.channel().then_some(info.team_id.as_str()),
            (info.access != Access::Outside).then_some(membership),
        )
    }
    pub(crate) fn scope_permissions(
        &self,
        parent_team: Option<&str>,
        membership: Option<&Value>,
    ) -> Option<HashSet<String>> {
        let mut roles = BTreeSet::<String>::new();
        let mut extend = |row: &Value| {
            let names = field(row, "roles");
            if names.trim().is_empty() {
                return None;
            }
            roles.extend(names.split_ascii_whitespace().map(str::to_owned));
            Some(())
        };
        let user = response(self.get("users/me")).ok()?;
        if user["id"] != self.me {
            return None;
        }
        extend(&user)?;
        if let Some(team_id) = parent_team {
            if !safe_id(team_id) {
                return None;
            }
            let team = response(self.get(&format!("teams/{team_id}/members/{}", self.me))).ok()?;
            if team["team_id"] != team_id
                || team["user_id"] != self.me
                || team["delete_at"].as_i64().unwrap_or_default() != 0
            {
                return None;
            }
            extend(&team)?;
        }
        if let Some(membership) = membership {
            extend(membership)?;
        }
        let rows = response(self.request(Method::POST, "roles/names").json(&roles)).ok()?;
        Grants::resolve(&roles, &rows)
    }
    pub(super) fn grants(&self, info: &Info, membership: &Value) -> Grants {
        let direct = matches!(info.kind.as_str(), "G" | "D")
            && info.access != Access::Outside
            && membership["roles"].as_str().is_some();
        if info.kind == "team" || info.channel() || direct {
            Grants(self.permissions(info, membership))
        } else {
            Grants(Some(HashSet::new()))
        }
    }
}
impl Info {
    pub(crate) fn permitted(&self, name: &str) -> bool {
        !self.archived && self.access != Access::Outside && self.grants.has(name)
    }
    #[must_use]
    pub fn bookmark_rights(&self) -> crate::bookmarks::Rights {
        use crate::bookmarks::{Action, Rights};
        if self.archived || matches!(self.access, Access::Outside | Access::Guest) {
            return Rights::default();
        }
        let kind = match self.kind.as_str() {
            "D" | "G" => return Rights::from(Action::ALL),
            "O" => "public",
            "P" => "private",
            _ => return Rights::default(),
        };
        Action::ALL
            .into_iter()
            .filter(|a| {
                self.grants
                    .has(&format!("{}_bookmark_{kind}_channel", a.name()))
            })
            .collect()
    }
    #[must_use]
    pub const fn permissions_loaded(&self) -> bool {
        self.grants.0.is_some()
    }
    #[must_use]
    pub fn allows(&self, action: Right) -> bool {
        let has = |p| self.grants.has(p);
        if self.archived {
            return matches!(action, Right::Restore)
                && self.channel()
                && (has("manage_team") || has("sysconsole_write_user_management_channels"));
        }
        if matches!(self.access, Access::Outside | Access::Guest) {
            return false;
        }
        if self.kind == "team" {
            return match action {
                Right::Edit => has("manage_team"),
                Right::Add => !self.grouped && has("add_user_to_team"),
                Right::Remove => !self.grouped && has("remove_user_from_team"),
                Right::Roles => !self.grouped && has("manage_team_roles"),
                Right::Share => !self.grouped && has("invite_user"),
                Right::Guest => !self.grouped && has("invite_guest"),
                Right::ResetInvite => !self.grouped && has("manage_team") && has("invite_user"),
                _ => false,
            };
        }
        if !self.channel() {
            return false;
        }
        let public = self.kind == "O";
        let members = !self.grouped
            && has(if public {
                "manage_public_channel_members"
            } else {
                "manage_private_channel_members"
            });
        match action {
            Right::Add | Right::Remove => members,
            Right::Roles => members && has("manage_channel_roles"),
            Right::Edit => has(if public {
                "manage_public_channel_properties"
            } else {
                "manage_private_channel_properties"
            }),
            Right::Privacy => {
                !self.grouped
                    && has(if public {
                        "convert_public_channel_to_private"
                    } else {
                        "convert_private_channel_to_public"
                    })
            }
            Right::Archive => has(if public {
                "delete_public_channel"
            } else {
                "delete_private_channel"
            }),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, Exchange, Test};
    use serde_json::json;
    #[test]
    fn only_the_requested_roles_may_contribute_permissions() {
        let roles = BTreeSet::from(["owner".into()]);
        let row = json!({"name":"owner","permissions":["manage_team"]});
        let bad = json!({"name":"another","permissions":["invite_user"]});
        for response in [
            json!([]),
            json!([row, row]),
            json!([row, bad]),
            json!([{"name":"owner","permissions":[true]}]),
        ] {
            assert!(Grants::resolve(&roles, &response).is_none());
        }
    }
    fn channel() -> Info {
        Info {
            fields: super::super::Fields::default(),
            team_id: "t".into(),
            icon_version: 0,
            kind: "P".into(),
            count: None,
            access: Access::Member,
            grouped: false,
            archived: false,
            archive_membership: None,
            invite: String::new(),
            grants: Grants::default(),
        }
    }
    #[test]
    fn bookmarks_require_specific_grants_and_active_membership() {
        use crate::bookmarks::{Action, Rights};
        let mut info = channel();
        assert!(info.bookmark_rights().is_empty());
        info.grants = Grants(Some(HashSet::from([
            "add_bookmark_public_channel".into(),
            "order_bookmark_private_channel".into(),
        ])));
        assert!(info.bookmark_rights() == Rights::from([Action::Order]));
        info.kind = "O".into();
        assert!(info.bookmark_rights() == Rights::from([Action::Add]));
        info.archived = true;
        assert!(info.bookmark_rights().is_empty());
        info.archived = false;
        info.kind = "D".into();
        assert_eq!(info.bookmark_rights().len(), 4);
        info.access = Access::Guest;
        assert!(info.bookmark_rights().is_empty());
    }
    #[test]
    fn fail_closed_when_any_identity_or_scope_is_missing() -> Test {
        let user = || Exchange::new("GET", "users/me", json!({"id":"reader","roles":"user"}));
        let script = vec![
            Exchange::new(
                "GET",
                "users/me",
                json!({"id":"someone_else","roles":"system_admin"}),
            ),
            Exchange::new("GET", "users/me", json!({"id":"reader"})),
            user(),
            Exchange::new(
                "GET",
                "teams/t/members/reader",
                json!({"user_id":"reader","team_id":"wrong","roles":"team_admin"}),
            ),
            user(),
        ];
        fixture::run(script, |s| {
            let mut info = channel();
            for _ in 0..3 {
                assert!(s.permissions(&info, &Value::Null).is_none());
            }
            info.team_id.clear();
            assert!(s.permissions(&info, &Value::Null).is_none());
            Ok(())
        })
    }

    #[test]
    fn permissions_follow_the_channel_type_and_all_assigned_roles() -> Test {
        let script=vec![
            Exchange::new("GET","users/me",json!({"id":"reader","roles":"system_user shared"})),
            Exchange::new("GET","teams/t/members/reader",json!({"user_id":"reader","team_id":"t","roles":"team shared"})),
            Exchange::new("POST","roles/names",json!([
                {"name":"system_user","permissions":["manage_private_channel_members"]},
                {"name":"shared","permissions":[]},
                {"name":"team","permissions":["manage_channel_roles","manage_team"]},
                {"name":"channel","permissions":["manage_public_channel_properties","delete_public_channel"]}
            ])).expect(json!(["channel","shared","system_user","team"])),
        ];
        fixture::run(script, |s| {
            let mut info = channel();
            assert!(!info.permissions_loaded());
            info.grants = s.grants(&info, &json!({"roles":"channel shared"}));
            assert!(
                info.allows(Right::Roles) && info.allows(Right::Add) && info.allows(Right::Remove)
            );
            assert!(!info.allows(Right::Edit));
            assert!(
                !info.allows(Right::Archive)
                    && !info.allows(Right::Privacy)
                    && !info.allows(Right::Share)
            );
            info.grouped = true;
            assert!(!info.allows(Right::Add));
            info.grouped = false;
            info.kind = "O".into();
            info.access = Access::Admin;
            assert!(info.allows(Right::Edit) && info.allows(Right::Archive));
            assert!(!info.allows(Right::Roles) && !info.allows(Right::Privacy));
            info.archived = true;
            assert!(info.allows(Right::Restore) && !info.allows(Right::Archive));
            info.archived = false;
            info.kind = "G".into();
            assert!(!info.allows(Right::Add) && s.grants(&info, &Value::Null).0.is_some());
            info.kind = "team".into();
            assert!(info.allows(Right::Edit));
            for action in [
                Right::Roles,
                Right::Share,
                Right::Guest,
                Right::ResetInvite,
                Right::Add,
                Right::Remove,
                Right::Restore,
            ] {
                assert!(!info.allows(action));
            }
            info.access = Access::Guest;
            assert!(!info.allows(Right::Edit));
            Ok(())
        })
    }
}
