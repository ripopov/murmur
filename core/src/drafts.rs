//! Sync each channel and thread independently.
//!
//! The server has no conditional
//! upsert, so compare a fresh list with the last acknowledged value before
//! writing. A concurrent update after the list request can still race.
use crate::{
    Attachment, Command, Event, Feature, Priority, Quote, Result, Session, Workspace, field,
    quote::{PROPERTY, safe_id},
    response,
};
use jiff::Timestamp;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const BAD_DRAFT: &str = "Unsupported server draft. Review it in Mattermost.";
const NOT_SYNCED: &str = "Drafts could not sync. Your local changes are still available.";

#[derive(Default, Clone, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub body: String,
    pub quote: Option<Box<Quote>>,
    pub priority: Priority,
    pub files: Vec<Attachment>,
}
// The server sorts file_ids during Draft.PreSave, and can elide file
// metadata on write. Compare a canonical multiset of confirmed IDs without
// changing the displayed order or losing a local filename or capture.
impl PartialEq for Draft {
    fn eq(&self, other: &Self) -> bool {
        self.body == other.body
            && self.quote == other.quote
            && self.priority == other.priority
            && self.files.len() == other.files.len()
            && (self.files == other.files || self.match_uploaded(other))
    }
}
impl Draft {
    fn match_uploaded(&self, other: &Self) -> bool {
        fn sorted(files: &[Attachment]) -> Vec<&str> {
            let mut ids: Vec<_> = files.iter().map(|f| f.id.as_str()).collect();
            ids.sort_unstable();
            ids
        }
        !self.files.iter().any(|f| f.id.is_empty()) && sorted(&self.files) == sorted(&other.files)
    }
    #[must_use]
    pub fn local_only(&self) -> bool {
        self.files.iter().any(|f| f.id.is_empty())
            || self.body.trim_start().starts_with('/')
            || (self.body.is_empty() && self.quote.is_none())
    }
    fn payload(&self, user: &str, slot: &str) -> Result<Value> {
        let (channel, root) = address(slot)?;
        if self.local_only() || self.files.iter().any(|f| !safe_id(&f.id)) {
            return Err("Keep local files and commands on this device");
        }
        let mut data = json!({"user_id":user,"channel_id":channel,"root_id":root,
           "message":Quote::wire(self.quote.as_deref(),&self.body),"props":{},
           "file_ids":self.files.iter().map(|f|&f.id).collect::<Vec<_>>()});
        if let Some(q) = &self.quote {
            data["props"][PROPERTY] = json!(q.id);
        }
        if self.priority.active() {
            data["priority"] = self.priority.json();
        }
        Ok(data)
    }
}

pub(super) fn address(slot: &str) -> Result<(&str, &str)> {
    let (channel, root) = slot.split_once(':').unwrap_or((slot, ""));
    if !safe_id(channel) || (slot.contains(':') && !safe_id(root)) {
        return Err(BAD_DRAFT);
    }
    Ok((channel, root))
}

