//! Sidebar visibility is an account preference. A closed direct message
//! remains a joined conversation with its own drafts, history and unread state.
use crate::{Command, Event, Membership, Memberships, Session, quote::safe_id, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DIRECT: &str = "direct_channel_show";
const GROUP: &str = "group_channel_show";
const LIMIT: &str = "limit_visible_dms_gms";
const DEFAULT: usize = 40;
pub const LIMITS: [usize; 4] = [10, 15, 20, DEFAULT];

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Peer(String),
    Group(String),
}
impl Key {
    fn new(id: &str, m: &Membership, me: &str) -> Option<Self> {
        if !safe_id(id) {
            return None;
        }
        match m.kind.as_str() {
            "D" if safe_id(&m.peer) && m.peer != me => Some(Self::Peer(m.peer.clone())),
            "G" => Some(Self::Group(id.into())),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Settings {
    hidden: HashSet<Key>,
    recent: HashMap<String, i64>,
    limit: Option<usize>,
}
impl Settings {
    pub(super) fn record(&mut self, category: &str, name: &str, value: &str) {
        if !safe_id(name) {
            return;
        }
        match category {
            DIRECT if value == "false" => {
                self.hidden.insert(Key::Peer(name.to_owned()));
            }
            GROUP if value == "false" => {
                self.hidden.insert(Key::Group(name.to_owned()));
            }
            "channel_open_time" | "channel_approximate_view_time" => {
                if let Ok(at) = value.parse::<i64>()
                    && at > 0
                {
                    self.recent
                        .entry(name.into())
                        .and_modify(|t| *t = at.max(*t))
                        .or_insert(at);
                }
            }
            "sidebar_settings" if name == LIMIT => {
                self.limit = value
                    .parse()
                    .ok()
                    .filter(|n: &usize| *n > 0)
                    .map(|n| n.min(DEFAULT));
            }
            _ => {}
        }
    }
}
#[derive(Clone)]
pub struct Write {
    pub channel: String,
    key: Key,
    pub show: bool,
    time: i64,
}
impl Write {
    fn payload(&self, user: &str) -> Value {
        let (category, key) = match &self.key {
            Key::Peer(peer) => (DIRECT, peer),
            Key::Group(channel) => (GROUP, channel),
        };
        let row = |category: &str, key: &str, value: String| json!({"category":category,"name":key,"value":value,"user_id":user});
        let mut rows = vec![row(category, key, self.show.to_string())];
        if self.show && category == DIRECT {
            rows.push(row(
                "channel_open_time",
                &self.channel,
                self.time.to_string(),
            ));
        }
        Value::Array(rows)
    }
}
impl Session {
    pub(super) fn direct_limit(&self, limit: usize) -> crate::Result<Event> {
        if !LIMITS.contains(&limit) {
            return Err("Invalid direct message limit");
        }
        let rows = json!([{"user_id":self.me,"category":"sidebar_settings","name":LIMIT,"value":limit.to_string()}]);
        response(
            self.request(Method::PUT, "users/me/preferences")
                .json(&rows),
        )?;
        Ok(Event::PreferencesChanged)
    }
    pub(super) fn direct_visibility(&self, write: Write) -> Event {
        let result = response(
            self.request(Method::PUT, "users/me/preferences")
                .json(&write.payload(&self.me)),
        )
        .map(|_| ());
        Event::Visibility(write, result)
    }
}

#[derive(Default)]
pub struct Directs {
    settings: Settings,
    pending: HashMap<String, bool>,
    opened: HashMap<String, i64>,
}
impl Directs {
    pub fn replace(&mut self, settings: Settings) {
        self.settings = settings;
    }
    #[must_use]
    pub fn limit(&self) -> usize {
        self.settings.limit.unwrap_or(DEFAULT)
    }

    /// Keep favorites and unread conversations when the recency limit is full.
    /// Search bypasses the cutoff so an older DM can always be reopened.
    pub fn arrange(&self, me: &str, members: &mut Memberships) {
        let mut pinned = 0;
        let mut candidates = vec![];
        for (id, m) in members.iter_mut() {
            let Some(key) = Key::new(id, m, me) else {
                continue;
            };
            let hidden = self.settings.hidden.contains(&key) && self.pending.get(id) != Some(&true);
            m.suppressed = hidden && !m.attention() && !m.favorite;
            if m.suppressed {
                continue;
            }
            if m.attention() || m.favorite {
                pinned += 1;
            } else {
                let latest = m
                    .last_post
                    .max(m.last_viewed)
                    .max(self.settings.recent.get(id).copied().unwrap_or_default())
                    .max(self.opened.get(id).copied().unwrap_or_default());
                candidates.push((std::cmp::Reverse(latest), id, m));
            }
        }
        let keep = self.limit().saturating_sub(pinned);
        if candidates.len() > keep {
            candidates.sort_unstable_by_key(|(recent, id, _)| (*recent, *id));
            for (_, _, m) in candidates.into_iter().skip(keep) {
                m.suppressed = true;
            }
        }
    }
    pub fn close(&mut self, me: &str, id: &str, m: &Membership) -> Option<Command> {
        let key = Key::new(id, m, me)?;
        if self.pending.contains_key(id) {
            return None;
        }
        self.pending.insert(id.into(), false);
        Some(Command::Visibility(Write {
            channel: id.into(),
            key,
            show: false,
            time: 0,
        }))
    }
    /// A message or explicit open wins over a prior close, even if the close
    /// request has not returned yet. Do not send duplicate writes on replay.
    pub fn reveal(&mut self, me: &str, id: &str, m: &Membership, at: i64) -> Option<Command> {
        let key = Key::new(id, m, me)?;
        self.opened
            .entry(id.into())
            .and_modify(|v| *v = (*v).max(at))
            .or_insert(at);
        if let Some(reopen) = self.pending.get_mut(id) {
            *reopen = true;
            return None;
        }
        if !self.settings.hidden.contains(&key) && !m.suppressed {
            return None;
        }
        self.pending.insert(id.into(), true);
        Some(Command::Visibility(Write {
            channel: id.into(),
            key,
            show: true,
            time: at,
        }))
    }
    /// Returns true only for confirmed closes with no intervening activity.
    pub fn finish(&mut self, write: &Write, ok: bool) -> (bool, Option<Command>) {
        let Some(reopen) = self.pending.remove(&write.channel) else {
            return (false, None);
        };
        if ok {
            if write.show {
                self.settings.hidden.remove(&write.key);
            } else {
                self.settings.hidden.insert(write.key.clone());
            }
        }
        if !write.show && reopen {
            self.pending.insert(write.channel.clone(), true);
            let time = self.opened.get(&write.channel).copied().unwrap_or_default();
            return (
                false,
                Some(Command::Visibility(Write {
                    show: true,
                    time,
                    ..write.clone()
                })),
            );
        }
        (ok && !write.show, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Category, Item,
        fixture::{self, Exchange, Test},
    };
    fn room(peer: &str, at: i64) -> Membership {
        Membership {
            kind: if peer.is_empty() {
                "G".into()
            } else {
                "D".into()
            },
            peer: peer.into(),
            last_post: at,
            ..Membership::default()
        }
    }
    #[test]
    fn confirmed_close_and_later_post_use_peer_for_dm_and_channel_for_group() -> Test {
        let path = "users/me/preferences";
        let write = |category: &str, name: &str, value: &str| json!({"user_id":"reader","category":category,"name":name,"value":value});
        let put = |rows| Exchange::new("PUT", path, json!({"status":"OK"})).expect(rows);
        fixture::run(
            vec![
                put(json!([write(DIRECT, "peer", "false")])).status(403),
                put(json!([write(DIRECT, "peer", "false")])),
                put(json!([
                    write(DIRECT, "peer", "true"),
                    write("channel_open_time", "dm", "30")
                ])),
                put(json!([write(GROUP, "gm", "false")])),
                put(json!([write(GROUP, "gm", "true")])),
            ],
            |s| {
                let mut list = Directs::default();
                let me = "reader";
                let mut rooms =
                    Memberships::from([("dm".into(), room("peer", 1)), ("gm".into(), room("", 1))]);
                let call = |list: &mut Directs, cmd: Option<Command>| -> crate::Result<_> {
                    let Event::Visibility(write, result) = s.execute(cmd.ok_or("no command")?)?
                    else {
                        return Err("no reply");
                    };
                    Ok(list.finish(&write, result.is_ok()))
                };
                let hide = list.close(me, "dm", &rooms["dm"]);
                assert!(!call(&mut list, hide)?.0);
                list.arrange(me, &mut rooms);
                assert!(!rooms["dm"].suppressed);
                let close = list.close(me, "dm", &rooms["dm"]);
                assert!(list.close(me, "dm", &rooms["dm"]).is_none());
                assert!(list.reveal(me, "dm", &rooms["dm"], 30).is_none());
                let (closed, reopen) = call(&mut list, close)?;
                assert!(!closed);
                list.arrange(me, &mut rooms);
                assert!(!rooms["dm"].suppressed);
                call(&mut list, reopen)?;
                assert!(list.reveal(me, "dm", &rooms["dm"], 30).is_none());
                let close = list.close(me, "gm", &rooms["gm"]);
                assert!(call(&mut list, close)?.0);
                list.arrange(me, &mut rooms);
                assert!(rooms["gm"].suppressed);
                let show = list.reveal(me, "gm", &rooms["gm"], 42);
                call(&mut list, show)?;
                list.arrange(me, &mut rooms);
                assert!(!rooms["gm"].suppressed);
                assert!(list.close(me, "dm", &room(me, 1)).is_none());
                assert!(list.close(me, "bad/id", &rooms["dm"]).is_none());
                Ok(())
            },
        )
    }
    #[test]
    fn normalized_peers_keep_other_hidden_rows_on_preference_deletion() -> Test {
        let direct = json!({"user_id":"reader","name":"peer","category":DIRECT,"value":"false"});
        let group = json!({"user_id":"reader","name":"group","category":GROUP,"value":"false"});
        let script = [json!([direct, group]), json!([group]), json!([])]
            .into_iter()
            .map(|value| Exchange::new("GET", "users/me/preferences", value))
            .collect();
        fixture::run(script, |s| {
            let mut list = Directs::default();
            let mut members = s.membership_index(
                &json!([
                    {"type":"D","id":"dm","name":"reader__peer"},
                    {"type":"G","id":"group","name":"members"},
                    {"type":"D","id":"self","name":"reader__reader"}
                ]),
                &[],
            )?;
            assert_eq!(members["dm"].peer, "peer");
            for (hide_dm, hide_group) in [(true, true), (false, true), (false, false)] {
                let Event::Preferences(data) = s.preferences()? else {
                    return Err("preferences".into());
                };
                list.replace(data.direct);
                list.arrange("reader", &mut members);
                assert_eq!(members["dm"].suppressed, hide_dm);
                assert_eq!(members["group"].suppressed, hide_group);
                assert!(!members["self"].suppressed);
            }
            let peer = crate::Profile::parse(
                &json!({"first_name":"Alex","last_name":"Hart","email":"Alex@example.net","username":"ah","nickname":"Ax"}),
            );
            for term in ["alex hart", "ah", "ax", "example.net"] {
                assert!(peer.matches(term));
            }
            assert!(!peer.matches("unrelated"));
            Ok(())
        })
    }
    #[test]
    fn only_supported_limits_are_written() -> Test {
        let req = Exchange::new("PUT", "users/me/preferences", json!({})).expect(
            json!([{"user_id":"reader","category":"sidebar_settings","name":LIMIT,"value":"15"}]),
        );
        fixture::run(vec![req], |s| {
            assert!(s.execute(Command::DirectLimit(0)).is_err());
            assert!(matches!(
                s.execute(Command::DirectLimit(15))?,
                Event::PreferencesChanged
            ));
            Ok(())
        })
    }
    #[test]
    fn preference_scope_deletion_unread_and_history_cutoff() -> Test {
        let rows = json!([
            {"user_id":"reader","category":DIRECT,"name":"abc","value":"false"},
            {"user_id":"reader","category":GROUP,"name":"gm","value":"false"},
            {"user_id":"reader","category":"sidebar_settings","name":LIMIT,"value":"3"},
            {"user_id":"reader","category":"channel_open_time","name":"old","value":"50"},
            {"user_id":"reader","category":"channel_approximate_view_time","name":"old","value":"49"},
            {"user_id":"other","category":DIRECT,"name":"def","value":"false"}
        ]);
        fixture::run(
            vec![Exchange::new("GET", "users/me/preferences", rows)],
            |s| {
                let Event::Preferences(data) = s.preferences()? else {
                    return Err("preferences".into());
                };
                let mut direct = Directs::default();
                direct.replace(data.direct);
                let mut rooms = Memberships::from([
                    ("old".into(), room("def", 1)),
                    ("recent".into(), room("ghi", 35)),
                    ("dm".into(), room("abc", 70)),
                    ("gm".into(), room("", 49)),
                ]);
                direct.arrange("reader", &mut rooms);
                assert!(
                    rooms["dm"].suppressed && rooms["gm"].suppressed && !rooms["old"].suppressed
                );
                let items = [Item {
                    id: "gm".into(),
                    name: "Project".into(),
                    slug: String::new(),
                }];
                let cats = Category::fallback();
                let shown = |term| {
                    Category::sections(&cats, &items, &rooms, term, false, "")
                        .iter()
                        .map(|g| g.rows.len())
                        .sum::<usize>()
                };
                assert_eq!(shown(""), 0);
                assert_eq!(shown("pro"), 1);
                rooms.get_mut("dm").ok_or("dm")?.favorite = true;
                rooms.get_mut("gm").ok_or("gm")?.mentions = 1;
                direct.arrange("reader", &mut rooms);
                assert!(
                    rooms["recent"].suppressed
                        && !rooms["old"].suppressed
                        && !rooms["dm"].suppressed
                        && !rooms["gm"].suppressed
                );
                direct.replace(Settings::default());
                rooms.get_mut("gm").ok_or("gm")?.mentions = 0;
                direct.arrange("reader", &mut rooms);
                assert!(rooms.values().all(|m| !m.suppressed));
                Ok(())
            },
        )
    }
}
