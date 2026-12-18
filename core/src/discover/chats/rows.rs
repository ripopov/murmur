use super::{Action, Chats, HashSet, MAX, Request, Roster};
use crate::{Item, Memberships, People, Profile, Role};
use std::cmp::Reverse;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Target {
    Person(String),
    Group(String),
}
pub struct Entry {
    pub target: Target,
    pub label: String,
    pub username: String,
    pub role: Role,
    pub active: bool,
    pub room: Option<String>,
    pub(super) slug: String,
    recent: i64,
}
impl Entry {
    fn person(id: &str, profile: Option<&Profile>, fallback: &str) -> Self {
        let username = profile.map_or_else(
            || fallback.trim_start_matches('@').into(),
            |p| p.username.clone(),
        );
        Self {
            target: Target::Person(id.into()),
            label: profile.map_or_else(|| username.clone(), Profile::display),
            username,
            role: profile.map_or(Role::Member, |p| p.role),
            active: profile.is_none_or(|p| p.active),
            room: None,
            slug: String::new(),
            recent: 0,
        }
    }
}
#[derive(Debug, Eq, PartialEq)]
pub enum Intent {
    Open(String),
    Create(Vec<String>),
    Empty,
    TooMany,
    Checking,
}
impl Chats {
    fn exact(&self, row: &Entry) -> bool {
        match &row.target {
            Target::Person(id) => self.selected.len() == 1 && self.selected[0] == *id,
            Target::Group(id) => matches!(self.groups.get(id),Some(Roster::Available(ids))
              if ids.len()==self.selected.len() && ids.iter().all(|i|self.selected.contains(i))),
        }
    }
    #[must_use]
    pub fn intent(&self, entry: Option<&Entry>) -> Intent {
        if self.expanding() {
            return Intent::Checking;
        }
        if self.selected.len() > MAX {
            return Intent::TooMany;
        }
        if let Some(row) = entry
            && let Some(room) = &row.room
            && (self.selected.is_empty() || self.exact(row))
        {
            return Intent::Open(room.clone());
        }
        if !self.selected.is_empty() {
            return Intent::Create(self.selected.clone());
        }
        if let Some(Entry {
            target: Target::Person(id),
            active: true,
            ..
        }) = entry
        {
            return Intent::Create(vec![id.clone()]);
        }
        Intent::Empty
    }
    #[must_use]
    pub fn start(&self, entry: Option<&Entry>) -> Option<Request> {
        match self.intent(entry) {
            Intent::Create(ids) => Some(Request::new(&self.team, Action::Start(ids))),
            _ => None,
        }
    }
    fn contains_all(&self, room: &str) -> bool {
        self.selected.is_empty()
            || matches!(self.groups.get(room),Some(Roster::Available(ids))
            if self.selected.iter().all(|id|ids.contains(id)))
    }
    /// Return the joined DM first when a server search also found its peer.
    /// With a text query the participant chips constrain only group matches.
    #[must_use]
    pub fn rows(&self, rooms: &[Item], members: &Memberships, people: &People) -> Vec<Entry> {
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        let mut directs = std::collections::HashMap::new();
        let selected_only = !self.selected.is_empty() && self.term.is_empty() && !self.everyone;
        for room in rooms {
            let Some(m) = members.get(&room.id) else {
                continue;
            };
            let mut row = match m.kind.as_str() {
                "D" if !m.peer.is_empty() && m.peer != self.me => {
                    directs.insert(m.peer.as_str(), (&room.id, m.last_post));
                    let p = people.get(&m.peer);
                    if selected_only && (self.selected.len() != 1 || self.selected[0] != m.peer) {
                        continue;
                    }
                    if !(self.term.is_empty()
                        || room.name.to_lowercase().contains(&self.term)
                        || p.is_some_and(|p| p.matches(&self.term)))
                    {
                        continue;
                    }
                    if !seen.insert(m.peer.clone()) {
                        continue;
                    }
                    Entry::person(&m.peer, p, &room.name)
                }
                "G" if self.contains_all(&room.id)
                    && room.name.to_lowercase().contains(&self.term) =>
                {
                    Entry {
                        target: Target::Group(room.id.clone()),
                        label: room.name.clone(),
                        username: String::new(),
                        role: Role::Member,
                        room: None,
                        active: true,
                        slug: room.slug.clone(),
                        recent: 0,
                    }
                }
                _ => continue,
            };
            row.room = Some(room.id.clone());
            row.recent = m.last_post;
            rows.push(row);
        }
        if let Some(found) = self.people() {
            for p in found.rows() {
                if seen.insert(p.id.clone()) {
                    let mut row = Entry::person(&p.id, Some(p), &p.username);
                    if let Some(&(id, recent)) = directs.get(p.id.as_str()) {
                        row.room = Some(id.clone());
                        row.recent = recent;
                    }
                    rows.push(row);
                }
            }
        }
        rows.sort_by_cached_key(|row| {
            (
                !self.exact(row),
                !self.term.is_empty() && !row.username.eq_ignore_ascii_case(&self.term),
                Reverse(row.recent),
                row.label.to_lowercase(),
                row.username.clone(),
            )
        });
        rows
    }
}
