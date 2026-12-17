//! Followed threads have independent cursors, counts and read progress.
use crate::{
    Direction, Event, HistoryQuery, Membership, Page, Post, Result, Session, field, posts, response,
};
use reqwest::Method;
use serde_json::Value;

#[derive(Clone)]
pub enum ThreadAction {
    List { before: String, unread: bool },
    Follow(String, bool),
    Inspect(String),
    ReadAll,
}

#[derive(Clone)]
pub struct Thread {
    pub root: Post,
    pub replies: u64,
    pub state: Membership,
    pub participants: Vec<String>,
}
impl Thread {
    fn parse(row: &Value) -> Option<Self> {
        let post = Post::parse(&row["post"]);
        if post.id.is_empty()
            || row["id"] != post.id
            || row["delete_at"].as_i64().unwrap_or_default() > 0
        {
            return None;
        }
        Some(Self {
            root: post,
            replies: row["reply_count"].as_u64().unwrap_or_default(),
            participants: row["participants"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|user| field(user, "id"))
                .collect(),
            state: Membership {
                unread: row["unread_replies"].as_u64().unwrap_or_default(),
                mentions: row["unread_mentions"].as_u64().unwrap_or_default(),
                last_post: row["last_reply_at"].as_i64().unwrap_or_default(),
                last_viewed: row["last_viewed_at"].as_i64().unwrap_or_default(),
                ..Membership::default()
            },
        })
    }
}
#[derive(Default)]
pub struct Threads {
    pub rows: Vec<Thread>,
    pub unread: u64,
    pub mentions: u64,
    pub more: bool,
    pub only_unread: bool,
    pub before: String,
}
impl Threads {
    /// A page cursor belongs to one list and filter.
    pub fn merge(&mut self, mut page: Self) {
        if page.before.is_empty() {
            *self = page;
        } else if self.only_unread == page.only_unread
            && self.rows.last().is_some_and(|t| t.root.id == page.before)
        {
            page.rows
                .retain(|row| !self.rows.iter().any(|t| t.root.id == row.root.id));
            self.more = page.more && !page.rows.is_empty();
            self.rows.extend(page.rows);
            self.unread = page.unread;
            self.mentions = page.mentions;
        }
    }
    #[must_use]
    pub fn find(&self, root: &str) -> Option<&Thread> {
        self.rows.iter().find(|t| t.root.id == root)
    }
    #[must_use]
    pub fn next(&self) -> Option<ThreadAction> {
        if !self.more {
            return None;
        }
        Some(ThreadAction::List {
            before: self.rows.last()?.root.id.clone(),
            unread: self.only_unread,
        })
    }
}

