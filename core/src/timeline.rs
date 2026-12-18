//! A bounded, cursor-paged timeline. History pages are valid only in the
//! view that requested them. Live mutations take precedence over snapshots.
use crate::{Command, Post, Result, Session, posts, response};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;
#[derive(Default)]
pub struct Timeline {
    pub parent: Option<Post>,
    pub rows: Vec<Post>,
    deleted: HashMap<String, i64>,
    provisional: std::collections::HashSet<String>,
    detached: bool,
    beginning: bool,
    token: Uuid,
    loading: bool,
    arrivals: HashSet<String>,
}
impl Post {
    // An in-flight page must not restore withheld content. Always accept
    // newly reported restrictions, even without an updated server timestamp.
    fn supersedes(&self, old: &Self) -> bool {
        if self.protected() != old.protected() {
            return self.protected();
        }
        if self.burn.is_some() != old.burn.is_some() {
            return self.burn.is_none();
        }
        self.revision >= old.revision
    }
}
impl Timeline {
    /// Extend the window towards the past without displacing its oldest rows
    /// with incoming messages. Ignore responses for a superseded cursor.
    pub fn prepend(&mut self, cursor: &str, posts: Vec<Post>) {
        if self
            .rows
            .iter()
            .find(|p| !p.id.is_empty())
            .is_none_or(|p| p.id != cursor)
        {
            return;
        }
        self.beginning = posts.len() < 100;
        for post in posts {
            self.insert(post, true);
        }
    }
    #[must_use]
    pub const fn detached(&self) -> bool {
        self.detached
    }
    #[must_use]
    pub fn can_prepend(&self) -> bool {
        !self.beginning && self.rows.iter().any(|r| !r.id.is_empty())
    }
    pub fn latest(&mut self) {
        self.rows.retain(|p| p.id.is_empty());
        self.detached = false;
        self.beginning = false;
    }
    pub fn seed(&mut self, posts: &[Post]) {
        for post in posts {
            self.insert(post.clone(), false);
            self.provisional.insert(post.id.clone());
        }
    }
    pub(crate) fn provisional(&self, id: &str) -> bool {
        self.provisional.contains(id)
    }
    pub fn discard_snapshot(&mut self) {
        self.rows.retain(|p| !self.provisional.contains(&p.id));
        self.provisional.clear();
    }
    pub fn merge(&mut self, post: Post) {
        if self.loading && !post.id.is_empty() {
            self.arrivals.insert(post.id.clone());
        }
        self.provisional.remove(&post.id);
        self.insert(post, false);
    }
    fn insert(&mut self, mut post: Post, older: bool) {
        if self.deleted.contains_key(&post.id)
            || (post.id.is_empty()
                && self
                    .rows
                    .iter()
                    .any(|p| !p.id.is_empty() && p.same_send(&post)))
        {
            return;
        }
        if !post.id.is_empty() && !post.pending.is_empty() {
            self.rows
                .retain(|p| !p.id.is_empty() || !p.same_send(&post));
        }
        if let Some(old) = self.rows.iter_mut().find(|p| {
            if post.id.is_empty() {
                p.id.is_empty() && p.same_send(&post)
            } else {
                p.id == post.id
            }
        }) {
            if let (Some(next), Some(previous)) = (post.burn.as_mut(), old.burn.as_mut()) {
                next.merge(previous);
                previous.merge(next);
            }
            if post.supersedes(old) {
                *old = post;
            }
        } else {
            if self.detached && !older && !post.id.is_empty() {
                return;
            }
            self.rows.push(post);
        }
        self.rows
            .sort_by(|a, b| (a.time, &a.id).cmp(&(b.time, &b.id)));
        if self.rows.len() > 500 {
            self.detached |= older;
            let discard = if self.detached {
                self.rows.iter().rposition(|p| !p.id.is_empty())
            } else {
                self.beginning = false;
                self.rows.iter().position(|p| !p.id.is_empty())
            };
            if let Some(i) = discard {
                self.rows.remove(i);
            }
        }
    }
    pub fn delete(&mut self, post: &Post) {
        if post.deleted() {
            if let Some(row) = self
                .rows
                .iter_mut()
                .find(|r| r.id == post.id && r.channel == post.channel)
            {
                *row = row.deletion(false);
            }
        } else {
            self.rows.retain(|p| p.id != post.id);
        }
        self.deleted.insert(post.id.clone(), post.revision);
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Direction {
    Latest,
    Unread(i64),
    Before(String),
    After(String),
    Around(String),
}

pub struct HistoryQuery {
    token: Uuid,
    pub root: String,
    pub channel: String,
    pub direction: Direction,
    through: Option<String>,
}
pub struct Page {
    pub posts: Vec<Post>,
    pub beginning: bool,
    pub end: bool,
    pub parent: Option<Post>,
}
impl Timeline {
    pub fn request(&mut self, channel: &str, direction: Direction) -> Command {
        self.request_in(channel, "", direction)
    }
    pub fn request_in(&mut self, channel: &str, root: &str, direction: Direction) -> Command {
        // Preserve the live viewport on reconnect. An explicit archive jump
        // uses begin() directly and only needs the requested page.
        let mut query = self.begin(channel, root, direction);
        query.through = self
            .rows
            .iter()
            .find(|p| !p.id.is_empty())
            .map(|p| p.id.clone());
        Command::History(query)
    }
    pub(super) fn begin(
        &mut self,
        channel: &str,
        root: &str,
        direction: Direction,
    ) -> HistoryQuery {
        self.token = Uuid::new_v4();
        self.loading = true;
        self.arrivals.clear();
        HistoryQuery {
            root: root.into(),
            direction,
            channel: channel.into(),
            token: self.token,
            through: None,
        }
    }
    #[must_use]
    pub const fn loading(&self) -> bool {
        self.loading
    }
    #[must_use]
    pub fn current(&self, query: &HistoryQuery) -> bool {
        self.token == query.token && self.loading
    }
    /// Reconcile an authoritative range, preserving later WebSocket events and
    /// optimistic rows. A failed request leaves the previous viewport intact.
    ///
    /// # Errors
    /// Propagates a transport error only if it still belongs to this view.
    pub fn apply(&mut self, query: &HistoryQuery, page: Result<Page>) -> Result<bool> {
        if !self.current(query) {
            return Ok(false);
        }
        self.loading = false;
        let page = page?;
        if let Some(parent) = page.parent
            && self
                .parent
                .as_ref()
                .is_none_or(|old| parent.supersedes(old))
        {
            self.parent = Some(parent);
        }
        match &query.direction {
            Direction::Before(cursor) => {
                if self
                    .rows
                    .iter()
                    .find(|p| !p.id.is_empty())
                    .is_none_or(|p| p.id != *cursor)
                {
                    return Ok(false);
                }
                self.prepend(cursor, page.posts);
                self.beginning = page.beginning;
            }
            Direction::After(cursor) => {
                if self
                    .rows
                    .iter()
                    .rev()
                    .find(|p| !p.id.is_empty())
                    .is_none_or(|p| p.id != *cursor)
                {
                    return Ok(false);
                }
                self.detached = false;
                for p in page.posts {
                    self.insert(p, false);
                }
                self.detached = !page.end;
            }
            Direction::Latest | Direction::Around(_) | Direction::Unread(_) => {
                let ids: HashSet<_> = page.posts.iter().map(|p| p.id.as_str()).collect();
                self.rows.retain(|p| {
                    p.id.is_empty()
                        || ids.contains(p.id.as_str())
                        || (page.end && self.arrivals.contains(&p.id))
                });
                self.provisional.clear();
                self.beginning = page.beginning;
                self.detached = false;
                for post in page.posts {
                    self.insert(post, false);
                }
                self.detached = !page.end;
            }
        }
        self.arrivals.clear();
        Ok(true)
    }
    pub fn react(&mut self, id: &str, emoji: String, user: String, add: bool) -> bool {
        let Some(post) = self.rows.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        let reaction = (emoji, user);
        if add && !post.reactions.contains(&reaction) {
            post.reactions.push(reaction);
        } else if !add {
            post.reactions.retain(|r| r != &reaction);
        }
        true
    }
}
impl Session {
    pub(super) fn post_page(
        &self,
        channel: &str,
        collapsed: bool,
        cursor: Option<(&str, &str)>,
    ) -> Result<serde_json::Value> {
        let mut req = self.get(&format!(
            "channels/{channel}/posts?per_page=100&skipFetchThreads=true"
        ));
        req = req.query(&[("collapsedThreads", collapsed)]);
        if let Some(pair) = cursor {
            req = req.query(&[pair]);
        }
        response(req)
    }
    fn batch(
        &self,
        channel: &str,
        collapsed: bool,
        cursor: Option<(&str, &str)>,
    ) -> Result<Vec<Post>> {
        let mut rows = posts::posts(&self.post_page(channel, collapsed, cursor)?)?;
        rows.retain(|p| p.channel == channel && !p.id.is_empty());
        Ok(rows)
    }
    pub(super) fn history_event(&self, query: HistoryQuery) -> crate::Event {
        let page = self.history(&query);
        if let Ok(rows) = &page {
            self.http.connection().remember(rows);
        }
        crate::Event::History(query, page)
    }
    pub(super) fn history(&self, q: &HistoryQuery) -> Result<Page> {
        if !q.root.is_empty() {
            return self.thread_history(q);
        }
        self.channel_history(q, self.config.collapsed)
    }
    pub(super) fn channel_history(&self, q: &HistoryQuery, collapsed: bool) -> Result<Page> {
        let id = &q.channel;
        let mut page = Page {
            posts: vec![],
            beginning: false,
            end: false,
            parent: None,
        };
        match &q.direction {
            Direction::Unread(tail) => {
                let data=response(self.get(&format!("users/me/channels/{id}/posts/unread?limit_after=100&limit_before=30&skipFetchThreads=true")).query(&[("collapsedThreads",collapsed)]))?;
                page.posts = posts::posts(&data)?;
                page.posts.retain(|p| p.channel == *id && !p.id.is_empty());
                page.end = page.posts.last().is_some_and(|p| p.time >= *tail);
                page.beginning = page.posts.len() < 30 && page.end;
            }
            Direction::Latest => {
                page.posts = self.batch(id, collapsed, None)?;
                page.end = true;
                page.beginning = page.posts.len() < 100;
                // Walk backwards to overlap the old viewport. Never join two
                // unrelated ranges, even after an outage of more than 500 posts.
                while !page.beginning
                    && page.posts.len() < 500
                    && q.through
                        .as_ref()
                        .is_some_and(|key| !page.posts.iter().any(|p| p.id == *key))
                {
                    let cursor = &page.posts.first().ok_or("Missing history cursor")?.id;
                    let mut earlier = self.batch(id, collapsed, Some(("before", cursor)))?;
                    if earlier.iter().any(|p| p.id == *cursor) {
                        return Err("History did not advance");
                    }
                    page.beginning = earlier.len() < 100;
                    earlier.append(&mut page.posts);
                    page.posts = earlier;
                }
            }
            Direction::Before(cursor) => {
                page.posts = self.batch(id, collapsed, Some(("before", cursor)))?;
                page.beginning = page.posts.len() < 100;
            }
            Direction::After(cursor) => {
                page.posts = self.batch(id, collapsed, Some(("after", cursor)))?;
                page.end = page.posts.len() < 100;
            }
            Direction::Around(cursor) => {
                let post = Post::parse(&response(self.get(&format!("posts/{cursor}")))?);
                if post.channel != *id || post.id != *cursor {
                    return Err("Post is unavailable in this channel");
                }
                page.posts = self.batch(id, collapsed, Some(("before", cursor)))?;
                page.beginning = page.posts.len() < 100;
                page.posts.push(post);
                let mut later = self.batch(id, collapsed, Some(("after", cursor)))?;
                page.end = later.len() < 100;
                page.posts.append(&mut later);
            }
        }
        Ok(page)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::Event;
    use serde_json::json;
    fn post(n: u64) -> Post {
        Post::parse(&json!({"id":n.to_string(),"create_at":n,"channel_id":"a"}))
    }
    fn page(start: u64, end: u64) -> Page {
        Page {
            posts: (start..end).map(post).collect(),
            beginning: start == 0,
            end: false,
            parent: None,
        }
    }
    fn request(t: &mut Timeline, d: Direction) -> Result<HistoryQuery> {
        let Command::History(req) = t.request("a", d) else {
            return Err("request");
        };
        Ok(req)
    }
    #[test]
    fn reconnect_removes_holes_and_preserves_live_mutations() -> Result<()> {
        let mut t = Timeline::default();
        t.seed(&[post(1), post(2)]);
        let stale = request(&mut t, Direction::Latest)?;
        let current = request(&mut t, Direction::Latest)?;
        assert!(!t.apply(&stale, Err("old request"))?);
        t.merge(post(608));
        t.delete(&post(605));
        let mut fresh = page(107, 607);
        fresh.end = true;
        assert!(t.apply(&current, Ok(fresh))?);
        assert_eq!(t.rows.len(), 500);
        assert_eq!(t.rows[0].id, "107");
        assert!(t.rows.iter().all(|p| p.id != "605"));
        assert!(t.rows.iter().any(|p| p.id == "608"));
        assert!(t.react("608", "heart".into(), "u".into(), true));
        assert!(t.react("608", "heart".into(), "u".into(), true));
        assert_eq!(t.rows[499].reactions.len(), 1);
        assert!(t.react("608", "heart".into(), "u".into(), false));
        assert_eq!(t.rows[499].reactions.len(), 0);
        Ok(())
    }
    #[test]
    fn detached_context_can_step_forward_and_back() -> Result<()> {
        let mut t = Timeline::default();
        let start = request(&mut t, Direction::Around("200".into()))?;
        assert!(t.loading());
        t.apply(&start, Ok(page(100, 300)))?;
        assert!(t.detached());
        let next = request(&mut t, Direction::After("299".into()))?;
        t.apply(&next, Ok(page(300, 400)))?;
        assert_eq!(t.rows[299].id, "399");
        let prev = request(&mut t, Direction::Before("100".into()))?;
        t.apply(&prev, Ok(page(0, 100)))?;
        assert!(!t.can_prepend());
        assert_eq!(t.rows[0].id, "0");
        let old = request(&mut t, Direction::Before("100".into()))?;
        assert!(!t.apply(&old, Ok(page(0, 100)))?);
        assert!(!t.can_prepend());
        let stale = request(&mut t, Direction::After("22".into()))?;
        assert!(!t.apply(&stale, Ok(page(400, 500)))?);
        Ok(())
    }
    pub fn missing_page(s: &Session, p: &Post) -> Result<()> {
        let mut t = Timeline::default();
        t.merge(p.clone());
        for i in 0..103 {
            let mut out = crate::outgoing(
                p.channel.clone(),
                s.me.clone(),
                format!("gap {i}"),
                String::new(),
            );
            s.send(&mut out)?;
        }
        let Event::History(q, page) = s.execute(t.request(&p.channel, Direction::Latest))? else {
            return Err("latest");
        };
        t.apply(&q, page)?;
        assert!(t.rows.iter().any(|r| r.id == p.id));
        assert_eq!(
            t.rows.iter().filter(|r| r.body.starts_with("gap ")).count(),
            103
        );
        assert!(t.rows.windows(2).all(|pair| pair[0].time <= pair[1].time));
        Ok(())
    }
    pub fn exercise(s: &Session, p: &Post) -> Result<()> {
        for direction in [
            Direction::Before(p.id.clone()),
            Direction::After(p.id.clone()),
            Direction::Around(p.id.clone()),
        ] {
            let mut t = Timeline::default();
            let Event::History(query, result) = s.execute(t.request(&p.channel, direction))? else {
                return Err("history");
            };
            let page = result?;
            assert_eq!(
                page.posts.iter().any(|r| r.id == p.id),
                matches!(query.direction, Direction::Around(_))
            );
        }
        Ok(())
    }
}
