//! Server-owned sidebar categories. Re-read before an edit to preserve changes from other clients.
use crate::{Event, Item, Memberships, Result, Session, response};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const MISSING: &str = "Category changed. Reload the sidebar and try again.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum Sort {
    #[default]
    #[serde(rename = "")]
    Default,
    #[serde(rename = "manual")]
    Manual,
    #[serde(rename = "recent")]
    Recent,
    #[serde(rename = "alpha")]
    Alphabetical,
}

#[derive(Default, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Category {
    pub id: String,
    #[serde(rename = "display_name")]
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub sorting: Sort,
    pub muted: bool,
    pub collapsed: bool,
    #[serde(rename = "channel_ids", deserialize_with = "channel_ids")]
    pub channels: Vec<String>,
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
}
fn channel_ids<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    Option::<Vec<_>>::deserialize(d).map(Option::unwrap_or_default)
}

#[derive(Clone, PartialEq, Eq)]
pub enum Organize {
    Create(String),
    Delete(String),
    Rename(String, String),
    Sort(String, Sort),
    Collapse(String, bool),
    Mute(String, bool),
    Shift(String, bool),
    ShiftChannel(String, String, bool),
    Move(String, String),
    Refresh,
}

pub struct Section<'a> {
    pub group: &'a Category,
    pub rows: Vec<&'a Item>,
}

