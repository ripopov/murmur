//! Progress belongs to the lower edge of a confirmed message in the active
//! viewport. Opening a channel, fetching a page and scrolling to a placeholder
//! do not acknowledge anything.
use crate::{Command, Membership, Post, Result, Session, Timeline, response};
use reqwest::Method;
use serde_json::json;
use uuid::Uuid;

pub struct Mark {
    pub channel: String,
    pub time: i64,
    pub next: String,
    pub manual: bool,
    pub thread: Option<(String, String)>,
    token: Uuid,
}
#[derive(Default)]
enum Gate {
    #[default]
    Open,
    WaitForExit,
    WaitForReturn,
}
#[derive(Default)]
pub struct Reading {
    thread: Option<(String, String)>,
    pub boundary: String,
    floor: i64,
    pending: Option<Uuid>,
    gate: Gate,
    observed: Option<(i64, String)>,
}
impl Reading {
    #[must_use]
    pub fn thread(team: String, root: String) -> Self {
        Self {
            thread: Some((team, root)),
            ..Self::default()
        }
    }
    pub fn enter(&mut self, rows: &[Post], member: &Membership) {
        self.floor = self.floor.max(member.last_viewed);
        if self.boundary.is_empty()
            && (member.unread > 0 || member.mentions > 0)
            && let Some(p) = rows
                .iter()
                .find(|p| !p.id.is_empty() && p.time > self.floor)
        {
            self.boundary.clone_from(&p.id);
        }
    }
    // A different session can explicitly rewind an already confirmed boundary.
    // Wait for our own outstanding writes before accepting such rewinds.
    pub fn remote(&mut self, at: i64, rows: &[Post], visible: &[usize]) {
        if self.pending.is_some() || at >= self.floor {
            return;
        }
        self.floor = at;
        self.observed = None;
        self.boundary.clear();
        if let Some((i, p)) = rows
            .iter()
            .enumerate()
            .find(|(_, p)| !p.id.is_empty() && p.time > at)
        {
            self.boundary.clone_from(&p.id);
            self.gate = if visible.contains(&i) {
                Gate::WaitForExit
            } else {
                Gate::WaitForReturn
            };
        } else {
            self.gate = Gate::Open;
        }
    }
    pub fn mark_unread(&mut self, p: &Post) -> Command {
        self.request(p, p.id.clone(), true)
    }
    fn request(&mut self, p: &Post, next: String, manual: bool) -> Command {
        let token = Uuid::new_v4();
        self.pending = Some(token);
        Command::Mark(Mark {
            channel: p.channel.clone(),
            time: p.time,
            next,
            manual,
            thread: self.thread.clone(),
            token,
        })
    }
    /// Input indices are the measured lower edges, in viewport order.
    pub fn visible(
        &mut self,
        history: &Timeline,
        member: &Membership,
        indices: &[usize],
    ) -> Option<Command> {
        if self.pending.is_some()
            || history.loading()
            || (member.unread == 0 && member.mentions == 0)
        {
            return None;
        }
        let rows = &history.rows;
        let edge = indices
            .iter()
            .filter_map(|&i| rows.get(i))
            .any(|p| p.id == self.boundary);
        match self.gate {
            Gate::WaitForExit if edge => return None,
            Gate::WaitForExit => self.gate = Gate::WaitForReturn,
            Gate::WaitForReturn if edge => self.gate = Gate::Open,
            _ => {}
        }
        let newest = indices
            .iter()
            .filter_map(|&i| rows.get(i))
            .filter(|p| !p.id.is_empty() && p.time > member.last_viewed.max(self.floor))
            .max_by_key(|p| (p.time, &p.id))?;
        let key = (newest.time, newest.id.clone());
        if self.observed.as_ref().is_none_or(|old| *old < key) {
            self.observed = Some(key);
        }
        if !matches!(self.gate, Gate::Open) {
            return None;
        }
        let (time, id) = self.observed.as_ref()?;
        let index = rows.iter().position(|p| &p.id == id && p.time == *time)?;
        let post = &rows[index];
        let next = rows[index + 1..].iter().find(|p| !p.id.is_empty());
        if next.is_none() && (history.detached() || member.last_post > post.time) {
            return None;
        }
        Some(self.request(post, next.map_or_else(String::new, |p| p.id.clone()), false))
    }
    pub fn confirm(&mut self, mark: &Mark, result: Result<i64>, on_screen: bool) -> bool {
        if self.pending != Some(mark.token) {
            return false;
        }
        self.pending = None;
        let Ok(at) = result else {
            return false;
        };
        self.observed = None;
        if mark.manual {
            self.floor = at;
            self.boundary.clone_from(&mark.next);
            self.gate = if on_screen {
                Gate::WaitForExit
            } else {
                Gate::WaitForReturn
            };
        } else {
            self.floor = self.floor.max(mark.time).max(at);
        }
        true
    }
}
impl Session {
    pub(super) fn mark(&self, mark: &Mark) -> Result<i64> {
        if let Some((team, root)) = &mark.thread {
            let path = format!("{}/{root}", crate::threads::route(team));
            let (method, suffix) = if mark.manual {
                (Method::POST, format!("set_unread/{}", mark.next))
            } else {
                (Method::PUT, format!("read/{}", mark.time))
            };
            let data = response(self.request(method, &format!("{path}/{suffix}")))?;
            return data["last_viewed_at"]
                .as_i64()
                .ok_or("Missing thread read marker");
        }
        let id = &mark.channel;
        if mark.next.is_empty() {
            // The currently loaded tail may have become stale while this
            // operation waited behind another network request.
            let channel = response(self.get(&format!("channels/{id}")))?;
            if self.last_post(&channel) > mark.time {
                return Err("New messages arrived");
            }
            let reply = response(
                self.request(Method::POST, "channels/members/me/view")
                    .json(&json!({"channel_id":id,"collapsed_threads_supported":self.collapsed})),
            )?;
            return Ok(reply["last_viewed_at_times"][id]
                .as_i64()
                .unwrap_or(mark.time));
        }
        if !mark.manual {
            let member = response(self.get(&format!("channels/{id}/members/me")))?;
            if let Some(at) = member["last_viewed_at"].as_i64()
                && at >= mark.time
            {
                return Ok(at);
            }
        }
        let result = response(
            self.request(
                Method::POST,
                &format!("users/me/posts/{}/set_unread", mark.next),
            )
            .json(&json!({"collapsed_threads_supported":self.collapsed})),
        )?;
        result["last_viewed_at"]
            .as_i64()
            .ok_or("Missing read marker")
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{Direction, Event, outgoing};
    fn row(id: i64) -> Post {
        Post::parse(&json!({"id":id.to_string(),"create_at":id,"channel_id":"c"}))
    }
    fn marker(cmd: Option<Command>) -> Result<Mark> {
        match cmd {
            Some(Command::Mark(m)) => Ok(m),
            _ => Err("missing read request"),
        }
    }
    #[test]
    fn geometry_manual_gate_and_replaced_view() -> Result<()> {
        let mut t = Timeline::default();
        for n in 1..=4 {
            t.merge(row(n));
        }
        t.merge(outgoing(
            "c".into(),
            "m".into(),
            "draft".into(),
            String::new(),
        ));
        let mut r = Reading::default();
        let m = Membership {
            last_viewed: 1,
            unread: 3,
            last_post: 4,
            ..Membership::default()
        };
        r.enter(&t.rows, &m);
        assert_eq!(r.boundary, "2");
        assert!(r.visible(&t, &m, &[0, 4]).is_none());
        let mark = marker(r.visible(&t, &m, &[0, 1, 2]))?;
        assert_eq!(mark.next, "4");
        assert!(r.visible(&t, &m, &[3]).is_none());
        assert!(r.confirm(&mark, Ok(3), false));
        assert!(r.visible(&t, &m, &[0, 1, 2]).is_none());
        let end = marker(r.visible(&t, &m, &[3]))?;
        assert_eq!(end.next, "");
        let manual = marker(Some(r.mark_unread(&t.rows[1])))?;
        assert!(!r.confirm(&end, Ok(4), false));
        assert!(r.confirm(&manual, Ok(1), true));
        assert!(r.visible(&t, &m, &[1, 2]).is_none());
        assert!(r.visible(&t, &m, &[2, 3]).is_none());
        let next = marker(r.visible(&t, &m, &[1]))?;
        assert_eq!(next.time, 4);
        assert!(!r.confirm(&next, Err("offline"), false));
        let newer = Membership {
            last_post: 5,
            ..m.clone()
        };
        assert!(r.visible(&t, &newer, &[3]).is_none());
        let _ = t.request("c", Direction::Latest);
        assert!(r.visible(&t, &m, &[3]).is_none());
        assert!(!Reading::default().confirm(&next, Ok(4), false));
        Ok(())
    }
    #[test]
    fn remote_mark_discards_an_older_high_water() -> Result<()> {
        let mut history = Timeline::default();
        for n in 1..=4 {
            history.merge(row(n));
        }
        let mut reader = Reading::default();
        let mut m = Membership {
            last_viewed: 4,
            last_post: 4,
            ..Membership::default()
        };
        reader.enter(&history.rows, &m);
        reader.remote(2, &history.rows, &[2]);
        m.last_viewed = 2;
        m.unread = 2;
        assert!(reader.visible(&history, &m, &[2, 3]).is_none());
        assert!(reader.visible(&history, &m, &[3]).is_none());
        reader.remote(1, &history.rows, &[3]);
        m.last_viewed = 1;
        assert_eq!(reader.boundary, "2");
        assert_eq!(marker(reader.visible(&history, &m, &[1]))?.next, "3");
        reader.remote(0, &history.rows, &[]);
        assert_eq!(reader.boundary, "2");
        Ok(())
    }
    pub fn exercise(s: &Session, p: &Post) -> Result<()> {
        let mut reader = Reading::default();
        let mark = |cmd| match s.execute(cmd)? {
            Event::Marked(_, at) => at,
            _ => Err("bad mark"),
        };
        let at = mark(reader.mark_unread(p))?;
        assert!(at <= p.time);
        let mut history = Timeline::default();
        let Event::History(query, page) =
            s.execute(history.request(&p.channel, Direction::Unread(p.time)))?
        else {
            return Err("no page");
        };
        assert!(history.apply(&query, page)?);
        assert!(history.rows.iter().any(|row| row.id == p.id));
        let next = history.rows.get(1).ok_or("missing next post")?;
        mark(reader.request(p, next.id.clone(), false))?;
        assert!(mark(reader.request(p, String::new(), false)).is_err());
        let Event::History(latest, page) =
            s.execute(history.request(&p.channel, Direction::Latest))?
        else {
            return Err("no page");
        };
        history.apply(&latest, page)?;
        let last = history.rows.last().ok_or("no unread row")?;
        assert!(mark(reader.request(last, String::new(), false))? >= last.time);
        mark(reader.request(p, last.id.clone(), false))?;
        Ok(())
    }
}
