//! Combine account-qualified sidebar rows without changing the server-owned
//! categories. Only the ordinary Direct messages category is merged.
use super::{Group, Layout};
use crate::{Category, Item, Memberships, People};
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::BTreeSet, sync::Arc};

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Branch {
    Account(String),
    Category {
        account: String,
        team: String,
        id: String,
    },
    Direct,
}
impl Branch {
    fn valid(&self, accounts: &[String]) -> bool {
        match self {
            Self::Account(key) => accounts.contains(key),
            Self::Category { account, team, id } => {
                accounts.contains(account) && team.len() <= 128 && id.len() <= 128
            }
            Self::Direct => true,
        }
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sidebar {
    separate: bool,
    alphabetical: bool,
    folded: BTreeSet<Branch>,
}

impl Sidebar {
    pub(super) fn prune(&mut self, accounts: &[String]) {
        self.folded.retain(|branch| branch.valid(accounts));
    }
    pub(super) fn valid(&self, accounts: &[String]) -> bool {
        self.folded.iter().all(|branch| branch.valid(accounts))
    }
    #[must_use]
    pub const fn separate(&self) -> bool {
        self.separate
    }
    #[must_use]
    pub const fn alphabetical(&self) -> bool {
        self.alphabetical
    }
    #[must_use]
    pub fn folded(&self, branch: &Branch) -> bool {
        self.folded.contains(branch)
    }
}

#[derive(Clone)]
pub enum Toggle {
    Separate,
    Alphabetical,
    Fold(Branch),
}
impl Layout {
    /// A delayed click must not alter a different view.
    pub fn toggle_sidebar(&mut self, view: &str, edit: Toggle) -> bool {
        if self.current().id != view {
            return false;
        }
        let Some(row) = self.group_mut(view) else {
            return false;
        };
        let state = &mut row.sidebar;
        match edit {
            Toggle::Separate => state.separate = !state.separate,
            Toggle::Alphabetical => state.alphabetical = !state.alphabetical,
            Toggle::Fold(branch) => {
                if !branch.valid(&row.accounts) {
                    return false;
                }
                if !state.folded.remove(&branch) {
                    state.folded.insert(branch);
                }
            }
        }
        true
    }
}

pub struct Source<'a> {
    pub key: &'a str,
    pub team: &'a str,
    pub me: &'a str,
    pub channels: &'a [Item],
    pub groups: &'a [Category],
    pub members: &'a Memberships,
    pub people: &'a People,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub account: Arc<str>,
    pub team: Arc<str>,
    pub channel: String,
}

#[derive(Debug)]
pub enum Node {
    Header(Branch, String),
    Room(Address, String),
}

impl Node {
    #[must_use]
    pub const fn address(&self) -> Option<&Address> {
        match self {
            Self::Header(..) => None,
            Self::Room(address, _) => Some(address),
        }
    }
}

impl Group {
    /// Resolve members by stable account key, never by position, channel ID
    /// alone or the currently selected connection. Preserve category order
    /// and keep direct conversations filed in Favorites or custom groups there.
    #[must_use]
    pub fn project(&self, sources: &[Source<'_>], query: &str, unread: bool) -> Vec<Node> {
        let term = query.trim().trim_start_matches(['#', '@']).to_lowercase();
        let show = |key: &Branch| !term.is_empty() || unread || !self.sidebar.folded(key);
        let mut rows = vec![];
        let mut direct = vec![];
        for key in &self.accounts {
            let Some(s) = sources.iter().find(|s| s.key == key) else {
                continue;
            };
            let account: Arc<str> = Arc::from(s.key);
            let team_id: Arc<str> = Arc::from(s.team);
            let branch = Branch::Account(key.clone());
            let display = show(&branch);
            let title_matches = term.is_empty() || s.label.to_lowercase().contains(&term);
            let groups = Category::arranged(s.groups, s.channels, s.members, |_, row, m| {
                (!m.suppressed || !term.is_empty() || m.attention())
                    && (!unread || m.attention())
                    && (m.peer.is_empty() || m.peer != s.me)
                    && (title_matches
                        || row.name.to_lowercase().contains(&term)
                        || (!m.direct() && m.slug.contains(&term))
                        || s.people.get(&m.peer).is_some_and(|p| p.matches(&term)))
            });
            let has_rooms = groups
                .iter()
                .any(|g| !g.rows.is_empty() && g.group.kind != "direct_messages");
            if has_rooms || term.is_empty() && !unread {
                rows.push(Node::Header(branch, s.label.clone()));
            }
            for group in groups {
                if group.rows.is_empty() {
                    continue;
                }
                let merged = group.group.kind == "direct_messages";
                if !merged {
                    if !display {
                        continue;
                    }
                    let category = Branch::Category {
                        account: key.clone(),
                        team: s.team.to_owned(),
                        id: if group.group.id.is_empty() {
                            group.group.kind.clone()
                        } else {
                            group.group.id.clone()
                        },
                    };
                    let expand = show(&category);
                    rows.push(Node::Header(category, group.group.name.clone()));
                    if !expand {
                        continue;
                    }
                }
                for room in group.rows {
                    let address = Address {
                        account: Arc::clone(&account),
                        team: Arc::clone(&team_id),
                        channel: room.id.clone(),
                    };
                    if merged {
                        let m = &s.members[&room.id];
                        let title = s
                            .people
                            .get(&m.peer)
                            .map_or_else(|| room.name.clone(), crate::Profile::display);
                        let partial = !m.exact_person(room, &term, Some(s.people));
                        direct.push((
                            partial,
                            m.last_post,
                            title,
                            Node::Room(address, s.label.clone()),
                        ));
                    } else {
                        rows.push(Node::Room(address, String::new()));
                    }
                }
            }
        }
        if !direct.is_empty() {
            rows.push(Node::Header(Branch::Direct, "Direct messages".into()));
            if show(&Branch::Direct) {
                if self.sidebar.alphabetical {
                    direct.sort_by_cached_key(|(partial, _, name, _)| {
                        (*partial, name.to_lowercase())
                    });
                } else {
                    direct.sort_by_key(|(partial, time, _, _)| (*partial, Reverse(*time)));
                }
                rows.extend(direct.into_iter().map(|(_, _, _, row)| row));
            }
        }
        rows
    }
}