#[derive(Clone, Serialize, Deserialize)]
struct Remote {
    draft: Draft,
    updated: i64,
}
impl Remote {
    fn slot(v: &Value, me: &str) -> Result<String> {
        let key = Workspace::slot(&field(v, "channel_id"), &field(v, "root_id"));
        if v["user_id"] != me || v["channel_id"].as_str().is_none_or(|s| !safe_id(s)) {
            return Err(BAD_DRAFT);
        }
        address(&key)?;
        Ok(key)
    }
    fn parse(v: &Value) -> Result<Self> {
        let (quote, body) = Quote::split(v);
        let files = Attachment::parse(v);
        let updated = v["update_at"].as_i64().ok_or(BAD_DRAFT)?;
        let props = &v["props"];
        // Do not write back or accidentally send a plugin draft with lost
        // attributes. Keep unsupported entries intact on their source server.
        if crate::burn::protected(v)
            || !field(v, "type").is_empty()
            || updated <= 0
            || v["message"].as_str().is_none()
            || (!props.is_null()
                && props
                    .as_object()
                    .is_none_or(|map| map.keys().any(|k| k != PROPERTY || quote.is_none())))
            || (!v["file_ids"].is_null()
                && v["file_ids"]
                    .as_array()
                    .is_none_or(|ids| ids.len() != files.len()))
            || !matches!(
                v["priority"]["priority"].as_str(),
                None | Some("" | "standard" | "important" | "urgent")
            )
        {
            return Err(BAD_DRAFT);
        }
        Ok(Self {
            draft: Draft {
                body,
                quote,
                files,
                priority: Priority::parse(&v["priority"]),
            },
            updated,
        })
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Book {
    bases: BTreeMap<String, Remote>,
    conflicts: BTreeMap<String, Option<Remote>>,
    modified: BTreeMap<String, i64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Local,
    Server,
}

pub struct Request {
    team: String,
    channels: HashSet<String>,
    base: BTreeMap<String, Draft>,
    mine: BTreeMap<String, Draft>,
}

struct Change {
    slot: String,
    remote: Option<Remote>,
    // A reply to our own write updates only the base. Text typed during
    // the request must survive even if the request took several seconds.
    acknowledged: bool,
}
#[derive(Default)]
pub struct Reply {
    changes: Vec<Change>,
    pub issue: Option<&'static str>,
}

impl Workspace {
    #[must_use]
    pub fn draft(&self, key: &str) -> Option<Draft> {
        let body = self.drafts.get(key).cloned().unwrap_or_default();
        let quote = self.quotes.get(key).cloned();
        let files = self.files.get(key).cloned().unwrap_or_default();
        let priority = self.priorities.get(key).copied().unwrap_or_default();
        if body.is_empty() && quote.is_none() && files.is_empty() && !priority.active() {
            return None;
        }
        Some(Draft {
            body,
            quote,
            priority,
            files,
        })
    }
    pub(super) fn put_draft(&mut self, slot: &str, draft: Option<Draft>) {
        let draft = draft.unwrap_or_default();
        self.edit(slot, draft.body);
        self.quotes.remove(slot);
        if let Some(q) = draft.quote {
            self.quotes.insert(slot.into(), q);
        }
        self.priorities.remove(slot);
        if draft.priority.active() {
            self.priorities.insert(slot.into(), draft.priority);
        }
        self.files.remove(slot);
        if !draft.files.is_empty() {
            self.files.insert(slot.into(), draft.files);
        }
    }
    #[must_use]
    pub fn draft_keys(&self) -> BTreeSet<&str> {
        self.drafts
            .keys()
            .chain(self.quotes.keys())
            .chain(self.priorities.keys())
            .chain(
                self.files
                    .iter()
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(k, _)| k),
            )
            .chain(self.book.conflicts.keys())
            .map(String::as_str)
            .collect()
    }
    #[must_use]
    pub fn draft_time(&self, key: &str) -> i64 {
        self.book.modified.get(key).copied().unwrap_or_default()
    }
    #[must_use]
    pub fn conflict(&self, key: &str) -> Option<Option<&Draft>> {
        self.book
            .conflicts
            .get(key)
            .map(|d| d.as_ref().map(|r| &r.draft))
    }
    #[must_use]
    pub fn draft_dirty(&self, key: &str) -> bool {
        self.draft(key).as_ref() != self.book.bases.get(key).map(|r| &r.draft)
    }
    pub fn changed_draft(&mut self, key: &str) {
        if self.draft(key).is_some() {
            self.book
                .modified
                .insert(key.into(), Timestamp::now().as_millisecond());
        } else {
            self.book.modified.remove(key);
        }
    }
    pub fn discard_draft(&mut self, key: &str) {
        self.put_draft(key, None);
        self.book.modified.remove(key);
    }
    pub fn resolve_draft(&mut self, key: &str, choice: Choice) {
        if let Some(incoming) = self.book.conflicts.remove(key) {
            self.accept_draft(key, incoming, choice == Choice::Server);
        }
    }
    fn accept_draft(&mut self, key: &str, remote: Option<Remote>, replace: bool) {
        if replace {
            self.put_draft(key, remote.as_ref().map(|r| r.draft.clone()));
        }
        if let Some(row) = remote {
            if replace || !self.book.modified.contains_key(key) {
                self.book.modified.insert(key.into(), row.updated);
            }
            self.book.bases.insert(key.into(), row);
        } else {
            if self.draft(key).is_none() {
                self.book.modified.remove(key);
            }
            self.book.bases.remove(key);
        }
    }
    #[must_use]
    pub fn sync_drafts<'a>(&self, team: &str, channels: impl Iterator<Item = &'a str>) -> Command {
        let channels: HashSet<_> = channels.map(str::to_owned).collect();
        let permitted = |key: &str| address(key).is_ok_and(|(ch, _)| channels.contains(ch));
        let base = self
            .book
            .bases
            .iter()
            .filter(|(k, _)| permitted(k))
            .map(|(k, r)| (k.clone(), r.draft.clone()))
            .collect();
        let mine = self
            .draft_keys()
            .into_iter()
            .filter(|key| permitted(key))
            .filter_map(|k| Some((k.into(), self.draft(k)?)))
            .collect();
        Command::Drafts(Request {
            team: team.into(),
            channels,
            base,
            mine,
        })
    }
    pub fn apply_drafts(&mut self, reply: Reply) {
        for Change {
            slot,
            remote,
            acknowledged,
        } in reply.changes
        {
            let mine = self.draft(&slot);
            let equal = mine.as_ref() == remote.as_ref().map(|r| &r.draft);
            if !acknowledged && !equal && self.draft_dirty(&slot) {
                self.book.conflicts.insert(slot, remote);
            } else {
                self.book.conflicts.remove(&slot);
                self.accept_draft(&slot, remote, !acknowledged && !equal);
            }
        }
    }
}

