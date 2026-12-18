//! Selection and conversation discovery are independent of channel invitations.
//! A group result is usable for matching only after its roster has been checked.
mod rows;
mod server;

use super::{Action, Batch, Pages, Request, Ticket};
use crate::{Command, Item, Memberships, Profile, Result, quote::safe_id};
pub use rows::{Entry, Intent, Target};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const MAX: usize = 7;
const WINDOW: usize = 12;
const IN_FLIGHT: usize = 2;
pub enum Update {
    People(Ticket, Result<Batch<Profile>>),
    Group(Uuid, String, Result<Vec<String>>),
}
enum Roster {
    Loading(Uuid),
    Available(Vec<String>),
    Failed(&'static str),
}

pub struct Chats {
    team: String,
    me: String,
    term: String,
    everyone: bool,
    users: Pages<Profile>,
    matches: Pages<Profile>,
    selected: Vec<String>,
    groups: HashMap<String, Roster>,
    /// Double clicking a group can join an existing roster request.
    expanding: Option<String>,
    rejected: Option<String>,
    allowance: usize,
    more_groups: bool,
}
impl Chats {
    #[must_use]
    pub fn new(team: &str, me: &str) -> Self {
        Self {
            team: team.into(),
            me: me.into(),
            term: String::new(),
            everyone: false,
            users: Pages::default(),
            matches: Pages::default(),
            selected: vec![],
            groups: HashMap::new(),
            expanding: None,
            rejected: None,
            allowance: WINDOW,
            more_groups: false,
        }
    }
    #[must_use]
    pub fn participants(&self) -> &[String] {
        &self.selected
    }
    #[must_use]
    pub const fn everyone(&self) -> bool {
        self.everyone
    }
    pub const fn list_people(&mut self, show: bool) {
        self.everyone = show;
    }
    pub fn search(&mut self, term: &str) {
        let term = term.trim().trim_start_matches('@').to_lowercase();
        if self.term != term {
            self.term = term;
            self.matches = Pages::default();
        }
    }
    #[must_use]
    pub const fn people(&self) -> Option<&Pages<Profile>> {
        if !self.term.is_empty() {
            Some(&self.matches)
        } else if self.everyone {
            Some(&self.users)
        } else {
            None
        }
    }
    #[must_use]
    pub fn failure(&self) -> Option<&'static str> {
        self.people().and_then(Pages::failure).or_else(|| {
            self.groups.values().find_map(|r| {
                if let Roster::Failed(e) = r {
                    Some(*e)
                } else {
                    None
                }
            })
        })
    }
    pub fn retry(&mut self) {
        if self.term.is_empty() {
            self.users.retry();
        } else {
            self.matches.retry();
        }
        self.groups.retain(|_, r| !matches!(r, Roster::Failed(_)));
        self.allowance = WINDOW;
        if self.rejected.is_some() {
            self.expanding = self.rejected.take();
        }
    }
    #[must_use]
    pub fn loading(&self) -> bool {
        self.people().is_some_and(Pages::loading)
            || self
                .groups
                .values()
                .any(|r| matches!(r, Roster::Loading(_)))
    }
    #[must_use]
    pub const fn expanding(&self) -> bool {
        self.expanding.is_some()
    }
    #[must_use]
    pub fn more(&self) -> bool {
        self.people().is_some_and(Pages::more) || self.more_groups
    }
    pub fn remove(&mut self, id: &str) {
        self.selected.retain(|p| p != id);
        self.expanding = None;
        self.rejected = None;
    }
    pub fn clear(&mut self) {
        self.selected.clear();
        self.expanding = None;
        self.rejected = None;
    }
    fn add(&mut self, id: &str) {
        // Keep an entire added group visible even when the selection exceeds
        // the size limit. Dropping some of its participants would be unsafe.
        if id != self.me && safe_id(id) && !self.selected.iter().any(|p| p == id) {
            self.selected.push(id.into());
        }
    }
    pub fn select(&mut self, entry: &Entry) -> Option<Command> {
        if self.expanding() || self.selected.len() > MAX || !entry.active {
            return None;
        }
        self.rejected = None;
        match &entry.target {
            Target::Person(id) => self.add(id),
            Target::Group(room) => match self.groups.get(room) {
                Some(Roster::Available(members)) => self.add_group(members.clone()),
                Some(Roster::Loading(_)) => self.expanding = Some(room.clone()),
                Some(Roster::Failed(_)) | None => {
                    self.expanding = Some(room.clone());
                    return Some(self.load_group(room, &entry.slug));
                }
            },
        }
        None
    }
    fn add_group(&mut self, ids: Vec<String>) {
        for id in ids {
            self.add(&id);
        }
    }
    fn load_group(&mut self, id: &str, slug: &str) -> Command {
        let req = Request::new(
            &self.team,
            Action::Roster {
                room: id.into(),
                slug: slug.into(),
            },
        );
        self.groups.insert(id.into(), Roster::Loading(req.id()));
        req.command()
    }
    pub fn resolve(&mut self, update: Update) -> bool {
        match update {
            Update::People(ticket, data) => {
                if self.users.waiting(ticket) {
                    self.users.complete(ticket, data, false)
                } else {
                    self.matches.complete(ticket, data, true)
                }
            }
            Update::Group(id, room, result) => {
                if !matches!(self.groups.get(&room),Some(Roster::Loading(u)) if *u==id) {
                    return false;
                }
                let expand = self.expanding.as_ref() == Some(&room);
                if expand {
                    self.expanding = None;
                }
                let state = match result {
                    Ok(ids) => {
                        if expand {
                            self.add_group(ids.clone());
                        }
                        Roster::Available(ids)
                    }
                    Err(e) => {
                        if expand {
                            self.rejected = Some(room.clone());
                        }
                        Roster::Failed(e)
                    }
                };
                self.groups.insert(room, state);
                true
            }
        }
    }
    /// Only load rosters when filtering by participants, in bounded windows.
    /// The ordinary switcher issues no directory requests.
    pub fn demand(&mut self, rooms: &[Item], members: &Memberships, more: bool) -> Vec<Command> {
        let tickets = if !self.term.is_empty() {
            self.matches.reserve(0..1)
        } else if !self.everyone {
            vec![]
        } else if more {
            self.users.reserve_next()
        } else {
            self.users.reserve(0..1)
        };
        let mut jobs: Vec<_> = tickets
            .into_iter()
            .map(|ticket| {
                Request::new(
                    &self.team,
                    Action::Find {
                        term: self.term.clone(),
                        ticket,
                    },
                )
                .command()
            })
            .collect();
        self.more_groups = false;
        if let Some(id) = self.expanding.clone()
            && !self.groups.contains_key(&id)
        {
            if let Some(room) = rooms
                .iter()
                .find(|r| r.id == id && members.get(&id).is_some_and(|m| m.kind == "G"))
            {
                jobs.push(self.load_group(&id, &room.slug));
            } else {
                self.expanding = None;
            }
        }
        if self.selected.is_empty() {
            return jobs;
        }
        if more {
            self.allowance = WINDOW;
        }
        let active = self
            .groups
            .values()
            .filter(|r| matches!(r, Roster::Loading(_)))
            .count();
        let mut free = IN_FLIGHT.saturating_sub(active);
        for item in rooms {
            if self.groups.contains_key(&item.id)
                || members.get(&item.id).is_none_or(|m| m.kind != "G")
                || !item.name.to_lowercase().contains(&self.term)
            {
                continue;
            }
            if self.allowance == 0 {
                self.more_groups = true;
                break;
            }
            if free == 0 {
                break;
            }
            jobs.push(self.load_group(&item.id, &item.slug));
            self.allowance -= 1;
            free -= 1;
        }
        jobs
    }
    pub fn retain(&mut self, members: &Memberships) {
        let valid = |id: &String| members.get(id).is_some_and(|m| m.kind == "G");
        self.groups.retain(|id, _| valid(id));
        if self.expanding.as_ref().is_some_and(|id| !valid(id)) {
            self.expanding = None;
        }
    }
    #[must_use]
    pub fn group(&self, id: &str) -> Option<&[String]> {
        if let Some(Roster::Available(ids)) = self.groups.get(id) {
            Some(ids)
        } else {
            None
        }
    }
    pub fn forget(&mut self, id: &str) {
        if self.rejected.as_deref() == Some(id) {
            self.rejected = None;
        }
        self.groups.remove(id);
        if self.expanding.as_deref() == Some(id) {
            self.expanding = None;
        }
    }
}
#[cfg(test)]
pub(crate) mod tests;
