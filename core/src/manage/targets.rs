//! Resolve an explicit @group within the invite dialog. Browsing a group does
//! not grant an invitation and must never implicitly add people to a team.
use super::{Query, Scope};
use crate::{
    Feature, Result, Session,
    groups::{Filter, Group},
};
use std::collections::{BTreeMap, BTreeSet};

pub struct Target {
    pub group: Group,
    pub roster: Option<Candidates>,
}
#[derive(Default)]
pub struct Candidates {
    pub page: u32,
    pub more: bool,
    pub users: BTreeMap<String, String>,
    pub existing: usize,
    pub outside: usize,
}
impl Session {
    pub(super) fn invite_groups(
        &self,
        scope: &Scope,
        q: &Query,
    ) -> (Vec<Target>, Option<&'static str>) {
        let term = q.term.trim().trim_start_matches(['@', '＠']);
        if !q.invite || !self.config.enabled(Feature::GroupMentions) || term.is_empty() {
            return (vec![], None);
        }
        let Ok((rows, more)) = self.group_list(Filter::Active, term, q.page) else {
            return (
                vec![],
                Some("Group lookup failed. You can still invite individuals."),
            );
        };
        let mut warning = more.then_some("More groups match. Refine your search to see others.");
        let targets = rows
            .into_iter()
            .map(|group| {
                let mut roster = None;
                if group.name.eq_ignore_ascii_case(term) {
                    match self.invite_roster(scope, &q.team, &group.id, 0) {
                        Ok(batch) => roster = Some(batch),
                        Err(e) => warning = Some(e),
                    }
                }
                Target { group, roster }
            })
            .collect();
        (targets, warning)
    }

    pub(super) fn invite_roster(
        &self,
        scope: &Scope,
        team: &str,
        group: &str,
        page: u32,
    ) -> Result<Candidates> {
        if !self.config.enabled(Feature::GroupMentions) {
            return Err("Groups are disabled");
        }
        let roster = self.group_people(group, "", page)?;
        let mut choices = Candidates {
            page,
            more: roster.more,
            ..Candidates::default()
        };
        let users: BTreeSet<_> = roster
            .rows
            .iter()
            .map(|p| &p.id)
            .filter(|&id| id != &self.me)
            .collect();
        let existing = self.invite_members(scope, &users)?;
        let in_team = if scope.team() {
            None
        } else {
            Some(self.invite_members(&Scope::Team(team.into()), &users)?)
        };
        for person in roster.rows {
            if person.id == self.me || existing.contains(&person.id) {
                choices.existing += 1;
            } else if in_team
                .as_ref()
                .is_some_and(|ids| !ids.contains(&person.id))
            {
                choices.outside += 1;
            } else {
                choices.users.insert(person.id, person.username);
            }
        }
        Ok(choices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Capabilities,
        fixture::{self, Exchange, Test},
        manage::{Reply, Request},
    };
    use serde_json::json;

    const SEARCH: &str =
        "groups?page=0&per_page=40&include_member_count=true&filter_allow_reference=true&q=writers";
    fn lookup() -> Exchange {
        Exchange::new(
            "GET",
            SEARCH,
            json!([
                {"id":"edit","name":"writers","display_name":"Writers","source":"custom","allow_reference":true,"delete_at":0},
                {"id":"other","name":"writers-emea","source":"custom","allow_reference":true,"delete_at":0}
            ]),
        )
    }
    fn query() -> Query {
        Query {
            term: "@writers".into(),
            team: "team".into(),
            invite: true,
            page: 0,
        }
    }
    fn config(s: &mut Session) {
        s.config = Capabilities::parse(&json!({"EnableCustomGroups":true}), "");
    }
    #[test]
    fn exact_match_loads_only_eligible_members_and_honors_the_target_team() -> Test {
        let users=Exchange::new("POST","users/search",json!([])).expect(json!({"not_in_channel_id":"room","team_id":"team","term":"writers","limit":100,"allow_inactive":false}));
        let members = Exchange::new(
            "GET",
            "groups/edit/members?page=0&per_page=40",
            json!({
                "members":[{"id":"reader","username":"me"},{"id":"a","username":"annie"},
                    {"id":"b","username":"blythe"},{"id":"b","username":"duplicate"},
                    {"id":"c","username":"clara"},{"id":"d","username":"deleted","delete_at":2}],
                "total_member_count":41
            }),
        );
        let present = Exchange::new(
            "POST",
            "channels/room/members/ids",
            json!([
                {"channel_id":"room","user_id":"a"},{"channel_id":"other","user_id":"b"}
            ]),
        )
        .expect(json!(["a", "b", "c"]));
        let in_team = Exchange::new(
            "POST",
            "teams/team/members/ids",
            json!([
                {"team_id":"team","user_id":"a"},{"team_id":"team","user_id":"b"},
                {"team_id":"team","user_id":"c","delete_at":4}
            ]),
        )
        .expect(json!(["a", "b", "c"]));
        let next = Exchange::new(
            "GET",
            "groups/edit/members?page=1&per_page=40",
            json!({
                "members":[{"id":"x","username":"xander"}],"total_member_count":41
            }),
        );
        let known = Exchange::new("POST", "teams/team/members/ids", json!([])).expect(json!(["x"]));
        fixture::run(
            vec![users,Exchange::new("POST","users/search",json!([])).expect(json!({"in_channel_id":"room","term":"writers","limit":100,"allow_inactive":false})), lookup(), members, present, in_team, next, known],
            |s| {
                let room = Scope::Channel("room".into());
                let next = Request::Roster {
                    group: "edit".into(),
                    team: "team".into(),
                    page: 1,
                };
                assert!(s.manage(&room, &next).is_err());
                config(s);
                let Reply::Members(found) = s.manage(&room, &Request::Members(query()))? else {
                    return Err("people".into());
                };
                assert_eq!(found.groups.len(), 2);
                assert!(found.warning.is_none() && found.groups[1].roster.is_none());
                let batch = found.groups[0].roster.as_ref().ok_or("no preview")?;
                assert_eq!((batch.existing, batch.outside, batch.more), (2, 1, true));
                assert_eq!(batch.users, BTreeMap::from([("b".into(), "blythe".into())]));
                let Reply::Roster(group, page) = s.manage(&Scope::Team("team".into()), &next)?
                else {
                    return Err("roster".into());
                };
                assert_eq!(group, "edit");
                assert_eq!(page.users["x"], "xander");
                assert!(!page.more);
                Ok(())
            },
        )
    }

    #[test]
    fn failed_directory_or_membership_does_not_clear_other_invite_options() -> Test {
        fixture::run(
            vec![
                Exchange::new("GET", SEARCH, json!({})).status(403),
                lookup(),
                Exchange::new("GET", "groups/edit/members?page=0&per_page=40", json!({}))
                    .status(503),
                Exchange::new(
                    "GET",
                    "groups/edit/members?page=4&per_page=40",
                    json!({"members":[],"total_member_count":0}),
                ),
            ],
            |s| {
                config(s);
                let room = Scope::Channel("room".into());
                let (rows, error) = s.invite_groups(&room, &query());
                assert!(rows.is_empty() && error.is_some());
                let (rows, error) = s.invite_groups(&room, &query());
                assert!(rows[0].roster.is_none() && error.is_some());
                assert!(s.invite_roster(&room, "team", "edit", 4)?.users.is_empty());
                Ok(())
            },
        )
    }
}
