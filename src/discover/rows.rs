use super::{Channel, Command, Filter, Murmur, Picker};
use murmur_core::{Item, Memberships, manage::Scope};
use std::collections::HashSet;

impl Picker {
    const fn public_visible(&self) -> bool {
        matches!(self.filter, Filter::All | Filter::Public)
    }
    const fn archive_visible(&self) -> bool {
        matches!(self.filter, Filter::Archived) || self.options.include_archived
    }
    const fn private_visible(&self) -> bool {
        matches!(self.filter, Filter::All | Filter::Private)
    }
    pub(super) fn initial(&mut self) -> Vec<Command> {
        let mut jobs = vec![];
        if self.public_visible() {
            jobs.extend(self.public.demand(0..15));
        }
        if self.archive_visible() {
            jobs.extend(self.archived.demand(0..15));
        }
        jobs
    }
    pub(super) fn next(&mut self) -> Vec<Command> {
        let mut jobs = vec![];
        if self.public_visible() {
            jobs.extend(self.public.more());
        }
        if self.archive_visible() {
            jobs.extend(self.archived.more());
        }
        jobs
    }
    pub(super) fn busy(&self) -> bool {
        self.timer.is_some()
            || self.public_visible() && self.public.current().loading()
            || self.archive_visible() && self.archived.current().loading()
    }
    pub(super) fn more(&self) -> bool {
        self.public_visible() && self.public.current().more()
            || self.archive_visible() && self.archived.current().more()
    }
    pub(super) fn failure(&self) -> Option<&'static str> {
        if self.public_visible()
            && let Some(f) = self.public.current().failure()
        {
            return Some(f);
        }
        if self.archive_visible() {
            return self.archived.current().failure();
        }
        None
    }
    pub(super) fn rebuild(&mut self, rooms: &[Item], members: &Memberships) {
        if self.timer.is_some() {
            return;
        }
        let current = self.rows.get(self.cursor).map(|row| &row.item.id);
        let mut seen = HashSet::new();
        let mut rows = vec![];
        let mut add = |c: &Channel| {
            if !self.hidden.contains(&c.item.id)
                && (!self.options.hide_joined || !members.contains_key(&c.item.id))
                && seen.insert(c.item.id.clone())
            {
                rows.push(c.clone());
            }
        };
        if self.public_visible() {
            for c in self.public.current().rows() {
                add(c);
            }
        }
        if self.private_visible() {
            for room in rooms {
                if let Some(m) = members.get(&room.id).filter(|m| m.kind == "P")
                    && let Some(c) = Channel::from_member(room, m)
                    && c.matches(&self.term)
                {
                    add(&c);
                }
            }
        }
        if self.archive_visible() {
            for c in self.archived.current().rows() {
                if match self.filter {
                    Filter::All | Filter::Archived => true,
                    Filter::Public => !c.private,
                    Filter::Private => c.private,
                } && c.matches(&self.term)
                {
                    add(c);
                }
            }
        }
        if self.term.is_empty() {
            rows.sort_by_cached_key(|c| (c.item.name.to_lowercase(), c.item.slug.clone()));
        } else {
            rows.sort_by_cached_key(|c| (c.rank(&self.term), c.item.name.to_lowercase()));
        }
        self.cursor = current
            .and_then(|id| rows.iter().position(|r| &r.item.id == id))
            .unwrap_or_else(|| self.cursor.min(rows.len().saturating_sub(1)));
        self.rows = rows;
    }
}

impl Murmur {
    pub fn discovery_access(&mut self, scope: &Scope) {
        let Some(p) = &mut self.discovery else {
            return;
        };
        if scope.team() {
            if scope.id() == p.team {
                self.discovery = None;
            }
        } else {
            p.public.remove(scope.id());
            p.archived.remove(scope.id());
            p.hidden.insert(scope.id().into());
            p.rebuild(&self.channels, &self.browser.members);
        }
    }
    pub fn discovery_refresh(&mut self, rows: &[Item]) {
        if let Some(p) = &mut self.discovery {
            p.rebuild(rows, &self.browser.members);
        }
    }
}
