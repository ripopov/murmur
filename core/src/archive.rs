//! Archived channels are browsed in an ephemeral, read-only timeline.
//! Resolve the channel before every page. Never join a channel or update a
//! read marker as a side effect of following a permalink.
use crate::{
    Command, Direction, HistoryQuery, Item, Page, Post, Result, Session, Timeline, field,
    quote::safe_id, response,
};

#[derive(Clone)]
pub enum Source {
    Room(String),
    Address { team: String, slug: String },
}
pub struct Topic {
    pub item: Item,
    pub team: String,
    pub archived: bool,
    pub private: bool,
}

pub struct Query {
    target: Source,
    history: HistoryQuery,
}
pub struct Reply {
    history: HistoryQuery,
    result: Result<(Topic, Option<Page>)>,
}

const INVALID: &str = "The archived channel is unavailable.";
impl Source {
    fn resolve(&self, s: &Session) -> Result<Topic> {
        let path = match self {
            Self::Room(id) if safe_id(id) => format!("channels/{id}"),
            Self::Address { team, slug } if safe_id(team) && safe_id(slug) => {
                format!("teams/{team}/channels/name/{slug}?include_deleted=true")
            }
            _ => return Err(INVALID),
        };
        let row = response(s.get(&path))?;
        let team = field(&row, "team_id");
        let item = Item {
            id: field(&row, "id"),
            slug: field(&row, "name"),
            name: field(&row, "display_name"),
        };
        let matches = match self {
            Self::Room(id) => id == &item.id,
            Self::Address { team: t, slug } => t == &team && slug == &item.slug,
        };
        if !matches
            || !safe_id(&team)
            || !safe_id(&item.id)
            || !safe_id(&item.slug)
            || item.name.trim().is_empty()
            || (row["type"] != "O" && row["type"] != "P")
        {
            return Err(INVALID);
        }
        let deleted = row["delete_at"]
            .as_i64()
            .filter(|n| *n >= 0)
            .ok_or(INVALID)?;
        Ok(Topic {
            item,
            team,
            archived: deleted > 0,
            private: row["type"] == "P",
        })
    }
}
impl Query {
    fn load(&mut self, s: &Session) -> Result<(Topic, Option<Page>)> {
        let topic = self.target.resolve(s)?;
        if !topic.archived {
            return Ok((topic, None));
        }
        self.history.channel.clone_from(&topic.item.id);
        let edge = match &self.history.direction {
            Direction::Latest => None,
            Direction::After(id) | Direction::Before(id) if safe_id(id) => Some(id),
            Direction::Around(id) if safe_id(id) => None,
            _ => return Err(INVALID),
        };
        let page = s.channel_history(&self.history, false)?;
        if page
            .posts
            .iter()
            .any(|p| !safe_id(&p.id) || Some(&p.id) == edge)
        {
            return Err("Archived history did not advance.");
        }
        Ok((topic, Some(page)))
    }
    pub(super) fn execute(mut self, s: &Session) -> Box<Reply> {
        let result = self.load(s);
        Box::new(Reply {
            history: self.history,
            result,
        })
    }
}
pub struct Reader {
    source: Source,
    topic: Option<Topic>,
    timeline: Timeline,
    failure: Option<&'static str>,
    focus: String,
}
impl Reader {
    #[must_use]
    pub fn new(source: Source, post: String) -> Self {
        Self {
            source,
            topic: None,
            timeline: Timeline::default(),
            failure: None,
            focus: post,
        }
    }
    #[must_use]
    pub const fn topic(&self) -> Option<&Topic> {
        self.topic.as_ref()
    }
    #[must_use]
    pub fn room(&self) -> Option<&str> {
        match &self.source {
            Source::Room(id) => Some(id),
            Source::Address { .. } => None,
        }
    }
    #[must_use]
    pub fn team(&self) -> Option<&str> {
        match &self.source {
            Source::Room(_) => self.topic.as_ref().map(|t| t.team.as_str()),
            Source::Address { team, .. } => Some(team),
        }
    }
    #[must_use]
    pub const fn loading(&self) -> bool {
        self.timeline.loading()
    }
    #[must_use]
    pub const fn failure(&self) -> Option<&'static str> {
        self.failure
    }
    #[must_use]
    pub fn rows(&self) -> &[Post] {
        &self.timeline.rows
    }
    #[must_use]
    pub fn focus(&self) -> &str {
        &self.focus
    }
    #[must_use]
    pub fn older(&self) -> bool {
        self.timeline.can_prepend()
    }
    #[must_use]
    pub const fn newer(&self) -> bool {
        self.timeline.detached()
    }
    fn request(&mut self, direction: Direction) -> Command {
        self.failure = None;
        let history = self.timeline.begin("", "", direction);
        Command::Archived(Box::new(Query {
            target: self.source.clone(),
            history,
        }))
    }
    pub fn reload(&mut self) -> Command {
        if self.focus.is_empty() {
            self.request(Direction::Latest)
        } else {
            self.request(Direction::Around(self.focus.clone()))
        }
    }
    pub fn latest(&mut self) -> Command {
        self.focus.clear();
        self.reload()
    }
    pub fn jump(&mut self, id: String) -> Command {
        self.focus = id;
        self.reload()
    }
    pub fn page(&mut self, newer: bool) -> Option<Command> {
        if self.loading() {
            return None;
        }
        let d = if newer && self.newer() {
            Direction::After(self.rows().last()?.id.clone())
        } else if !newer && self.older() {
            Direction::Before(self.rows().first()?.id.clone())
        } else {
            return None;
        };
        Some(self.request(d))
    }
    /// Ignore replies from another reader, an earlier jump or a superseded page.
    pub fn accept(&mut self, reply: Reply) -> bool {
        if !self.timeline.current(&reply.history) {
            return false;
        }
        match reply.result {
            Ok((topic, page)) => {
                self.source = Source::Room(topic.item.id.clone());
                self.topic = Some(topic);
                if let Some(page) = page {
                    return self.timeline.apply(&reply.history, Ok(page)) == Ok(true);
                }
                // Restored between requests. The live client handles further navigation.
                self.timeline = Timeline::default();
            }
            Err(error) => {
                // A failed refresh can be a revoked permission. Do not retain
                // private content while waiting for the user to retry.
                self.timeline = Timeline::default();
                self.topic = None;
                self.failure = Some(error);
            }
        }
        true
    }
    pub fn changed(&mut self, p: &Post, deleted: bool) -> bool {
        if self.room() != Some(&p.channel) {
            return false;
        }
        if deleted {
            self.timeline.delete(p);
        } else if self.rows().iter().any(|old| old.id == p.id) {
            self.timeline.merge(p.clone());
        } else {
            return false;
        }
        true
    }
}
#[cfg(test)]
pub(crate) mod tests;
