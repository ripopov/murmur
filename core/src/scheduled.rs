//! Server-owned schedules. Keep them separate from posts and the retry outbox.
use crate::{
    Event, Feature, Post, Priority, Quote, Result, Session, Workspace,
    drafts::{Draft, address},
    field, pending_id,
    quote::{PROPERTY, safe_id},
    response,
};
use jiff::{Timestamp, tz::TimeZone};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashSet;

const BAD: &str = "The server returned an invalid scheduled message";
const CHANGED: &str = "This schedule changed or was removed. Refresh and review it.";
const DISABLED: &str = "Scheduling is unavailable on this server";
const PAST: &str = "Choose a time in the future";
const AMBIGUOUS: &str = "Could not confirm the schedule. Check Scheduled before trying again.";
const GUARDED: &str =
    "Send now was already attempted. Check the conversation and the remaining schedule.";
const DELIVERY_UNKNOWN: &str =
    "Delivery could not be confirmed. Check the conversation. The schedule was not cancelled.";

#[derive(Clone, PartialEq, Eq)]
pub struct Plan {
    pub millis: i64,
    pub weekly: Option<String>,
}
impl Plan {
    fn parse(raw: &Value) -> Result<Self> {
        let millis = raw["scheduled_at"].as_i64().filter(|v| *v > 0).ok_or(BAD)?;
        Timestamp::from_millisecond(millis).map_err(|_| BAD)?;
        let weekly = match raw["repeat_type"].as_str() {
            None | Some("") => None,
            Some("weekly") => Some(field(raw, "repeat_timezone")),
            _ => return Err(BAD),
        };
        Ok(Self { millis, weekly })
    }
    fn put(&self, raw: &mut Value) {
        raw["scheduled_at"] = json!(self.millis);
        raw["repeat_type"] = json!(if self.weekly.is_some() { "weekly" } else { "" });
        raw["repeat_timezone"] = json!(self.weekly.as_deref().unwrap_or_default());
    }
    fn validate(&self, s: &Session, has_files: bool) -> Result<()> {
        if self.millis <= Timestamp::now().as_millisecond()
            || Timestamp::from_millisecond(self.millis).is_err()
        {
            return Err(PAST);
        }
        if let Some(zone) = &self.weekly {
            if !s.config.enabled(Feature::Recurring) {
                return Err("Recurring messages are disabled");
            }
            if has_files {
                return Err("Weekly messages cannot include files");
            }
            if zone == "Local" || TimeZone::get(zone).is_err() {
                return Err("Choose an IANA time zone for weekly delivery");
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Row {
    pub id: String,
    pub channel: String,
    pub root: String,
    pub plan: Plan,
    pub draft: Draft,
    pub error: String,
    raw: Value,
}
impl Row {
    fn parse(raw: &Value, user: &str) -> Result<Self> {
        let id = field(raw, "id");
        let channel = field(raw, "channel_id");
        let root = field(raw, "root_id");
        let plan = Plan::parse(raw)?;
        if crate::burn::protected(raw)
            || !safe_id(&id)
            || !safe_id(&channel)
            || (!root.is_empty() && !safe_id(&root))
            || raw["user_id"] != user
        {
            return Err(BAD);
        }
        let (quote, body) = Quote::split(raw);
        let draft = Draft {
            quote,
            body,
            priority: Priority::parse(&raw["priority"]),
            files: crate::Attachment::parse(raw),
        };
        if raw["message"].as_str().is_none()
            || (!raw["file_ids"].is_null()
                && raw["file_ids"]
                    .as_array()
                    .is_none_or(|a| a.len() != draft.files.len()))
        {
            return Err(BAD);
        }
        Ok(Self {
            id,
            channel,
            root,
            plan,
            draft,
            error: field(raw, "error_code"),
            raw: raw.clone(),
        })
    }
    #[must_use]
    pub fn editable(&self) -> bool {
        self.raw["type"].as_str().is_none_or(str::is_empty)
    }
    #[must_use]
    pub fn immediate(&self) -> bool {
        self.editable()
            && self.plan.weekly.is_none()
            && self.plan.millis > Timestamp::now().as_millisecond()
    }
    #[must_use]
    pub fn issue(&self) -> Option<&'static str> {
        Some(match self.error.as_str() {
            "" => return None,
            "channel_archived" => "This channel was archived",
            "restricted_dm" | "no_channel_permission" | "no_channel_member" => {
                "You can no longer post in this conversation"
            }
            "thread_deleted" => "The original thread was deleted",
            "channel_not_found" => "The channel no longer exists",
            "user_deleted" | "user_missing" => "The sender is unavailable",
            "invalid_post" => "The server rejected the message",
            _ => "The message could not be delivered",
        })
    }
    fn same(&self, other: &Self) -> bool {
        self.id == other.id
            && self.channel == other.channel
            && self.root == other.root
            && self.plan == other.plan
            && self.draft == other.draft
            && self.error == other.error
            && ["props", "type", "priority", "update_at", "processed_at"]
                .iter()
                .all(|key| self.raw[*key] == other.raw[*key])
    }
    fn matches(&self, v: &Value) -> bool {
        v["channel_id"] == self.channel
            && field(v, "root_id") == self.root
            && v["message"] == self.raw["message"]
            && Plan::parse(v).is_ok_and(|plan| plan == self.plan)
            && self
                .draft
                .files
                .iter()
                .map(|f| &f.id)
                .eq(crate::Attachment::parse(v).iter().map(|f| &f.id))
            && self.draft.priority == Priority::parse(&v["priority"])
            && v["props"][PROPERTY] == self.raw["props"][PROPERTY]
    }
}

#[must_use]
pub fn count(rows: &[Row], channel: &str, root: &str) -> usize {
    rows.iter()
        .filter(|row| row.channel == channel && (root.is_empty() || row.root == root))
        .count()
}

pub enum Request {
    List,
    Create {
        slot: String,
        draft: Draft,
        plan: Plan,
    },
    Edit {
        original: Box<Row>,
        body: String,
        plan: Plan,
    },
    Cancel(Box<Row>),
    SendNow(Box<Row>),
}
pub enum Reply {
    Listed(Vec<Row>),
    Saved(Box<Row>),
    Removed(String),
    Sent {
        id: String,
        post: Box<Post>,
        cancelled: bool,
    },
}

impl Workspace {
    /// A message edited during a slow upload stays in the composer.
    pub fn scheduled(&mut self, slot: &str, snapshot: &Draft) -> bool {
        if self.draft(slot).as_ref() != Some(snapshot) || self.conflict(slot).is_some() {
            return false;
        }
        self.discard_draft(slot);
        true
    }
}
impl Session {
    pub(super) fn schedule(&self, team: String, id: u64, job: Request) -> Event {
        let result = self.schedule_request(&team, job);
        Event::Schedule(team, id, result)
    }
    fn schedule_request(&self, team: &str, job: Request) -> Result<Reply> {
        if !self.config.enabled(Feature::Scheduled) || !safe_id(team) {
            return Err(DISABLED);
        }
        match job {
            Request::List => self.scheduled_list(team).map(Reply::Listed),
            Request::Create {
                slot,
                mut draft,
                plan,
            } => self.schedule_draft(&slot, &mut draft, &plan),
            Request::Edit {
                original,
                body,
                plan,
            } => {
                let mut row = self.fresh_schedule(team, &original)?;
                if !row.editable() {
                    return Err("Edit this message in Mattermost");
                }
                row.draft.body = body;
                let wire = self.schedule_text(&row.draft, &plan)?;
                let mut data = row.raw;
                data["message"] = json!(wire);
                plan.put(&mut data);
                self.save_schedule(Some(&row.id), &data)
            }
            Request::Cancel(row) => {
                let current = self.fresh_schedule(team, &row)?;
                self.cancel_schedule(&current)?;
                Ok(Reply::Removed(current.id))
            }
            Request::SendNow(row) => self.deliver_schedule(team, &row),
        }
    }
    fn scheduled_list(&self, team: &str) -> Result<Vec<Row>> {
        let raw = response(self.get(&format!(
            "posts/scheduled/team/{team}?includeDirectChannels=true"
        )))?;
        if raw.get(team).is_none() {
            return Err(BAD);
        }
        let mut ids = HashSet::new();
        let mut rows = Vec::new();
        for group in [&raw[team], &raw["directChannels"]] {
            if group.is_null() {
                continue;
            }
            for data in group.as_array().ok_or(BAD)? {
                let row = Row::parse(data, &self.me)?;
                if !ids.insert(row.id.clone()) {
                    return Err(BAD);
                }
                rows.push(row);
            }
        }
        rows.sort_by(|a, b| {
            a.plan
                .millis
                .cmp(&b.plan.millis)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(rows)
    }
    fn fresh_schedule(&self, team: &str, old: &Row) -> Result<Row> {
        self.scheduled_list(team)?
            .into_iter()
            .find(|r| r.same(old))
            .ok_or(CHANGED)
    }
    fn schedule_text(&self, draft: &Draft, plan: &Plan) -> Result<String> {
        plan.validate(self, !draft.files.is_empty())?;
        if draft.body.trim().is_empty() && draft.files.is_empty() {
            return Err("Write a message or attach a file");
        }
        if draft.body.trim_start().starts_with('/') {
            return Err("Slash commands cannot be scheduled");
        }
        let wire = Quote::wire(draft.quote.as_deref(), &draft.body);
        if !self.config.fits(&wire) {
            return Err("Message exceeds the server limit");
        }
        Ok(wire)
    }
    fn schedule_draft(&self, slot: &str, draft: &mut Draft, plan: &Plan) -> Result<Reply> {
        let (channel, root) = address(slot)?;
        if let Some(problem) = draft.priority.problem(&self.config, root, &draft.body) {
            return Err(problem);
        }
        let wire = self.schedule_text(draft, plan)?;
        self.prepare_files(
            channel,
            &mut draft.files,
            &crate::transfer::Control::default(),
        )?;
        let files: Vec<_> = draft.files.iter().map(|f| &f.id).collect();
        let mut data = json!({"user_id":self.me,"channel_id":channel,"root_id":root,"message":wire,"props":{},"file_ids":files});
        if let Some(q) = &draft.quote {
            data["props"][PROPERTY] = json!(q.id);
        }
        if draft.priority.active() {
            data["priority"] = draft.priority.json();
            // The scheduled job requires both booleans, including false.
            data["priority"]["persistent_notifications"] = json!(draft.priority.persistent);
        }
        plan.put(&mut data);
        plan.validate(self, !files.is_empty())?;
        self.save_schedule(None, &data)
    }
    fn save_schedule(&self, id: Option<&str>, data: &Value) -> Result<Reply> {
        let request = id.map_or_else(
            || self.request(Method::POST, "posts/schedule"),
            |id| self.request(Method::PUT, &format!("posts/schedule/{id}")),
        );
        let raw = request.json(data).send().map_err(|_| AMBIGUOUS)?;
        if raw.status().is_client_error() {
            return Err("Scheduled message rejected. Check permissions and time.");
        }
        let v = crate::decode_response(raw).map_err(|_| AMBIGUOUS)?;
        let row = Row::parse(&v, &self.me).map_err(|_| AMBIGUOUS)?;
        if id.is_some_and(|id| row.id != id) || !row.matches(data) {
            return Err(AMBIGUOUS);
        }
        Ok(Reply::Saved(Box::new(row)))
    }
    fn cancel_schedule(&self, row: &Row) -> Result<()> {
        let result = response(self.request(Method::DELETE, &format!("posts/schedule/{}", row.id)))?;
        if result["id"] != row.id || result["user_id"] != self.me {
            return Err(AMBIGUOUS);
        }
        Ok(())
    }
    fn deliver_schedule(&self, team: &str, row: &Row) -> Result<Reply> {
        if !row.immediate() {
            return Err("Only future, one-time messages can be sent now");
        }
        let row = self.fresh_schedule(team, row)?;
        if !row.immediate() {
            return Err(CHANGED);
        }
        let mut data = json!({"channel_id":row.channel,"root_id":row.root,"message":row.raw["message"],
            "file_ids":row.raw["file_ids"],"props":row.raw["props"],"pending_post_id":pending_id(&self.me)});
        if row.draft.priority.active() {
            data["metadata"]["priority"] = row.raw["priority"].clone();
        }
        if !self
            .immediate
            .lock()
            .map_err(|_| GUARDED)?
            .insert(row.id.clone())
        {
            return Err(GUARDED);
        }
        let raw = response(self.request(Method::POST, "posts").json(&data))
            .map_err(|_| DELIVERY_UNKNOWN)?;
        let post = Post::parse(&raw);
        if !safe_id(&post.id)
            || post.author != self.me
            || post.channel != row.channel
            || post.root != row.root
            || raw["message"] != data["message"]
        {
            return Err(DELIVERY_UNKNOWN);
        }
        let cancelled = self
            .fresh_schedule(team, &row)
            .and_then(|current| self.cancel_schedule(&current))
            .is_ok();
        Ok(Reply::Sent {
            id: row.id,
            post: Box::new(post),
            cancelled,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Capabilities, Command, Level,
        fixture::{self, Exchange},
    };
    const LIST: &str = "posts/scheduled/team/team?includeDirectChannels=true";
    const ONE: &str = "posts/schedule/first";
    const START: i64 = 4_000_000_000_000;
    fn plan() -> Plan {
        Plan {
            millis: START,
            weekly: None,
        }
    }
    fn config() -> Value {
        json!({"ScheduledPosts":"true","FeatureFlagRecurringScheduledPosts":"true","PostPriority":true,"PostAcknowledgements":true,"MaxPostSize":"64"})
    }
    fn enable(s: &mut Session) {
        s.config = Capabilities::parse(&config(), "");
    }
    fn raw() -> Value {
        json!({"id":"first","user_id":"reader","channel_id":"channel","root_id":"","message":"Team update","scheduled_at":START,
            "file_ids":[],"props":{},"update_at":10,"create_at":1,"repeat_type":"","repeat_timezone":""})
    }
    #[test]
    fn protected_schedules_are_never_converted_to_ordinary_posts() {
        let mut v = raw();
        v["type"] = json!("burn_on_read");
        assert!(Row::parse(&v, "reader").is_err());
    }
    fn listed(raw: &Value) -> Exchange {
        Exchange::new("GET", LIST, json!({"team":[raw],"directChannels":null}))
    }
    fn job(s: &Session, req: Request) -> Result<Reply> {
        match s.execute(Command::Schedule("team".into(), 41, req))? {
            Event::Schedule(team, 41, reply) if team == "team" => reply,
            _ => Err("Wrong account schedule ticket"),
        }
    }
    #[test]
    fn exact_seconds_and_milliseconds_and_canonical_priority() -> fixture::Test {
        let mut data = raw();
        data["priority"] =
            json!({"priority":"important","requested_ack":true,"persistent_notifications":false});
        let mut input = data.clone();
        for key in ["id", "create_at", "update_at"] {
            input.as_object_mut().ok_or(BAD)?.remove(key);
        }
        fixture::run(
            vec![
                Exchange::new("GET", "config/client?format=old", config()),
                Exchange::new(
                    "GET",
                    "license/client?format=old",
                    json!({"IsLicensed":"true"}),
                ),
                Exchange::new(
                    "POST",
                    "users/reader/posts/id/reminder",
                    json!({"status":"OK"}),
                )
                .expect(json!({"target_time":START/1000})),
                Exchange::new("POST", "posts/schedule", Value::Null)
                    .status(400)
                    .expect(input.clone()),
                Exchange::new("POST", "posts/schedule", json!({"id":"first"}))
                    .expect(input.clone()),
                Exchange::new("POST", "posts/schedule", data).expect(input),
            ],
            |s| {
                assert_eq!(job(s, Request::List).err(), Some(DISABLED));
                s.config = s.configure();
                s.remind("id", START / 1000)?;
                let mut w = Workspace::default();
                w.edit("channel", "Team update".into());
                w.priorities.insert(
                    "channel".into(),
                    Priority {
                        level: Level::Important,
                        ack: true,
                        persistent: false,
                    },
                );
                let draft = w.draft("channel").ok_or(BAD)?;
                let create = || {
                    job(
                        s,
                        Request::Create {
                            slot: "channel".into(),
                            draft: draft.clone(),
                            plan: plan(),
                        },
                    )
                };
                assert!(create().is_err());
                assert_eq!(create().err(), Some(AMBIGUOUS));
                assert!(w.draft("channel").as_ref() == Some(&draft));
                assert!(matches!(create()?,Reply::Saved(r) if r.id=="first"&&r.draft==draft));
                w.edit("channel", "More text".into());
                assert!(!w.scheduled("channel", &draft));
                assert_eq!(w.drafts["channel"], "More text");
                w.edit("channel", "Team update".into());
                assert!(w.scheduled("channel", &draft));
                assert!(w.pending("channel").next().is_none() && w.draft("channel").is_none());
                Ok(())
            },
        )
    }
    #[test]
    fn list_edit_and_cancel_preserve_identity_and_attachments() -> fixture::Test {
        let mut entry = raw();
        entry["priority"] =
            json!({"priority":"important","requested_ack":true,"persistent_notifications":false});
        entry["file_ids"] = json!(["file"]);
        entry["props"] = json!({"original":"keep"});
        entry["root_id"] = json!("parent");
        let mut change = entry.clone();
        change["scheduled_at"] = json!(START + 60000);
        change["message"] = json!("Moved");
        let mut direct = raw();
        direct["id"] = json!("direct");
        direct["channel_id"] = json!("other");
        direct["scheduled_at"] = json!(START - 1);
        let mut parent = raw();
        parent["id"] = json!("second");
        fixture::run(
            vec![
                Exchange::new(
                    "GET",
                    LIST,
                    json!({"team":[entry,parent],"directChannels":[direct]}),
                ),
                listed(&entry),
                Exchange::new("PUT", ONE, change.clone()).expect(change.clone()),
                listed(&change),
                listed(&change),
                Exchange::new("DELETE", ONE, change),
                Exchange::new("GET", LIST, json!({"team":null})),
                Exchange::new("GET", LIST, json!({"team":[entry,entry]})),
                Exchange::new("GET", LIST, json!({"other":[]})),
            ],
            |s| {
                enable(s);
                let Reply::Listed(rows) = job(s, Request::List)? else {
                    return Err(BAD.into());
                };
                assert_eq!(rows[0].id, "direct");
                assert_eq!(count(&rows, "channel", ""), 2);
                assert_eq!(count(&rows, "channel", "parent"), 1);
                assert_eq!(count(&rows, "channel", "another"), 0);
                let original = Box::new(rows[1].clone());
                assert_eq!(original.draft.files[0].id, "file");
                let Reply::Saved(edited) = job(
                    s,
                    Request::Edit {
                        original: original.clone(),
                        body: "Moved".into(),
                        plan: Plan {
                            millis: START + 60000,
                            weekly: None,
                        },
                    },
                )?
                else {
                    return Err(BAD.into());
                };
                assert_eq!(job(s, Request::Cancel(original)).err(), Some(CHANGED));
                assert!(
                    matches!(job(s,Request::Cancel(edited))?,Reply::Removed(id) if id=="first")
                );
                assert!(s.scheduled_list("team")?.is_empty());
                assert_eq!(s.scheduled_list("team").err(), Some(BAD));
                assert_eq!(s.scheduled_list("team").err(), Some(BAD));
                Ok(())
            },
        )
    }
    #[test]
    fn delivery_never_retries_uncertain_posts_or_deletes_them() -> fixture::Test {
        let source = raw();
        let delivered = json!({"id":"newpost","user_id":"reader","channel_id":"channel","message":"Team update","root_id":""});
        for (ok, deleted) in [(true, true), (false, false), (true, false)] {
            let mut script = vec![
                listed(&source),
                Exchange::new("POST", "posts", delivered.clone()).status(if ok {
                    201
                } else {
                    503
                }),
            ];
            if ok {
                script.push(listed(&source));
                script.push(
                    Exchange::new("DELETE", ONE, source.clone()).status(if deleted {
                        201
                    } else {
                        403
                    }),
                );
            }
            script.push(listed(&source));
            fixture::run(script, |s| {
                enable(s);
                let send = || {
                    job(
                        s,
                        Request::SendNow(Box::new(Row::parse(&source, "reader")?)),
                    )
                };
                if ok {
                    assert!(
                        matches!(send()?,Reply::Sent{id,post,cancelled} if id=="first"&&post.id=="newpost"&&cancelled==deleted)
                    );
                } else {
                    assert_eq!(send().err(), Some(DELIVERY_UNKNOWN));
                }
                assert_eq!(send().err(), Some(GUARDED));
                Ok(())
            })?;
        }
        Ok(())
    }
    #[test]
    fn weekly_constraints_quotes_and_invalid_updates() -> fixture::Test {
        let mut record = raw();
        record["repeat_type"] = json!("weekly");
        record["repeat_timezone"] = json!("Europe/Paris");
        let original = Post::parse(
            &json!({"id":"target","channel_id":"channel","message":"How is it going?"}),
        );
        let q = Quote::from_post(&original, "Alex").ok_or(BAD)?;
        record["props"][PROPERTY] = json!("target");
        record["message"] = json!(Quote::wire(Some(&q), "Team update"));
        let mut settings = config();
        settings["MaxPostSize"] = json!("130");
        fixture::run(
            vec![Exchange::new("POST", "posts/schedule", record.clone())],
            |s| {
                let row = Row::parse(&record, "reader")?;
                assert!(!row.immediate() && row.issue().is_none());
                assert!(row.plan.validate(s, false).is_err());
                enable(s);
                assert!(s.deliver_schedule("team", &row).is_err());
                assert!(row.plan.validate(s, true).is_err());
                assert!(
                    Plan {
                        millis: 1,
                        weekly: None
                    }
                    .validate(s, false)
                    .is_err()
                );
                assert!(
                    Plan {
                        millis: START,
                        weekly: Some("Local".into())
                    }
                    .validate(s, false)
                    .is_err()
                );
                for body in ["", "/command", &"🙂".repeat(65)] {
                    assert!(
                        s.schedule_text(
                            &Draft {
                                body: body.into(),
                                ..Draft::default()
                            },
                            &plan()
                        )
                        .is_err()
                    );
                }
                assert!(Row::parse(&record, "intruder").is_err());
                let mut bad = record.clone();
                bad["repeat_type"] = json!("unsupported");
                assert!(Row::parse(&bad, "reader").is_err());
                let mut bad = raw();
                bad["file_ids"] = json!([".."]);
                assert!(Row::parse(&bad, "reader").is_err());
                for code in [
                    "channel_archived",
                    "no_channel_member",
                    "thread_deleted",
                    "channel_not_found",
                    "user_missing",
                    "invalid_post",
                    "other",
                ] {
                    let mut failed = row.clone();
                    failed.error = code.into();
                    assert!(failed.issue().is_some());
                }
                s.config = Capabilities::parse(&settings, "");
                assert!(
                    matches!(job(s,Request::Create{slot:"channel".into(),draft:row.draft,plan:row.plan})?,Reply::Saved(r) if r.draft.quote.as_deref()==Some(&q))
                );
                Ok(())
            },
        )
    }
}
