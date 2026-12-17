use super::{
    Details, Feature, Filter, Group, Page, People, Profile, Result, Rights, Session, checked, path,
    safe_id,
};
use crate::response;
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashSet;

const PAGE: usize = 40;
const SEARCH: usize = 100;
const INVALID: &str = "Could not read the group directory";

fn people(rows: &[Value], more: bool, search: bool) -> People {
    let mut ids = HashSet::new();
    People {
        rows: rows
            .iter()
            .take(SEARCH)
            .map(Profile::parse)
            .filter(|p| {
                p.active && safe_id(&p.id) && !p.username.is_empty() && ids.insert(p.id.clone())
            })
            .collect(),
        more,
        truncated: search && rows.len() >= SEARCH,
    }
}

impl Session {
    pub(crate) fn group_list(
        &self,
        filter: Filter,
        term: &str,
        page: u32,
    ) -> Result<(Vec<Group>, bool)> {
        if !self.config.enabled(Feature::GroupMentions) {
            return Err("Groups are disabled");
        }
        let mut req = self
            .get("groups")
            .query(&[("page", page.to_string()), ("per_page", PAGE.to_string())])
            .query(&[
                ("include_member_count", "true"),
                ("filter_allow_reference", "true"),
            ]);
        let term = term.trim().trim_start_matches(['@', '＠']);
        if !term.is_empty() {
            req = req.query(&[("q", term)]);
        }
        match filter {
            Filter::Active => {}
            Filter::Archived => req = req.query(&[("filter_archived", "true")]),
            Filter::Mine => req = req.query(&[("filter_has_member", &self.me)]),
        }
        let raw = response(req)?;
        let rows = raw
            .as_array()
            .or_else(|| raw["groups"].as_array())
            .ok_or(INVALID)?;
        let mut ids = HashSet::new();
        let groups = rows
            .iter()
            .take(PAGE)
            .filter_map(Group::parse)
            .filter(|g| {
                g.archived == (filter == Filter::Archived)
                    && (g.references || (g.archived && g.custom()))
                    && self.config.enabled(if g.custom() {
                        Feature::CustomGroups
                    } else {
                        Feature::DirectoryGroups
                    })
                    && ids.insert(g.id.clone())
            })
            .collect();
        Ok((groups, rows.len() >= PAGE))
    }
    pub(super) fn browse_groups(&self, filter: Filter, term: &str, page: u32) -> Result<Page> {
        let (rows, more) = self.group_list(filter, term, page)?;
        Ok(Page {
            rows,
            more,
            rights: Rights::load(self),
        })
    }
    pub(super) fn inspect_group(&self, id: &str) -> Result<Details> {
        let data = response(self.get(&path(id)?).query(&[
            ("include_member_count", "true"),
            ("include_member_ids", "true"),
        ]))?;
        let group = checked(&data, id)?;
        let joined = data["member_ids"]
            .as_array()
            .map(|ids| ids.iter().any(|id| id == &self.me))
            .or_else(|| (group.count == Some(0)).then_some(false));
        let rights = if group.custom() {
            Rights::load(self)
        } else {
            Rights::default()
        };
        Ok(Details {
            group,
            rights,
            joined,
        })
    }
    pub(crate) fn group_people(&self, id: &str, term: &str, page: u32) -> Result<People> {
        let base = path(id)?;
        let term = term.trim().trim_start_matches('@');
        if !term.is_empty() {
            return self.search_group_people(json!({"in_group_id":id}), term);
        }
        let raw = response(self.get(&format!("{base}/members?page={page}&per_page={PAGE}")))?;
        let rows = if raw["members"].is_null() && raw["total_member_count"] == 0 {
            &[][..]
        } else {
            raw["members"].as_array().ok_or(INVALID)?.as_slice()
        };
        let end = u64::from(page) * PAGE as u64 + rows.len() as u64;
        let more = !rows.is_empty()
            && raw["total_member_count"]
                .as_u64()
                .map_or_else(|| rows.len() >= PAGE, |count| end < count);
        Ok(people(rows, more, false))
    }
    pub(super) fn other_people(&self, id: Option<&str>, term: &str) -> Result<People> {
        let mut filter = json!({});
        if let Some(id) = id {
            path(id)?;
            filter["not_in_group_id"] = json!(id);
        }
        let term = term.trim().trim_start_matches('@');
        if term.is_empty() {
            return Ok(People::default());
        }
        self.search_group_people(filter, term)
    }
    fn search_group_people(&self, mut body: Value, term: &str) -> Result<People> {
        body["term"] = json!(term);
        body["limit"] = json!(SEARCH);
        body["allow_inactive"] = json!(false);
        let raw = response(self.request(Method::POST, "users/search").json(&body))?;
        Ok(people(raw.as_array().ok_or(INVALID)?, false, true))
    }
}
