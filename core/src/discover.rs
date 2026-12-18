//! Server-scoped channel and conversation discovery. Only explicit actions
//! create or join rooms. Reads use independent tickets and can be retired.
mod channels;
pub mod chats;
mod pages;
use crate::{Command, Event, Result, Session};
pub(crate) use channels::restricted;
pub use channels::{Channel, Creation};
pub use pages::Pages;
use pages::{Batch, Ticket};
use std::ops::Range;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Public,
    Archived,
}

#[derive(Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub hide_joined: bool,
    pub include_archived: bool,
}

#[derive(Clone)]
enum Action {
    Fetch {
        source: Source,
        term: String,
        ticket: Ticket,
    },
    Find {
        term: String,
        ticket: Ticket,
    },
    Roster {
        room: String,
        slug: String,
    },
    Start(Vec<String>),
    Join(String),
    Create(Creation),
}

#[derive(Clone)]
pub struct Request {
    id: Uuid,
    team: String,
    action: Action,
}
pub enum Reply {
    Channels {
        source: Source,
        ticket: Ticket,
        data: Result<Batch<Channel>>,
    },
    Chats(chats::Update),
    Opened(Uuid, Result<String>),
}
impl Request {
    fn new(team: &str, action: Action) -> Self {
        Self {
            id: Uuid::new_v4(),
            team: team.into(),
            action,
        }
    }
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }
    #[must_use]
    pub fn command(self) -> Command {
        Command::Discover(Box::new(self))
    }
    pub(crate) fn execute(&self, s: &Session) -> Event {
        let reply = match &self.action {
            Action::Fetch {
                source,
                term,
                ticket,
            } => Reply::Channels {
                source: *source,
                ticket: *ticket,
                data: s.discover_channels(&self.team, *source, term, ticket.page),
            },
            Action::Find { term, ticket } => Reply::Chats(chats::Update::People(
                *ticket,
                s.find_people(term, ticket.page),
            )),
            Action::Roster { room, slug } => Reply::Chats(chats::Update::Group(
                self.id,
                room.clone(),
                s.group_ids(room, slug),
            )),
            Action::Start(ids) => Reply::Opened(self.id, s.direct(ids)),
            Action::Join(id) => Reply::Opened(self.id, s.join_public(&self.team, id)),
            Action::Create(form) => Reply::Opened(self.id, s.create_room(&self.team, form)),
        };
        Event::Discovered(Box::new(reply))
    }
}

pub struct Channels {
    team: String,
    source: Source,
    main: Pages<Channel>,
    query: String,
    results: Pages<Channel>,
}
impl Channels {
    #[must_use]
    pub fn new(team: &str, source: Source) -> Self {
        Self {
            team: team.into(),
            source,
            main: Pages::default(),
            query: String::new(),
            results: Pages::default(),
        }
    }
    pub fn search(&mut self, term: &str) {
        // Archived channels are paged by the server, filtered in the client.
        if self.source == Source::Archived {
            return;
        }
        let term = term.trim().trim_start_matches('#').to_lowercase();
        if self.query != term {
            self.results = Pages::default();
            self.query = term;
        }
    }
    #[must_use]
    pub const fn current(&self) -> &Pages<Channel> {
        if self.query.is_empty() {
            &self.main
        } else {
            &self.results
        }
    }
    const fn active(&mut self) -> &mut Pages<Channel> {
        if self.query.is_empty() {
            &mut self.main
        } else {
            &mut self.results
        }
    }
    pub fn retry(&mut self) {
        self.active().retry();
    }
    fn requests(&self, tickets: Vec<Ticket>) -> Vec<Command> {
        tickets
            .into_iter()
            .map(|ticket| {
                Request::new(
                    &self.team,
                    Action::Fetch {
                        ticket,
                        source: self.source,
                        term: self.query.clone(),
                    },
                )
                .command()
            })
            .collect()
    }
    pub fn demand(&mut self, range: Range<usize>) -> Vec<Command> {
        let tickets = if self.query.is_empty() {
            self.main.reserve(range)
        } else if range.is_empty() {
            vec![]
        } else {
            self.results.reserve(0..1)
        };
        self.requests(tickets)
    }
    pub fn more(&mut self) -> Vec<Command> {
        let tickets = self.active().reserve_next();
        self.requests(tickets)
    }
    pub fn resolve(&mut self, ticket: Ticket, data: Result<Batch<Channel>>) -> bool {
        if self.main.waiting(ticket) {
            self.main.complete(ticket, data, false)
        } else {
            self.results.complete(ticket, data, true)
        }
    }
    pub fn remove(&mut self, id: &str) {
        self.main.retain(|c| c.item.id != id);
        self.results.retain(|c| c.item.id != id);
    }
    /// # Errors
    /// The selected channel is no longer available for an ordinary join.
    pub fn join(&self, id: &str) -> Result<Request> {
        if self.source != Source::Public
            || !self
                .current()
                .rows()
                .any(|c| c.item.id == id && c.joinable())
        {
            return Err("Select an available public channel.");
        }
        Ok(Request::new(&self.team, Action::Join(id.into())))
    }
    /// # Errors
    /// The new channel fields do not meet Mattermost's naming rules.
    pub fn create(&self, form: Creation) -> Result<Request> {
        form.validate()?;
        Ok(Request::new(&self.team, Action::Create(form)))
    }
}

#[cfg(test)]
pub(crate) mod tests;
