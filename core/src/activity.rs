//! An account's read-only activity projection. Reading a snapshot never posts
//! view events. Explicit bulk actions carry the identities the user confirmed.
mod badge;
pub use badge::Badge;

use crate::{
    Event, Membership, Result, Session, Thread, ThreadAction, field, quote::safe_id, response,
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(default)]
pub struct Sources {
    pub following: bool,
    pub channels: bool,
    pub muted: bool,
}
impl Default for Sources {
    fn default() -> Self {
        Self {
            following: true,
            channels: true,
            muted: false,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub channel: String,
    pub root: String,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    pub key: Key,
    pub team: String,
    pub time: i64,
}
#[derive(Clone)]
pub struct Entry {
    pub target: Target,
    pub name: String,
    pub summary: String,
    pub unread: u64,
    pub mentions: u64,
    pub muted: bool,
    pub direct: bool,
}
impl Entry {
    #[must_use]
    pub const fn unread(&self) -> bool {
        self.unread != 0 || self.mentions != 0
    }
    #[must_use]
    pub const fn thread(&self) -> bool {
        !self.target.key.root.is_empty()
    }
    /// Lower numbers sort first. A followed thread remains independent of
    /// its parent. A manually rewound channel belongs to Following.
    #[must_use]
    pub fn rank(&self, sources: Sources, manual: bool) -> Option<u8> {
        if self.thread() {
            return sources
                .following
                .then_some(if self.unread() { 0 } else { 2 });
        }
        if !self.unread() {
            return None;
        }
        if sources.following && (manual || self.direct && !self.muted) {
            return Some(0);
        }
        if self.muted {
            return sources.muted.then_some(1);
        }
        (!self.direct && sources.channels).then_some(1)
    }
}
#[derive(Default)]
pub struct Snapshot {
    pub rows: BTreeMap<Key, Entry>,
    pub more: bool,
    pub failed_teams: usize,
}
struct Room {
    name: String,
    team: String,
    state: Membership,
}
impl Room {
    fn entry(&self, id: &str) -> Entry {
        Entry {
            target: Target {
                key: Key {
                    channel: id.into(),
                    root: String::new(),
                },
                team: self.team.clone(),
                time: self.state.last_post,
            },
            name: self.name.clone(),
            summary: String::new(),
            unread: self.state.unread,
            mentions: self.state.mentions,
            muted: self.state.muted,
            direct: self.state.direct(),
        }
    }
    fn thread(&self, team: &str, row: &Thread) -> Entry {
        let mut item = self.entry(&row.root.channel);
        if item.target.team.is_empty() {
            team.clone_into(&mut item.target.team);
        }
        item.target.key.root.clone_from(&row.root.id);
        item.target.time = row.state.last_post.max(row.root.time);
        item.unread = row.state.unread;
        item.mentions = row.state.mentions;
        item.summary = snippet(row.root.display_body());
        item
    }
}
/// Short text for labels, never an HTML renderer. Bound work before parsing.
#[must_use]
pub fn snippet(body: &str) -> String {
    let line: String = body
        .trim_start()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(512)
        .collect();
    let plain = markdown::to_mdast(&line, &markdown::ParseOptions::gfm())
        .map_or_else(|_| line, |node| node.to_string());
    plain.trim().chars().take(120).collect()
}

pub enum Request {
    Load {
        teams: Vec<String>,
        pages: usize,
    },
    Badge {
        teams: Vec<String>,
        manual: std::collections::BTreeSet<String>,
    },
    Read(Vec<Target>),
}
pub enum Response {
    Listed(Result<Snapshot>),
    Badge(Result<Badge>),
    Marked { count: usize, total: usize },
}

impl Session {
    fn member_pages(&self) -> Result<Vec<Value>> {
        let mut page = 0u32;
        let mut seen = HashSet::new();
        let mut rows = vec![];
        loop {
            let result = response(self.get(&format!(
                "users/me/channel_members?page={page}&per_page=200"
            )))?;
            let chunk = result.as_array().ok_or("Malformed activity memberships")?;
            let before = rows.len();
            for member in chunk {
                if member["user_id"] == self.me && seen.insert(field(member, "channel_id")) {
                    rows.push(member.clone());
                }
            }
            if chunk.len() < 200 {
                return Ok(rows);
            }
            if before == rows.len() {
                return Err("Channel membership cursor stopped moving");
            }
            page = page.saturating_add(1);
        }
    }
    pub(super) fn activity_counts(&self) -> Result<crate::Memberships> {
        Ok(self
            .activity_rooms(false)?
            .into_iter()
            .map(|(id, room)| (id, room.state))
            .collect())
    }

    fn activity_rooms(&self, names: bool) -> Result<HashMap<String, Room>> {
        let mut data = response(self.get("users/me/channels"))?;
        let members = self.member_pages()?;
        let mut state = self.membership_index(&data, &members)?;
        let joined: HashSet<_> = members.iter().map(|m| field(m, "channel_id")).collect();
        let rooms = data.as_array_mut().ok_or("Malformed channels")?;
        rooms.retain(|v| joined.contains(&field(v, "id")) && v["delete_at"] == 0);
        if names {
            self.name_directs(&mut data)?;
        }
        let mut result = HashMap::new();
        for row in data.as_array().ok_or("Malformed channels")? {
            let id = field(row, "id");
            let Some(member) = state.remove(&id) else {
                continue;
            };
            if !safe_id(&id) || member.peer == self.me {
                continue;
            }
            let mut name = field(row, "display_name");
            if name.is_empty() {
                name.clone_from(&member.slug);
            }
            result.insert(
                id,
                Room {
                    name,
                    state: member,
                    team: field(row, "team_id"),
                },
            );
        }
        Ok(result)
    }
    fn activity_threads(
        &self,
        team: &str,
        pages: usize,
        unread: bool,
        mut visit: impl FnMut(&Thread),
    ) -> Result<bool> {
        if !safe_id(team) {
            return Err("Invalid team");
        }
        let mut cursor = String::new();
        let mut seen = HashSet::new();
        for _ in 0..pages.max(1) {
            let cmd = ThreadAction::List {
                before: cursor,
                unread,
            };
            let Event::Threads(_, list) = self.threads(team.into(), cmd)? else {
                return Err("Thread list unavailable");
            };
            for t in &list.rows {
                visit(t);
            }
            let Some(ThreadAction::List { before, .. }) = list.next() else {
                return Ok(false);
            };
            if !seen.insert(before.clone()) {
                return Err("Thread cursor stopped moving");
            }
            cursor = before;
        }
        Ok(true)
    }
    fn activity_snapshot(&self, teams: &[String], pages: usize) -> Result<Snapshot> {
        let rooms = self.activity_rooms(true)?;
        let mut list = Snapshot::default();
        for (id, room) in &rooms {
            let item = room.entry(id);
            if item.unread() {
                list.rows.insert(item.target.key.clone(), item);
            }
        }
        if self.config.collapsed {
            for team in teams {
                let fetched = self.activity_threads(team, pages, false, |t| {
                    let Some(room) = rooms.get(&t.root.channel) else {
                        return;
                    };
                    if !room.team.is_empty() && room.team != *team {
                        return;
                    }
                    let item = room.thread(team, t);
                    list.rows.entry(item.target.key.clone()).or_insert(item);
                });
                match fetched {
                    Ok(more) => list.more |= more,
                    Err(_) => list.failed_teams += 1,
                }
            }
        }
        Ok(list)
    }

    fn mark_rooms(&self, channels: &HashMap<&str, i64>) -> Result<usize> {
        if channels.is_empty() {
            return Ok(0);
        }
        let current = response(self.get("users/me/channels"))?;
        // Do not silently include new activity that arrived during confirmation.
        let mut ids: Vec<_> = current
            .as_array()
            .ok_or("Malformed channels")?
            .iter()
            .filter_map(|row| {
                let id = row["id"].as_str()?;
                (row["delete_at"] == 0 && self.last_post(row) <= *channels.get(id)?).then_some(id)
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let mut count = 0;
        for chunk in ids.chunks(100) {
            if let Ok(result) = response(
                self.request(Method::POST, "channels/members/me/mark_read")
                    .json(chunk),
            ) {
                count += chunk
                    .iter()
                    .filter(|&&id| result["last_viewed_at_times"][id].as_i64().is_some())
                    .count();
            }
        }
        Ok(count)
    }
    fn mark_thread(&self, item: &Target) -> bool {
        if !safe_id(&item.team) || !safe_id(&item.key.root) || item.time <= 0 {
            return false;
        }
        let path = format!(
            "{}/{}/read/{}",
            crate::threads::route(&item.team),
            item.key.root,
            item.time
        );
        response(self.request(Method::PUT, &path)).is_ok_and(|v| {
            v["last_viewed_at"]
                .as_i64()
                .is_some_and(|at| at >= item.time)
        })
    }
    fn mark_activity(&self, targets: &[Target]) -> Response {
        let mut channels = HashMap::new();
        let mut seen = HashSet::new();
        let mut count = 0;
        for item in targets {
            if !seen.insert(&item.key) || !safe_id(&item.key.channel) {
                continue;
            }
            if item.key.root.is_empty() {
                channels.insert(item.key.channel.as_str(), item.time);
            } else if self.mark_thread(item) {
                count += 1;
            }
        }
        count += self.mark_rooms(&channels).unwrap_or_default();
        Response::Marked {
            count,
            total: seen.len(),
        }
    }
    pub(super) fn activity(&self, request: &Request) -> Response {
        match request {
            Request::Load { teams, pages } => {
                Response::Listed(self.activity_snapshot(teams, *pages))
            }
            Request::Badge { teams, manual } => Response::Badge(self.badge(teams, manual)),
            Request::Read(targets) => self.mark_activity(targets),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Capabilities,
        fixture::{self, Exchange, Test},
    };
    use serde_json::json;

    #[test]
    fn label_is_bounded_plain_text() {
        assert_eq!(
            snippet("  \n **Please [review](https://example.net)** \nmore"),
            "Please review"
        );
        assert_eq!(snippet("![attachment](https://example.net/photo)"), "");
        assert_eq!(snippet(&"λ".repeat(900)), "λ".repeat(120));
    }
    fn room() -> Room {
        Room {
            name: "Design".into(),
            team: "one".into(),
            state: Membership {
                unread: 2,
                last_post: 40,
                ..Membership::default()
            },
        }
    }
    #[test]
    fn source_filters_preserve_sort_tiers_and_thread_mute_exception() {
        let mut item = room().entry("c");
        let mut opts = Sources::default();
        assert_eq!(item.rank(opts, false), Some(1));
        assert_eq!(item.rank(opts, true), Some(0));
        item.direct = true;
        assert_eq!(item.rank(opts, false), Some(0));
        item.muted = true;
        assert_eq!(item.rank(opts, false), None);
        item.target.key.root = "root".into();
        assert_eq!(item.rank(opts, false), Some(0));
        item.unread = 0;
        assert_eq!(item.rank(opts, false), Some(2));
        opts.following = false;
        assert_eq!(item.rank(opts, false), None);
        item.target.key.root.clear();
        opts.muted = true;
        assert_eq!(item.rank(opts, false), None);
        item.mentions = 1;
        opts.channels = false;
        assert_eq!(item.rank(opts, false), Some(1));
        item.muted = false;
        assert_eq!(item.rank(opts, false), None);
    }
    #[test]
    fn bulk_confirmation_deduplicates_and_rechecks_access_and_activity() -> Test {
        let targets = ["a", "b", "a", "c", "d", "f", "ignored"].map(|id| room().entry(id).target);
        let mut items = targets.to_vec();
        items[6].key.root = "topic".into();
        fixture::run(
            vec![
                Exchange::new(
                    "PUT",
                    "users/me/teams/one/threads/topic/read/40",
                    json!({"last_viewed_at":40}),
                ),
                Exchange::new(
                    "GET",
                    "users/me/channels",
                    json!([
                        {"id":"a","delete_at":0,"last_post_at":41},
                        {"id":"b","delete_at":0,"last_post_at":40},
                        {"id":"c","delete_at":10,"last_post_at":40},
                        {"id":"f","delete_at":0,"last_post_at":40}
                    ]),
                ),
                Exchange::new(
                    "POST",
                    "channels/members/me/mark_read",
                    json!({"status":"OK","last_viewed_at_times":{"f":42}}),
                )
                .expect(json!(["b", "f"])),
            ],
            |s| {
                assert!(matches!(
                    s.activity(&Request::Read(items)),
                    Response::Marked { count: 2, total: 6 }
                ));
                let mut item = room().entry("a").target;
                item.key.root = "../bad".into();
                assert!(matches!(
                    s.activity(&Request::Read(vec![item])),
                    Response::Marked { count: 0, total: 1 }
                ));
                Ok(())
            },
        )
    }
    pub(super) fn memberships(values: Value) -> Exchange {
        Exchange::new(
            "GET",
            "users/me/channel_members?page=0&per_page=200",
            values,
        )
    }
    #[test]
    fn projections_ignore_removed_or_foreign_rooms_and_keep_duplicate_direct_thread_once() -> Test {
        let post = json!({"id":"p","channel_id":"d","message":"  short heading  \nvery long detail","create_at":8});
        let thread = json!({"id":"p","post":post,"last_reply_at":10,"unread_replies":1});
        let list = |team| {
            Exchange::new(
                "GET",
                &format!("users/me/teams/{team}/threads?per_page=50&extended=false&unread=false"),
                json!({"threads":[thread.clone()]}),
            )
        };
        fixture::run(
            vec![
                Exchange::new(
                    "GET",
                    "users/me/channels",
                    json!([
                        {"id":"a","delete_at":0,"type":"O","total_msg_count":4,"last_post_at":3,"name":"alpha","team_id":"one"},
                        {"id":"d","delete_at":0,"type":"D","total_msg_count":2,"last_post_at":3,"name":"peer__reader","team_id":""},
                        {"id":"b","delete_at":0,"type":"P","total_msg_count":4,"name":"private"},
                        {"id":"x","delete_at":3,"type":"O","total_msg_count":4,"name":"deleted"}
                    ]),
                ),
                memberships(json!([
                    {"channel_id":"d","msg_count":1,"user_id":"reader"},
                    {"channel_id":"a","msg_count":1,"user_id":"reader"},
                    {"channel_id":"b","msg_count":1,"user_id":"other"},
                    {"channel_id":"x","msg_count":1,"user_id":"reader"}
                ])),
                Exchange::new(
                    "POST",
                    "users/ids",
                    json!([{"id":"peer","username":"someone"}]),
                ),
                list("one"),
                list("two"),
            ],
            |s| {
                s.config = Capabilities::parse(&json!({"CollapsedThreads":"always_on"}), "");
                let snapshot =
                    s.activity_snapshot(&["one".into(), "two".into(), "../t".into()], 1)?;
                assert_eq!(snapshot.failed_teams, 1);
                assert_eq!(snapshot.rows.len(), 3);
                let thread = snapshot
                    .rows
                    .values()
                    .find(|r| r.thread())
                    .ok_or("Missing thread")?;
                assert_eq!(thread.target.team, "one");
                assert_eq!(thread.summary, "short heading");
                Ok(())
            },
        )
    }
    #[test]
    fn page_memberships_without_repeating_a_stalled_cursor() -> Test {
        let rows: Vec<_> = (0..200)
            .map(|id| json!({"channel_id":format!("c{id}"),"user_id":"reader"}))
            .collect();
        let second = "users/me/channel_members?page=1&per_page=200";
        fixture::run(
            vec![
                memberships(json!(rows)),
                Exchange::new(
                    "GET",
                    second,
                    json!([{"channel_id":"c200","user_id":"reader"}]),
                ),
                memberships(json!(rows)),
                Exchange::new("GET", second, json!(rows)),
            ],
            |s| {
                assert_eq!(s.member_pages()?.len(), 201);
                assert!(s.member_pages().is_err());
                Ok(())
            },
        )
    }
}
