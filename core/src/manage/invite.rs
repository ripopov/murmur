//! Membership writes are per person on both endpoints. A user-initiated retry
//! checks the roster first, including ambiguous results from a lost connection.
use super::{Reply, Right, Scope};
use crate::{Result, Session, field, quote::safe_id, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const SELECTION_LIMIT: usize = 32;

#[derive(Default)]
pub struct Invitations {
    pub added: u64,
    pub existing: u64,
    pub failed: BTreeMap<String, &'static str>,
}

fn in_scope(row: &Value, scope: &Scope) -> bool {
    row[if scope.team() {
        "team_id"
    } else {
        "channel_id"
    }] == scope.id()
        && row["delete_at"].as_i64().unwrap_or_default() == 0
}

impl Session {
    pub(super) fn invite_members(
        &self,
        scope: &Scope,
        users: &BTreeSet<&String>,
    ) -> Result<BTreeSet<String>> {
        let path = scope.path()?;
        if users.is_empty() {
            return Ok(BTreeSet::new());
        }
        let data = response(
            self.request(Method::POST, &format!("{path}/members/ids"))
                .json(&users),
        )?;
        Ok(data
            .as_array()
            .ok_or("Malformed membership check")?
            .iter()
            .filter(|m| in_scope(m, scope))
            .map(|m| field(m, "user_id"))
            .collect())
    }
    fn add_person(&self, path: &str, scope: &Scope, user: &str) -> Result<()> {
        let mut body = json!({"user_id":user});
        if scope.team() {
            body["team_id"] = json!(scope.id());
        }
        let row = response(
            self.request(Method::POST, &format!("{path}/members"))
                .json(&body),
        )?;
        if !in_scope(&row, scope) || row["user_id"] != user {
            return Err("The server did not confirm this membership");
        }
        Ok(())
    }
    pub(super) fn invite_people(&self, path: &str, scope: &Scope, ids: &[String]) -> Result<Reply> {
        if ids.is_empty()
            || ids.len() > SELECTION_LIMIT
            || ids.iter().any(|id| !safe_id(id) || id == &self.me)
        {
            return Err("Select between one and 32 other people");
        }
        let info = self.inspect(scope, path)?;
        if !info.allows(Right::Add) {
            return Err("Could not verify invitation permissions. Reload to review access.");
        }
        let users: BTreeSet<_> = ids.iter().collect();
        let already = self.invite_members(scope, &users)?;
        let mut result = Invitations::default();
        let mut stopped = None;
        for id in users {
            if already.contains(id) {
                result.existing += 1;
            } else if let Some(reason) = stopped {
                result.failed.insert(id.clone(), reason);
            } else if let Err(e) = self.add_person(path, scope, id) {
                result.failed.insert(id.clone(), e);
                if matches!(e, "Cannot reach server" | "Rate limited. Try again later.") {
                    stopped = Some("Not attempted. Check the connection and try again later.");
                }
            } else {
                result.added += 1;
            }
        }
        Ok(Reply::Invited(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixture::{self, Exchange, Test},
        manage::Request,
    };

    fn info(grants: &Value) -> Vec<Exchange> {
        vec![
            Exchange::new("GET", "teams/t", json!({"id":"t"})),
            Exchange::new("GET", "teams/t/stats", json!({})),
            Exchange::new(
                "GET",
                "teams/t/members/reader",
                json!({"user_id":"reader","team_id":"t","roles":"team"}),
            ),
            Exchange::new("GET", "users/me", json!({"id":"reader","roles":"user"})),
            Exchange::new(
                "POST",
                "roles/names",
                json!([{"name":"user","permissions":[]},{"name":"team","permissions":grants}]),
            ),
        ]
    }
    #[test]
    fn ambiguous_membership_is_rechecked_before_retry_and_permissions_are_reloaded() -> Test {
        let path = "teams/t/members";
        let record = |user: &str| json!({"team_id":"t","user_id":user});
        let mut script = info(&json!(["add_user_to_team"]));
        script.extend([
            Exchange::new("POST", "teams/t/members/ids", json!([record("a")]))
                .expect(json!(["a", "b", "c", "d", "e", "f"])),
            Exchange::new("POST", path, record("b")).expect(record("b")),
            Exchange::new("POST", path, record("someone_else")).expect(record("c")),
            Exchange::new("POST", path, json!({}))
                .expect(record("d"))
                .status(403),
            Exchange::new("POST", path, json!({}))
                .expect(record("e"))
                .status(429),
        ]);
        script.extend(info(&json!([])));
        script.extend(info(&json!(["add_user_to_team"])));
        script.extend([
            Exchange::new("POST", "teams/t/members/ids", json!([record("c")]))
                .expect(json!(["c", "d", "e", "f"])),
            Exchange::new("POST", path, record("d")).expect(record("d")),
            Exchange::new("POST", path, record("e")).expect(record("e")),
            Exchange::new("POST", path, record("f")).expect(record("f")),
        ]);
        fixture::run(script, |s| {
            let run = |ids| s.manage(&Scope::Team("t".into()), &Request::Add(ids));
            assert!(run(vec![s.me.clone()]).is_err());
            assert!(run(vec![]).is_err());
            assert!(run(vec!["user".into(); SELECTION_LIMIT + 1]).is_err());
            let Reply::Invited(first) = run("f e d c b a a"
                .split_whitespace()
                .map(str::to_owned)
                .collect())?
            else {
                return Err("first".into());
            };
            assert_eq!(first.added, 1);
            assert_eq!(first.existing, 1);
            assert_eq!(first.failed.len(), 4);
            let retry: Vec<_> = first.failed.into_keys().collect();
            assert!(run(retry.clone()).is_err());
            let Reply::Invited(finish) = run(retry)? else {
                return Err("retry".into());
            };
            assert_eq!(finish.existing, 1);
            assert_eq!(finish.added, 3);
            assert!(finish.failed.is_empty());
            Ok(())
        })
    }
}