pub fn route(team: &str) -> String {
    format!("users/me/teams/{team}/threads")
}
pub fn collapsed(config: &str, preference: &str) -> bool {
    match config {
        "always_on" => true,
        "default_on" => preference != "off",
        "default_off" => preference == "on",
        _ => false,
    }
}
impl Session {
    pub(super) fn collapsed_threads(&self) -> bool {
        let config = response(self.get("config/client?format=old")).unwrap_or_default();
        let kind = field(&config, "CollapsedThreads");
        let value = if matches!(kind.as_str(), "default_on" | "default_off") {
            let pref =
                response(self.get("users/me/preferences/display_settings/collapsed_reply_threads"))
                    .unwrap_or_default();
            field(&pref, "value")
        } else {
            String::new()
        };
        collapsed(&kind, &value)
    }
    pub(super) fn threads(&self, team: String, action: ThreadAction) -> Result<Event> {
        let path = route(&team);
        match action {
            ThreadAction::Inspect(root) => {
                let r = self
                    .get(&format!("{path}/{root}"))
                    .send()
                    .map_err(|_| "Cannot reach server")?;
                let row = if r.status() == reqwest::StatusCode::NOT_FOUND {
                    None
                } else {
                    Some(Box::new(
                        Thread::parse(&crate::decode_response(r)?).ok_or("Malformed thread")?,
                    ))
                };
                return Ok(Event::ThreadState(team, root, row));
            }
            ThreadAction::List { before, unread } => {
                let mut request = self
                    .get(&path)
                    .query(&[("per_page", "50"), ("extended", "false")])
                    .query(&[("unread", unread)]);
                if !before.is_empty() {
                    request = request.query(&[("before", &before)]);
                }
                let data = response(request)?;
                let rows: Vec<_> = data["threads"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Thread::parse)
                    .collect();
                return Ok(Event::Threads(
                    team,
                    Threads {
                        more: rows.len() >= 50,
                        rows,
                        only_unread: unread,
                        before,
                        unread: data["total_unread_threads"].as_u64().unwrap_or_default(),
                        mentions: data["total_unread_mentions"].as_u64().unwrap_or_default(),
                    },
                ));
            }
            ThreadAction::Follow(root, enable) => {
                response(self.request(
                    if enable { Method::PUT } else { Method::DELETE },
                    &format!("{path}/{root}/following"),
                ))?;
                return Ok(Event::Followed(team, root, enable));
            }
            ThreadAction::ReadAll => {
                response(self.request(Method::PUT, &format!("{path}/read")))?;
            }
        }
        Ok(Event::ThreadsChanged(team))
    }
    fn thread_chunk(
        &self,
        q: &HistoryQuery,
        up: bool,
        cursor: Option<(i64, &str)>,
    ) -> Result<(Vec<Post>, bool)> {
        let mut req = self.get(&format!("posts/{}/thread", q.root)).query(&[
            ("direction", if up { "up" } else { "down" }),
            ("perPage", "100"),
        ]);
        if let Some((at, id)) = cursor {
            req = req.query(&[("fromCreateAt", at)]);
            if !id.is_empty() {
                req = req.query(&[("fromPost", id)]);
            }
        }
        let v = response(req)?;
        let mut rows = posts::posts(&v)?;
        let root = &q.root;
        rows.retain(|p| {
            p.channel == q.channel && (&p.id == root || &p.root == root) && !p.id.is_empty()
        });
        let more = v["has_next"].as_bool().unwrap_or(rows.len() >= 100);
        Ok((rows, more))
    }
    pub(super) fn thread_history(&self, q: &HistoryQuery) -> Result<Page> {
        let up = matches!(q.direction, Direction::Latest | Direction::Before(_));
        let mut focus = None;
        let cursor = match &q.direction {
            Direction::Unread(at) if *at > 0 => Some((*at, "")),
            Direction::Latest | Direction::Unread(_) => None,
            Direction::After(id) | Direction::Before(id) | Direction::Around(id) => {
                let row = Post::parse(&response(self.get(&format!("posts/{id}")))?);
                let root = &q.root;
                if row.channel != q.channel || (&row.root != root && &row.id != root) {
                    return Err("Post is unavailable in this thread");
                }
                let at = row.time;
                if matches!(q.direction, Direction::Around(_)) {
                    focus = Some(row);
                }
                Some((at, id.as_str()))
            }
        };
        let (mut posts, more) = self.thread_chunk(q, up, cursor)?;
        let mut beginning = if up { !more } else { cursor.is_none() };
        let end = if up { cursor.is_none() } else { !more };
        if focus.is_some() || matches!(q.direction,Direction::Unread(at) if at>0) {
            let (mut previous, older) = self.thread_chunk(q, true, cursor)?;
            beginning = !older;
            posts.extend(focus);
            posts.append(&mut previous);
        }
        let parent = posts.iter().find(|p| p.id == q.root).cloned();
        posts.retain(|p| p.root == q.root);
        posts.sort_by(|a, b| (a.time, &a.id).cmp(&(b.time, &b.id)));
        posts.dedup_by(|a, b| a.id == b.id);
        Ok(Page {
            posts,
            beginning,
            end,
            parent,
        })
    }
}
#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{Command, Reading, Timeline, Workspace, outgoing};
    use serde_json::json;
    #[test]
    fn configuration_and_queue_overlap() -> Result<()> {
        assert!(collapsed("always_on", "off"));
        assert!(!collapsed("disabled", "on"));
        assert!(collapsed("default_on", ""));
        assert!(!collapsed("default_on", "off"));
        assert!(collapsed("default_off", "on"));
        assert!(Thread::parse(&json!({"id":"abc","post":{"id":"other"}})).is_none());
        let make = |id: &str| {
            Thread::parse(&json!({"id":id,"post":{"id":id},"participants":[{"id":"a"}]}))
                .ok_or("thread")
        };
        let mut threads = Threads::default();
        assert!(threads.next().is_none());
        threads.merge(Threads {
            rows: vec![make("a")?],
            more: true,
            ..Threads::default()
        });
        assert!(matches!(threads.next(),Some(ThreadAction::List{before,..}) if before=="a"));
        for cursor in ["different", "a"] {
            threads.merge(Threads {
                rows: vec![make("a")?, make("b")?],
                before: cursor.into(),
                more: false,
                ..Threads::default()
            });
            assert_eq!(threads.rows.len(), if cursor == "a" { 2 } else { 1 });
        }
        let mut state = Workspace::default();
        let reply = Workspace::slot("channel", "thread");
        state.edit("channel", "parent text".into());
        state.edit(&reply, "thread text".into());
        assert_eq!(state.drafts["channel"], "parent text");
        assert_ne!(Workspace::slot("other", "thread"), reply);
        assert!(state.has_draft("channel"));
        state.edit("channel", String::new());
        assert!(state.has_draft("channel"));
        Ok(())
    }
    pub fn exercise(s: &Session, team: &str, p: &Post) -> Result<()> {
        let run = |op| s.execute(Command::Threads(team.into(), op));
        let queue = || match run(ThreadAction::List {
            before: String::new(),
            unread: false,
        })? {
            Event::Threads(_, list) => Ok(list),
            _ => Err("threads"),
        };
        let mut replies = vec![];
        for n in 0..4 {
            let mut post = outgoing(
                p.channel.clone(),
                s.me.clone(),
                format!("Reply {n}"),
                p.id.clone(),
            );
            s.send(&mut post)?;
            assert_eq!(post.root, p.id);
            replies.push(post);
        }
        run(ThreadAction::Follow(p.id.clone(), true))?;
        assert!(
            matches!(run(ThreadAction::Inspect(p.id.clone()))?, Event::ThreadState(_,_,Some(row)) if row.replies==4)
        );
        let threads = queue()?;
        let entry = threads.find(&p.id).ok_or("missing followed thread")?;
        assert_eq!(entry.replies, 4);
        assert_eq!(entry.root.channel, p.channel);
        assert!(
            matches!(s.execute(Command::Parent(p.id.clone()))?,Event::Parent(row) if row.replies==4)
        );
        let mut history = Timeline::default();
        let mut page = |d| {
            let Event::History(q, page) = s.execute(history.request_in(&p.channel, &p.id, d))?
            else {
                return Err("thread page");
            };
            let data = page?;
            let n = data.posts.len();
            history.apply(&q, Ok(data))?;
            Ok(n)
        };
        assert_eq!(page(Direction::Latest)?, 4);
        assert_eq!(page(Direction::Before(replies[2].id.clone()))?, 2);
        assert_eq!(page(Direction::After(replies[1].id.clone()))?, 2);
        assert_eq!(page(Direction::Around(replies[1].id.clone()))?, 4);
        assert!(page(Direction::Unread(replies[0].time))? >= 3);
        assert_eq!(page(Direction::Unread(0))?, 4);
        assert_eq!(history.parent.as_ref().map(|r| &r.id), Some(&p.id));
        let mut reader = Reading::thread(team.into(), p.id.clone());
        let unread = reader.mark_unread(&replies[1]);
        let Event::Marked(m, result) = s.execute(unread)? else {
            return Err("thread unread");
        };
        let at = result?;
        assert!(reader.confirm(&m, Ok(at), false));
        let membership = Membership {
            last_viewed: at,
            unread: 2,
            ..Membership::default()
        };
        let mark = reader
            .visible(&history, &membership, &[1, 2, 3])
            .ok_or("visible reply")?;
        let Event::Marked(_, ack) = s.execute(mark)? else {
            return Err("thread read");
        };
        assert!(ack? >= replies[3].time);
        run(ThreadAction::ReadAll)?;
        run(ThreadAction::Follow(p.id.clone(), false))?;
        assert!(queue()?.find(&p.id).is_none());
        assert!(matches!(
            run(ThreadAction::Inspect(p.id.clone()))?,
            Event::ThreadState(_, _, None)
        ));
        Ok(())
    }
}
