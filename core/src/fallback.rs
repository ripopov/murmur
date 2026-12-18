//! While authenticated WebSocket delivery is unavailable, fetch changes only
//! for channels with a live view. A slower independent poll refreshes counters
//! without reading history for any other channel.
#[cfg(test)]
mod tests;
use crate::{
    Connection, Event, Memberships, Post, Result, Session, Timeline, alerts::Incoming,
    quote::safe_id,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Intervals {
    posts: u32,
    activity: u32,
}
impl Default for Intervals {
    fn default() -> Self {
        Self::new(5, 300)
    }
}
impl Intervals {
    #[must_use]
    pub const fn new(posts: u32, activity: u32) -> Self {
        Self { posts, activity }
    }
    #[must_use]
    pub fn posts(self) -> u32 {
        self.posts.clamp(1, 86_400)
    }
    #[must_use]
    pub fn activity(self) -> u32 {
        self.activity.clamp(1, 86_400)
    }
}

#[derive(Eq, PartialEq, Hash, Clone)]
enum Target {
    Room(String),
    Counts,
}
type Cursor = (i64, String);

#[derive(Default)]
pub struct Watches(HashMap<Target, Option<Cursor>>);
impl Watches {
    #[must_use]
    pub fn new(catalog_loaded: bool) -> Self {
        let mut watches = Self::default();
        if catalog_loaded {
            watches.0.insert(Target::Counts, None);
        }
        watches
    }

    /// Main timeline, docked thread and detached windows can share a channel.
    /// Never advance a channel cursor from an archive page.
    pub fn include(&mut self, channel: &str, timeline: &Timeline) {
        if !safe_id(channel) {
            return;
        }
        let current = self.0.entry(Target::Room(channel.into())).or_default();
        if !timeline.detached()
            && let Some(p) = timeline.rows.iter().rev().find(|p| safe_id(&p.id))
        {
            advance(current, p);
        }
    }
}

fn advance(cursor: &mut Option<Cursor>, post: &Post) {
    if cursor
        .as_ref()
        .is_none_or(|(time, id)| (post.time, &post.id) > (*time, id))
    {
        *cursor = Some((post.time, post.id.clone()));
    }
}

struct Slot {
    next: Instant,
    active: Option<Arc<()>>,
    cursor: Option<Cursor>,
    initialized: bool,
    rebase: bool,
}

#[derive(Default)]
pub struct Poller {
    epoch: Option<u64>,
    slots: HashMap<Target, Slot>,
}

pub struct Request {
    owner: Weak<()>,
    epoch: u64,
    target: Target,
    after: Option<String>,
}

pub struct Reply {
    request: Request,
    result: Result<Update>,
}

enum Update {
    Messages(Vec<(Post, Option<Incoming>)>),
    Counts(Memberships),
}

impl Request {
    fn fetch(&self, session: &Session) -> Result<Update> {
        if self.owner.strong_count() == 0
            || session.http.connection().offline_epoch() != Some(self.epoch)
        {
            return Err("Polling stopped");
        }
        let Target::Room(channel) = &self.target else {
            return session.activity_counts().map(Update::Counts);
        };
        let cursor = self.after.as_deref().map(|id| ("after", id));
        let page = session.post_page(channel, false, cursor)?;
        let mut messages = vec![];
        for p in crate::posts::posts(&page)? {
            if p.channel != *channel || !safe_id(&p.id) || self.after.as_ref() == Some(&p.id) {
                continue;
            }
            let raw = &page["posts"][&p.id];
            if raw["id"] != p.id || raw["delete_at"].as_i64().is_some_and(|time| time > 0) {
                continue;
            }
            let alert = (!p.authored_by(&session.me))
                .then(|| Incoming::parse(&serde_json::Value::Null, raw, &p, &session.me));
            messages.push((p, alert));
        }
        Ok(Update::Messages(messages))
    }

    pub(super) fn execute(self, session: &Session) -> Reply {
        Reply {
            result: self.fetch(session),
            request: self,
        }
    }
}

impl Poller {
    /// An obsolete queued request is invalidated as soon as its last subscriber
    /// leaves. The same guard rejects a late response after a close and reopen.
    pub fn due(
        &mut self,
        link: &Connection,
        watches: &Watches,
        intervals: Intervals,
        now: Instant,
    ) -> Vec<Request> {
        let epoch = link.offline_epoch();
        if self.epoch != epoch {
            self.slots.clear();
            self.epoch = epoch;
        }
        self.slots.retain(|key, _| watches.0.contains_key(key));
        let Some(epoch) = epoch else { return vec![] };
        let mut requests = Vec::new();
        for (target, newest) in &watches.0 {
            let counts = *target == Target::Counts;
            let seconds = if counts {
                intervals.activity()
            } else {
                intervals.posts()
            };
            let period = Duration::from_secs(u64::from(seconds));
            let slot = self.slots.entry(target.clone()).or_insert_with(|| Slot {
                next: if counts { now + period } else { now },
                active: None,
                cursor: newest.clone(),
                initialized: newest.is_some(),
                rebase: false,
            });
            if slot.active.is_some() || slot.next > now {
                continue;
            }
            if !slot.initialized && newest.is_some() {
                slot.cursor.clone_from(newest);
                slot.initialized = true;
            }
            let owner = Arc::new(());
            requests.push(Request {
                owner: Arc::downgrade(&owner),
                epoch,
                target: target.clone(),
                after: if slot.rebase {
                    None
                } else {
                    slot.cursor.as_ref().map(|(_, id)| id.clone())
                },
            });
            slot.active = Some(owner);
            slot.next = now + period;
        }
        requests
    }

    pub fn finish(
        &mut self,
        reply: Reply,
        link: &Connection,
        watches: &Watches,
        members: &mut Memberships,
    ) -> Vec<Event> {
        let req = reply.request;
        let Some(slot) = self.slots.get_mut(&req.target) else {
            return vec![];
        };
        if !slot
            .active
            .as_ref()
            .is_some_and(|active| req.owner.ptr_eq(&Arc::downgrade(active)))
        {
            return vec![];
        }
        slot.active = None;
        if link.offline_epoch() != Some(req.epoch) || !watches.0.contains_key(&req.target) {
            self.slots.remove(&req.target);
            return vec![];
        }
        match (req.target, reply.result) {
            (Target::Room(channel), Ok(Update::Messages(rows))) => {
                slot.messages(link, channel, rows)
            }
            (Target::Counts, Ok(Update::Counts(rows))) => counters(rows, watches, members),
            // The previous cursor may have been deleted. A new snapshot can
            // also recover from transient errors without declaring it all new.
            (_, Err(_)) => {
                slot.rebase = true;
                vec![]
            }
            _ => vec![],
        }
    }
}

fn counters(rows: Memberships, watches: &Watches, members: &mut Memberships) -> Vec<Event> {
    let mut updates = vec![];
    for (id, row) in rows {
        let Some(existing) = members.get_mut(&id) else {
            continue;
        };
        if watches.0.contains_key(&Target::Room(id.clone()))
            || row.last_post < existing.last_post
            || row.last_viewed < existing.last_viewed
        {
            continue;
        }
        if row.last_post != existing.last_post
            || row.last_viewed != existing.last_viewed
            || row.unread != existing.unread
            || row.mentions != existing.mentions
        {
            existing.last_post = row.last_post;
            existing.last_viewed = row.last_viewed;
            updates.push(Event::Counts(id, row.unread, row.mentions));
        }
    }
    updates
}

impl Slot {
    fn messages(
        &mut self,
        link: &Connection,
        channel: String,
        rows: Vec<(Post, Option<Incoming>)>,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut posts = Vec::new();
        let before = self.cursor.clone();
        for (post, alert) in rows {
            let newer = before
                .as_ref()
                .is_none_or(|(time, id)| (post.time, &post.id) > (*time, id));
            if link.fresh(&post.id)
                && self.initialized
                && newer
                && let Some(alert) = alert
            {
                events.push(Event::Activity(Box::new(alert)));
            }
            advance(&mut self.cursor, &post);
            posts.push(post);
        }
        self.initialized = true;
        self.rebase = false;
        if !posts.is_empty() {
            events.push(Event::Posts(channel, posts));
        }
        events
    }
}