impl Category {
    #[must_use]
    pub fn fallback() -> Vec<Self> {
        [
            ("Channels", "channels", Sort::Alphabetical),
            ("Direct messages", "direct_messages", Sort::Recent),
        ]
        .into_iter()
        .map(|(name, kind, sorting)| Self {
            name: name.into(),
            kind: kind.into(),
            sorting,
            ..Self::default()
        })
        .collect()
    }
    pub fn refresh(previous: &[Self], groups: &[Self], members: &mut Memberships) {
        for g in groups {
            let old = previous.iter().find(|p| p.id == g.id);
            let toggled = old.is_some_and(|o| o.muted != g.muted);
            for id in &g.channels {
                if let Some(m) = members.get_mut(id)
                    && (toggled || g.muted && m.category != g.id)
                {
                    m.muted = g.muted;
                }
            }
        }
        Self::apply(groups, members);
    }
    pub fn apply(groups: &[Self], members: &mut Memberships) {
        for m in members.values_mut() {
            m.category.clear();
            m.favorite = false;
        }
        for group in groups {
            for id in &group.channels {
                if let Some(m) = members.get_mut(id) {
                    m.favorite = group.kind == "favorites";
                    m.category.clone_from(&group.id);
                }
            }
        }
    }
    #[must_use]
    pub fn sections<'a>(
        groups: &'a [Self],
        rows: &'a [Item],
        members: &Memberships,
        query: &str,
        unread: bool,
        current: &str,
    ) -> Vec<Section<'a>> {
        Self::with_people(groups, rows, members, query, unread, current, None)
    }
    #[must_use]
    pub fn with_people<'a>(
        groups: &'a [Self],
        rows: &'a [Item],
        members: &Memberships,
        query: &str,
        unread: bool,
        current: &str,
        people: Option<&crate::People>,
    ) -> Vec<Section<'a>> {
        let term = query.trim().trim_start_matches(['#', '@']).to_lowercase();
        let mut sections = Self::arranged(groups, rows, members, |group, row, m| {
            let active = m.attention();
            (!m.suppressed || !term.is_empty() || active)
                && (!unread || active)
                && (!group.collapsed || active || !term.is_empty() || row.id == current)
                && (term.is_empty()
                    || row.name.to_lowercase().contains(&term)
                    || (!m.direct() && m.slug.contains(&term))
                    || people
                        .and_then(|all| all.get(&m.peer))
                        .is_some_and(|p| p.matches(&term)))
        });
        if !term.is_empty() {
            for section in &mut sections {
                section
                    .rows
                    .sort_by_cached_key(|row| !members[&row.id].exact_person(row, &term, people));
            }
        }
        sections
    }

    pub(crate) fn arranged<'a>(
        groups: &'a [Self],
        rows: &'a [Item],
        members: &Memberships,
        keep: impl Fn(&Self, &Item, &crate::Membership) -> bool,
    ) -> Vec<Section<'a>> {
        let mut assignments = HashMap::new();
        let mut direct = None;
        let mut standard = None;
        let mut sections: Vec<_> = groups
            .iter()
            .enumerate()
            .map(|(index, group)| {
                match group.kind.as_str() {
                    "direct_messages" => direct = Some(index),
                    "channels" => standard = Some(index),
                    _ => {}
                }
                for (position, id) in group.channels.iter().enumerate() {
                    assignments.entry(id).or_insert((index, position));
                }
                Section {
                    group,
                    rows: vec![],
                }
            })
            .collect();
        for row in rows {
            let Some(m) = members.get(&row.id) else {
                continue;
            };
            let index = assignments
                .get(&row.id)
                .map(|p| p.0)
                .or_else(|| if m.direct() { direct } else { standard });
            let Some(section) = index.and_then(|i| sections.get_mut(i)) else {
                continue;
            };
            if keep(section.group, row, m) {
                section.rows.push(row);
            }
        }
        for section in &mut sections {
            match section.group.sorting {
                Sort::Default if section.group.kind == "direct_messages" => section
                    .rows
                    .sort_by_key(|r| std::cmp::Reverse(members[&r.id].last_post)),
                Sort::Recent => section
                    .rows
                    .sort_by_key(|r| std::cmp::Reverse(members[&r.id].last_post)),
                Sort::Alphabetical => section.rows.sort_by_cached_key(|r| r.name.to_lowercase()),
                _ => section
                    .rows
                    .sort_by_key(|r| assignments.get(&r.id).map_or(usize::MAX, |p| p.1)),
            }
        }
        sections
    }
}
fn valid_name(value: &str) -> Result<&str> {
    let s = value.trim();
    if s.is_empty() || value.encode_utf16().count() > 22 {
        return Err("Use a category name with 1 to 22 characters");
    }
    Ok(s)
}
fn shift<T>(rows: &mut [T], index: usize, up: bool) {
    let target = if up {
        index.saturating_sub(1)
    } else {
        (index + 1).min(rows.len() - 1)
    };
    rows.swap(index, target);
}
fn parse(mut v: Value) -> Result<Vec<Category>> {
    let mut groups: Vec<Category> =
        serde_json::from_value(v["categories"].take()).map_err(|_| MISSING)?;
    let positions: HashMap<_, _> = v["order"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, id)| Some((id.as_str()?, i)))
        .collect();
    groups.sort_by_key(|g| positions.get(g.id.as_str()).copied().unwrap_or(usize::MAX));
    let mut known = HashSet::new();
    if groups.iter().any(|g| {
        g.id.is_empty()
            || !known.insert(&g.id)
            || !g
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    }) {
        return Err(MISSING);
    }
    Ok(groups)
}
fn path(team: &str) -> String {
    format!("users/me/teams/{team}/channels/categories")
}
impl Session {
    pub(super) fn categories(&self, team: &str) -> Result<Vec<Category>> {
        parse(response(self.get(&path(team)))?)
    }
    pub(super) fn favorite(
        &self,
        team: &str,
        channel: &str,
        enable: bool,
        direct: bool,
    ) -> Result<()> {
        let kind = if enable {
            "favorites"
        } else if direct {
            "direct_messages"
        } else {
            "channels"
        };
        let groups = self.categories(team)?;
        let target = groups
            .iter()
            .find(|g| g.kind == kind)
            .ok_or(MISSING)?
            .id
            .clone();
        self.move_channel(team, groups, channel, &target)
    }
    fn move_channel(
        &self,
        team: &str,
        mut groups: Vec<Category>,
        channel: &str,
        dest: &str,
    ) -> Result<()> {
        if !groups.iter().any(|g| g.id == dest && g.kind != "managed") {
            return Err(MISSING);
        }
        for g in &mut groups {
            if g.kind == "managed" {
                continue;
            }
            g.channels.retain(|id| id != channel);
            if g.id == dest {
                g.channels.push(channel.into());
            }
        }
        response(self.request(Method::PUT, &path(team)).json(&groups))?;
        Ok(())
    }
    pub(super) fn organize(&self, team: String, action: &Organize) -> Result<Event> {
        let url = path(&team);
        let mut groups = self.categories(&team)?;
        let find = |id: &str| groups.iter().position(|g| g.id == id).ok_or(MISSING);
        match action {
            Organize::Refresh => return Ok(Event::Categories(team, groups)),
            Organize::Create(name) => {
                response(self.request(Method::POST,&url).json(&json!({"type":"custom","team_id":team,"user_id":self.me,"display_name":valid_name(name)?,"channel_ids":[]})))?;
            }
            Organize::Delete(id) => {
                let group = &groups[find(id)?];
                if group.kind != "custom" {
                    return Err("Only custom categories can be deleted");
                }
                response(self.request(Method::DELETE, &format!("{url}/{id}")))?;
            }
            Organize::Move(channel, dest) => self.move_channel(&team, groups, channel, dest)?,
            Organize::Shift(id, up) => {
                let index = find(id)?;
                shift(&mut groups, index, *up);
                let ids: Vec<_> = groups.iter().map(|g| &g.id).collect();
                response(
                    self.request(Method::PUT, &format!("{url}/order"))
                        .json(&ids),
                )?;
            }
            Organize::Sort(id, _)
            | Organize::Mute(id, _)
            | Organize::ShiftChannel(id, ..)
            | Organize::Rename(id, _)
            | Organize::Collapse(id, _) => {
                let index = find(id)?;
                let group = &mut groups[index];
                match *action {
                    Organize::Sort(_, v) => group.sorting = v,
                    Organize::Mute(_, v) => group.muted = v,
                    Organize::Collapse(_, v) => group.collapsed = v,
                    Organize::ShiftChannel(_, ref channel, up) => {
                        let pos = group
                            .channels
                            .iter()
                            .position(|c| c == channel)
                            .ok_or(MISSING)?;
                        shift(&mut group.channels, pos, up);
                        group.sorting = Sort::Manual;
                    }
                    Organize::Rename(_, ref value) if group.kind == "custom" => {
                        group.name = valid_name(value)?.into();
                    }
                    _ => return Err("Only custom categories can be renamed"),
                }
                response(
                    self.request(Method::PUT, &format!("{url}/{id}"))
                        .json(group),
                )?;
            }
        }
        let updated = self.categories(&team)?;
        Ok(Event::Categories(team, updated))
    }
}
#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{Command, Membership};

    #[test]
    fn exact_user_search_precedes_newer_group_in_the_same_section() {
        let rows: Vec<_> = [("dm", "@alex"), ("group", "alex, cam, jo")]
            .into_iter()
            .map(|(id, name)| Item {
                id: id.into(),
                slug: id.into(),
                name: name.into(),
            })
            .collect();
        let members = [("dm", "D", 1), ("group", "G", 2)]
            .into_iter()
            .map(|(id, kind, last_post)| {
                (
                    id.to_owned(),
                    Membership {
                        kind: kind.into(),
                        last_post,
                        ..Membership::default()
                    },
                )
            })
            .collect();
        for (term, first) in [
            ("", "group"),
            ("ale", "group"),
            ("@ALEX", "dm"),
            ("alex", "dm"),
        ] {
            let groups = Category::fallback();
            let sections = Category::sections(&groups, &rows, &members, term, false, "");
            assert_eq!(
                sections
                    .iter()
                    .flat_map(|s| &s.rows)
                    .next()
                    .map(|v| v.id.as_str()),
                Some(first)
            );
        }
    }

    #[test]
    fn filter_and_sort() -> Result<()> {
        let mut categories = parse(json!({"categories":[
            {"id":"a","type":"channels","sorting":"manual","channel_ids":["b","a"]},
            {"id":"b","type":"direct_messages","channel_ids":null}
        ],"order":["b","a"]}))?;
        let rows: Vec<_> = ["a", "b", "c", "d"]
            .into_iter()
            .map(|id| Item {
                slug: id.into(),
                id: id.into(),
                name: id.into(),
            })
            .collect();
        let mut members: Memberships = rows
            .iter()
            .map(|r| {
                (
                    r.id.clone(),
                    Membership {
                        kind: if r.id == "c" { "D".into() } else { "O".into() },
                        last_post: i64::from(r.id == "d"),
                        muted: r.id == "a",
                        unread: u64::from(r.id == "a" || r.id == "b"),
                        ..Membership::default()
                    },
                )
            })
            .collect();
        Category::apply(&categories, &mut members);
        let list = |groups: &[Category], q: &str, unread: bool| {
            Category::sections(groups, &rows, &members, q, unread, "a")
                .into_iter()
                .flat_map(|s| s.rows)
                .map(|r| r.name.as_str())
                .collect::<String>()
        };
        assert_eq!(list(&categories, "", false), "cbad");
        assert_eq!(list(&categories, "", true), "b");
        assert_eq!(list(&categories, "@c", false), "c");
        categories[1].collapsed = true;
        assert_eq!(list(&categories, "", false), "cba");
        assert_eq!(list(&categories, "#D", false), "d");
        categories[1].collapsed = false;
        categories[1].sorting = Sort::Recent;
        assert_eq!(list(&categories, "", false), "cdab");
        assert_eq!(list(&Category::fallback(), "", false), "abdc");
        assert!(parse(json!({"categories":[{"id":"../x"}]})).is_err());
        assert!(valid_name("  ").is_err());
        assert!(valid_name("abcdefghijklmnopqrstuv").is_ok());
        assert!(valid_name("abcdefghijklmnopqrstuvwxyz").is_err());
        assert!(valid_name(&"🌱".repeat(12)).is_err());
        let before = categories.clone();
        categories[1].muted = true;
        Category::refresh(&before, &categories, &mut members);
        assert!(members["b"].muted);
        Category::refresh(&categories, &before, &mut members);
        assert!(!members["b"].muted);
        Ok(())
    }
    pub fn exercise(s: &Session, team: &str, channel: &str, peer: &str) -> Result<()> {
        let run = |op| match s.execute(Command::Organize(team.into(), op))? {
            Event::Categories(_, groups) => Ok(groups),
            _ => Err(MISSING),
        };
        let row = |groups: Vec<Category>, kind: &str| {
            groups.into_iter().find(|g| g.kind == kind).ok_or(MISSING)
        };
        let default = row(run(Organize::Refresh)?, "channels")?;
        assert!(run(Organize::Delete(default.id.clone())).is_err());
        let id = row(run(Organize::Create("Projects".into()))?, "custom")?.id;
        let other = s
            .categories(team)?
            .into_iter()
            .find(|g| g.kind == "direct_messages")
            .ok_or(MISSING)?;
        assert_eq!(
            row(
                run(Organize::Rename(id.clone(), "New name".into()))?,
                "custom"
            )?
            .name,
            "New name"
        );
        run(Organize::Shift(id.clone(), true))?;
        let edit = |op| row(run(op)?, "custom");
        edit(Organize::Move(channel.into(), id.clone()))?;
        assert!(
            edit(Organize::Move(peer.into(), id.clone()))?
                .channels
                .contains(&channel.to_owned())
        );
        assert_eq!(
            edit(Organize::ShiftChannel(id.clone(), peer.into(), true))?.channels[0],
            peer
        );
        assert!(edit(Organize::Collapse(id.clone(), true))?.collapsed);
        assert_eq!(
            edit(Organize::Sort(id.clone(), Sort::Alphabetical))?.sorting,
            Sort::Alphabetical
        );
        assert!(edit(Organize::Mute(id.clone(), true))?.muted);
        let Event::Channels(_, _, _, members, _) = s.channels(0, team.into())? else {
            return Err(MISSING);
        };
        assert!(members[channel].muted);
        assert!(!edit(Organize::Mute(id.clone(), false))?.muted);
        run(Organize::Move(peer.into(), other.id))?;
        run(Organize::Move(channel.into(), default.id))?;
        assert!(edit(Organize::Delete(id)).is_err());
        Ok(())
    }
}