impl Session {
    fn write_draft(&self, key: &str, draft: Option<&Draft>) -> Result<Option<Remote>> {
        let (channel, root) = address(key)?;
        if let Some(draft) = draft {
            let body = draft.payload(&self.me, key)?;
            let raw = response(self.request(Method::POST, "drafts").json(&body))?;
            if Remote::slot(&raw, &self.me)? != key {
                return Err(BAD_DRAFT);
            }
            return Remote::parse(&raw).map(Some);
        }
        let mut path = format!("users/me/channels/{channel}/drafts");
        if !root.is_empty() {
            path.push('/');
            path.push_str(root);
        }
        let reply = self
            .request(Method::DELETE, &path)
            .send()
            .map_err(|_| NOT_SYNCED)?;
        if !reply.status().is_success() {
            return Err(NOT_SYNCED);
        }
        Ok(None)
    }
    fn reconcile_drafts(&self, q: &Request, rows: &[Value]) -> Result<Reply> {
        let mut server = BTreeMap::new();
        for row in rows {
            let key = Remote::slot(row, &self.me)?;
            let (channel, _) = address(&key)?;
            if q.channels.contains(channel) && server.insert(key, Remote::parse(row)).is_some() {
                return Err(BAD_DRAFT);
            }
        }
        let mut reply = Reply::default();
        let keys: BTreeSet<_> = server
            .keys()
            .chain(q.base.keys())
            .chain(q.mine.keys())
            .cloned()
            .collect();
        for slot in keys {
            let Ok(remote) = server.remove(&slot).transpose() else {
                reply.issue = Some(BAD_DRAFT);
                continue;
            };
            let current = remote.as_ref().map(|r| &r.draft);
            let mine = q.mine.get(&slot);
            let base = q.base.get(&slot);
            let (remote, acknowledged) = if mine == current {
                (remote, true)
            } else if current != base {
                (remote, false)
            } else if mine.is_some_and(Draft::local_only) {
                continue;
            } else if let Ok(saved) = self.write_draft(&slot, mine) {
                let matches = saved.as_ref().map(|r| &r.draft) == mine;
                (saved, matches)
            } else {
                reply.issue = Some(NOT_SYNCED);
                continue;
            };
            reply.changes.push(Change {
                slot,
                remote,
                acknowledged,
            });
        }
        Ok(reply)
    }
    fn fetch_drafts(&self, q: &Request) -> Result<Reply> {
        if !safe_id(&q.team) || !self.config.enabled(Feature::Drafts) {
            return Err("Draft sync is disabled on this server");
        }
        let rows = response(self.get(&format!("users/me/teams/{}/drafts", q.team)))?;
        let list = match &rows {
            Value::Null => &[][..],
            Value::Array(values) => values,
            _ => return Err(BAD_DRAFT),
        };
        self.reconcile_drafts(q, list)
    }
    pub(super) fn drafts(&self, q: &Request) -> Event {
        Event::Drafts(self.fetch_drafts(q))
    }
    pub(super) fn draft_preference(&self, enabled: bool) -> Result<bool> {
        if !self.config.enabled(Feature::Drafts) {
            return Err("Draft sync is disabled on this server");
        }
        let row = json!({"user_id":self.me,"category":"advanced_settings","name":"sync_drafts","value":enabled.to_string()});
        response(
            self.request(Method::PUT, "users/me/preferences")
                .json(&[row]),
        )?;
        Ok(enabled)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        Capabilities, Level, Post,
        fixture::{self, Exchange},
    };
    fn request(w: &Workspace, channel: &str, team: &str) -> Result<Request> {
        match w.sync_drafts(team, std::iter::once(channel)) {
            Command::Drafts(q) => Ok(q),
            _ => Err("Wrong draft job"),
        }
    }
    fn row(body: &str) -> Value {
        json!({"channel_id":"here","user_id":"reader","message":body,"update_at":10})
    }
    fn sync(s: &Session, w: &mut Workspace, team: &str, channel: &str) -> Result<()> {
        let Event::Drafts(result) = s.execute(w.sync_drafts(team, std::iter::once(channel)))?
        else {
            return Err("Missing server response");
        };
        let report = result?;
        if let Some(issue) = report.issue {
            return Err(issue);
        }
        w.apply_drafts(report);
        Ok(())
    }
    #[test]
    fn local_data_and_invalid_identifiers_cannot_go_on_the_wire() {
        let mut d = Draft::default();
        for body in ["", " /command secret"] {
            body.clone_into(&mut d.body);
            assert!(d.payload("reader", "here").is_err());
        }
        d.body = "safe".into();
        for address in ["", "../bad", "here/", "here:..", "here:root:extra", "here:"] {
            assert!(d.payload("reader", address).is_err());
        }
        d.files.push(Attachment::local("private path".into()));
        assert!(d.payload("reader", "here").is_err());
        assert!(Remote::slot(&row("x"), "other").is_err());
        for (field, val) in [
            ("props", json!({"plugin":true})),
            ("file_ids", json!([".."])),
            ("type", json!("custom")),
            ("metadata", json!({"burn_on_read":{}})),
            ("priority", json!({"priority":"unknown"})),
            ("update_at", json!(-1)),
        ] {
            let mut raw = row("x");
            raw[field] = val;
            assert!(Remote::parse(&raw).is_err());
        }
    }
    #[test]
    fn remote_file_ids_exclude_device_paths_and_metadata() -> Result<()> {
        let mut raw = row("with files");
        raw["file_ids"] = json!(["remote"]);
        raw["metadata"]["files"] = json!([{"id":"remote","name":"dir/notes.txt","url":"private"}]);
        let d = Remote::parse(&raw)?.draft;
        assert_eq!(d.files[0].name, "notes.txt");
        let body = d.payload("reader", "here")?;
        assert_eq!(body["file_ids"], json!(["remote"]));
        assert!(body.get("metadata").is_none());
        Ok(())
    }
    #[test]
    fn reordered_upload_ack_without_filenames_keeps_local_order_and_labels() -> fixture::Test {
        let mut ack = row("caption");
        ack["file_ids"] = json!(["one", "two"]);
        let mut detailed = ack.clone();
        ack["file_ids"] = json!(["two", "one"]);
        detailed["metadata"]["files"] =
            json!([{"id":"one","name":"Agenda.txt"},{"id":"two","name":"Plan.md"}]);
        fixture::run(vec![Exchange::new("POST", "drafts", ack.clone())], |s| {
            let mut workspace = Workspace::default();
            let mine = Remote::parse(&detailed)?.draft;
            workspace.put_draft("here", Some(mine.clone()));
            let q = request(&workspace, "here", "team")?;
            workspace.apply_drafts(s.reconcile_drafts(&q, &[])?);
            assert!(workspace.conflict("here").is_none());
            assert!(!workspace.draft_dirty("here"));
            assert_eq!(workspace.files["here"][0].name, "Agenda.txt");
            let q = request(&workspace, "here", "team")?;
            workspace.apply_drafts(s.reconcile_drafts(&q, &[detailed])?);
            assert!(workspace.conflict("here").is_none());
            ack["file_ids"] = json!(["one", "one"]);
            assert!(Remote::parse(&ack)?.draft != mine);
            let mut a = mine.clone();
            let mut b = mine;
            a.files = vec![Attachment::local("a/one.txt".into())];
            b.files = vec![Attachment::local("b/one.txt".into())];
            assert!(a != b);
            Ok(())
        })
    }
    #[test]
    fn incoming_during_edit_and_different_accounts() -> fixture::Test {
        fixture::run(vec![], |s| {
            let mut w = Workspace::default();
            let req = request(&w, "here", "team")?;
            let mut other = row("other");
            other["channel_id"] = json!("elsewhere");
            let reply = s.reconcile_drafts(&req, &[row("theirs"), other])?;
            w.edit("here", "mine".into());
            w.changed_draft("here");
            w.apply_drafts(reply);
            assert!(!w.drafts.contains_key("elsewhere"));
            assert!(w.draft_time("here") > 0);
            let mut w: Workspace = serde_json::from_slice(&serde_json::to_vec(&w)?)?;
            assert!(
                w.conflict("here")
                    .is_some_and(|r| r.is_some_and(|d| d.body == "theirs"))
            );
            assert_eq!(w.drafts["here"], "mine");
            w.resolve_draft("here", Choice::Server);
            assert_eq!(w.drafts["here"], "theirs");
            assert_eq!(w.draft_time("here"), 10);
            assert!(!w.draft_dirty("here"));
            assert!(s.reconcile_drafts(&req, &[row("a"), row("b")]).is_err());
            let mut bad = row("not ours");
            bad["user_id"] = json!("other");
            assert!(s.reconcile_drafts(&req, &[bad]).is_err());
            let mut plugin = row("opaque");
            plugin["props"] = json!({"special":true});
            assert_eq!(s.reconcile_drafts(&req, &[plugin])?.issue, Some(BAD_DRAFT));
            assert!(s.fetch_drafts(&req).is_err());
            assert!(s.draft_preference(true).is_err());
            Ok(())
        })
    }
    #[test]
    fn changes_during_upload_and_failed_deletion_are_preserved() -> fixture::Test {
        let path = "users/me/teams/team/drafts";
        let upload = json!({"channel_id":"here","root_id":"","file_ids":[],"props":{},"user_id":"reader","message":"first"});
        fixture::run(
            vec![
                Exchange::new("GET", path, Value::Null),
                Exchange::new("POST", "drafts", row("first")).expect(upload),
                Exchange::new("GET", path, json!([row("first")])),
                Exchange::new("DELETE", "users/me/channels/here/drafts", Value::Null).status(403),
                Exchange::new("GET", path, json!({"invalid":true})),
            ],
            |s| {
                s.config = Capabilities::parse(&json!({"AllowSyncedDrafts":"true"}), "");
                let mut w = Workspace::default();
                w.edit("here", "first".into());
                let q = request(&w, "here", "team")?;
                w.edit("here", "second".into());
                w.apply_drafts(s.fetch_drafts(&q)?);
                assert_eq!(w.drafts["here"], "second");
                assert!(w.draft_dirty("here") && w.conflict("here").is_none());
                w.discard_draft("here");
                let report = s.fetch_drafts(&request(&w, "here", "team")?)?;
                assert_eq!(report.issue, Some(NOT_SYNCED));
                w.apply_drafts(report);
                assert!(w.draft_dirty("here") && w.draft("here").is_none());
                assert!(s.fetch_drafts(&q).is_err());
                w.edit("here", "/secret".into());
                assert!(
                    s.reconcile_drafts(&request(&w, "here", "team")?, &[row("first")])?
                        .changes
                        .is_empty()
                );
                Ok(())
            },
        )
    }
    #[test]
    fn missing_text_draft_recovers_only_after_a_successful_list() -> fixture::Test {
        let path = "users/me/teams/team/drafts";
        let persisted = row("Server copy");
        let body = json!({"channel_id":"missing","root_id":"","message":"Local only","user_id":"reader","file_ids":[],"props":{}});
        let mut saved = body.clone();
        saved["update_at"] = json!(123);
        fixture::run(
            vec![
                Exchange::new("GET", path, Value::Null).status(500),
                Exchange::new("GET", path, json!([persisted])),
                Exchange::new("POST", "drafts", saved.clone()).expect(body),
                Exchange::new("GET", path, json!([persisted, saved])),
                Exchange::new(
                    "DELETE",
                    "users/me/channels/missing/drafts",
                    json!({"status":"OK"}),
                ),
            ],
            |s| {
                s.config = Capabilities::parse(&json!({"AllowSyncedDrafts":"true"}), "");
                let mut w = Workspace::default();
                w.edit("missing", "Local only".into());
                w.edit("here", "Unflushed local edit".into());
                w.edit("attachment", "Local attachment".into());
                w.files.insert(
                    "attachment".into(),
                    vec![Attachment::local("do-not-upload".into())],
                );
                let sync = |w: &Workspace| -> Result<Reply> {
                    let Event::Drafts(result) = s.execute(
                        w.sync_drafts("team", ["missing", "here", "attachment"].into_iter()),
                    )?
                    else {
                        return Err("Missing server response");
                    };
                    result
                };
                assert!(sync(&w).is_err());
                assert!(w.draft_dirty("missing"));
                w.apply_drafts(sync(&w)?);
                assert!(!w.draft_dirty("missing"));
                assert!(w.draft_dirty("here"));
                assert_eq!(w.drafts["here"], "Unflushed local edit");
                assert_eq!(w.files["attachment"].len(), 1);
                w.discard_draft("missing");
                w.apply_drafts(sync(&w)?);
                assert!(w.draft("missing").is_none() && !w.draft_dirty("missing"));
                Ok(())
            },
        )
    }

    pub fn exercise(s: &Session, post: &Post, team: &str) -> Result<()> {
        let channel = post.channel.as_str();
        let reply = Workspace::slot(channel, &post.id);
        let mut a = Workspace::default();
        let mut b = Workspace::default();
        for enabled in [false, true] {
            assert!(
                matches!(s.execute(Command::DraftPreference(enabled))?,Event::DraftPreference(Ok(on)) if on==enabled)
            );
            assert!(
                matches!(s.execute(Command::Preferences)?,Event::Preferences(p) if p.sync_drafts==enabled)
            );
        }
        a.edit(channel, "first 🦀".into());
        a.priorities.entry(channel.into()).or_default().level = Level::Urgent;
        a.edit(&reply, "a reply".into());
        a.quotes.insert(
            reply.clone(),
            Box::new(Quote::from_post(post, "Alex").ok_or("quote")?),
        );
        sync(s, &mut a, team, channel)?;
        sync(s, &mut b, team, channel)?;
        assert_eq!(b.drafts[channel], "first 🦀");
        assert_eq!(b.drafts[&reply], "a reply");
        assert_eq!(b.quotes[&reply].id, post.id);
        assert!(b.priorities[channel].level == Level::Urgent);
        b.edit(channel, "second".into());
        sync(s, &mut b, team, channel)?;
        a.edit(channel, "changed locally".into());
        sync(s, &mut a, team, channel)?;
        assert!(matches!(a.conflict(channel),Some(Some(d)) if d.body=="second"));
        a.resolve_draft(channel, Choice::Local);
        a.discard_draft(&reply);
        sync(s, &mut a, team, channel)?;
        sync(s, &mut b, team, channel)?;
        assert_eq!(b.drafts[channel], "changed locally");
        assert!(b.draft(&reply).is_none());
        b.discard_draft(channel);
        sync(s, &mut b, team, channel)?;
        a.edit(channel, "another edit".into());
        sync(s, &mut a, team, channel)?;
        assert!(matches!(a.conflict(channel), Some(None)));
        a.resolve_draft(channel, Choice::Server);
        assert!(a.draft_keys().is_empty());
        Ok(())
    }
}
