//! The main window routes merged sidebar interactions. A row is scoped to
//! a view, a live entity and that entity's team and membership.
mod render;
use super::{Accounts, Context, Murmur, Window};
use crate::AccountEvent;
use gpui_kit::{
    EntityId,
    assets::IconName as I,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
    },
    prelude::*,
};
use murmur_core::{
    Directory,
    workspaces::tree::{Address, Node, Sidebar, Source, Toggle},
};
use std::collections::BTreeMap;

pub struct TreeAction {
    view: String,
    op: Action,
}

enum Action {
    Toggle(Toggle),
    Focus(EntityId),
    Go(EntityId, Address, Visit),
}

#[derive(Clone)]
pub enum Visit {
    Open(bool),
    Edit(Directory),
    Close,
}

struct Projection {
    view: String,
    sidebar: Sidebar,
    sessions: BTreeMap<String, EntityId>,
    rows: Vec<Node>,
}

impl Projection {
    fn visit(&self, address: &Address, visit: Visit) -> Option<TreeAction> {
        let session = self.sessions.get(address.account.as_ref())?;
        Some(TreeAction {
            view: self.view.clone(),
            op: Action::Go(*session, address.clone(), visit),
        })
    }
}

impl Accounts {
    pub(super) fn tree_button(&self, cx: &Context<Self>) -> Button {
        let separate = self.spaces.layout.current().sidebar.separate();
        let label = if separate {
            "Combine account sidebars (Ctrl+Alt+L)"
        } else {
            "Show active account only (Ctrl+Alt+L)"
        };
        crate::theme::Navigation::Accounts
            .icon(cx, "merged", I::Layers, label)
            .small()
            .when(!separate, ButtonVariants::primary)
            .on_click(cx.listener(|v, _, _, cx| v.toggle_tree(cx)))
    }
    pub(super) fn toggle_tree(&mut self, cx: &mut Context<Self>) {
        let view = self.spaces.layout.current().id.clone();
        self.edit_tree(&view, Toggle::Separate, cx);
    }
    fn edit_tree(&mut self, view: &str, op: Toggle, cx: &mut Context<Self>) {
        if self.spaces.layout.toggle_sidebar(view, op) {
            self.spaces.persist();
            if let Some(active) = self.tabs.get(self.active) {
                active.update(cx, |_, cx| cx.notify());
            }
            cx.notify();
        }
    }
    pub(in crate::accounts) fn tree_action(
        &mut self,
        action: &TreeAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let group = self.spaces.layout.current();
        if self.spaces.busy || group.id != action.view || group.sidebar.separate() {
            return;
        }
        let (entity, address, visit) = match &action.op {
            Action::Go(id, address, visit) => (id, address, visit),
            Action::Toggle(op) => return self.edit_tree(&action.view, op.clone(), cx),
            Action::Focus(id) => {
                if let Some(i) = self
                    .visible(cx)
                    .into_iter()
                    .find(|&i| self.tabs[i].entity_id() == *id)
                {
                    self.select(i, w, cx);
                }
                return;
            }
        };
        let Some(i) = self.tabs.iter().position(|t| t.entity_id() == *entity) else {
            return;
        };
        let tab = self.tabs[i].read(cx);
        if tab.account_key() != address.account.as_ref()
            || !group.contains(tab.account_key())
            || tab.team != address.team.as_ref()
            || !tab.browser.members.contains_key(&address.channel)
        {
            return;
        }
        let Some(room) = tab
            .channels
            .iter()
            .find(|r| r.id == address.channel)
            .cloned()
        else {
            return;
        };
        match visit {
            Visit::Open(new) => {
                if let Some(current) = self.tabs.get(self.active) {
                    current.update(cx, |v, cx| {
                        v.tab_view.picking = false;
                        v.filter.update(cx, |s, cx| s.set_value("", w, cx));
                    });
                }
                self.select(i, w, cx);
                self.tabs[i].update(cx, |v, cx| {
                    if *new {
                        v.append_tab();
                    }
                    v.navigate(&room, false, w, cx);
                });
            }
            Visit::Close => self.tabs[i].update(cx, |v, _| v.hide_direct(&room.id)),
            Visit::Edit(op) => self.tabs[i].update(cx, |v, _| v.directory(op.clone())),
        }
    }
}

impl Murmur {
    fn unread_channels(&self) -> usize {
        self.browser
            .members
            .values()
            .filter(|m| m.attention() && (m.peer.is_empty() || m.peer != self.me))
            .count()
    }
    pub fn visible_unread(&self, cx: &Context<Self>) -> usize {
        let mut count = self.unread_channels();
        if let Some(owner) = self.owner.upgrade() {
            let peers = owner.read(cx);
            let group = peers.spaces.layout.current();
            if !group.sidebar.separate() && group.accounts.len() > 1 {
                for peer in &peers.tabs {
                    if peer.entity_id() != cx.entity_id() {
                        let tab = peer.read(cx);
                        if group.contains(tab.account_key()) {
                            count += tab.unread_channels();
                        }
                    }
                }
            }
        }
        count
    }

    fn source<'a>(&'a self, alias: Option<&str>) -> Source<'a> {
        let label = alias.map_or_else(
            || {
                if self.me.is_empty() {
                    self.auth
                        .bound
                        .as_ref()
                        .map_or_else(|| "Sign in".into(), |a| format!("@{}", a.username))
                } else {
                    format!("@{}", self.contacts.people.username(&self.me))
                }
            },
            str::to_owned,
        );
        Source {
            key: self.account_key(),
            team: &self.team,
            me: &self.me,
            channels: &self.channels,
            groups: &self.browser.groups,
            members: &self.browser.members,
            people: &self.contacts.people,
            label,
        }
    }

    fn shared_tree(&self, query: &str, unread: bool, cx: &Context<Self>) -> Option<Projection> {
        let owner = self.owner.upgrade()?.read(cx);
        let group = owner.spaces.layout.current();
        if group.accounts.len() < 2
            || group.sidebar.separate()
            || !group.contains(self.account_key())
        {
            return None;
        }
        let mut sessions = BTreeMap::new();
        let mut sources = vec![];
        for tab in &owner.tabs {
            let v = if tab.entity_id() == cx.entity_id() {
                self
            } else {
                tab.read(cx)
            };
            let key = v.account_key();
            if group.contains(key) {
                sources.push(v.source(owner.spaces.alias(key)));
                sessions.insert(key.to_owned(), tab.entity_id());
            }
        }
        // The same login name may exist on multiple servers. Prefix both
        // occurrences with their account shortcut when labels collide.
        let labels = sources.iter().map(|s| s.label.clone()).collect::<Vec<_>>();
        for entry in &mut sources {
            if labels
                .iter()
                .filter(|name| **name == entry.label)
                .nth(1)
                .is_some()
                && let Some(n) = group.accounts.iter().position(|k| k == entry.key)
            {
                entry.label = format!("{} · {}", n + 1, entry.label);
            }
        }
        Some(Projection {
            view: group.id.clone(),
            sidebar: group.sidebar.clone(),
            sessions,
            rows: group.project(&sources, query, unread),
        })
    }

    pub fn jump_combined(&self, cx: &mut Context<Self>) -> bool {
        let Some(tree) = self.shared_tree(&self.filter.read(cx).value(), self.browser.unread, cx)
        else {
            return false;
        };
        if let Some(address) = tree.rows.iter().find_map(Node::address)
            && let Some(action) = tree.visit(address, Visit::Open(self.tab_view.picking))
        {
            cx.emit(AccountEvent::Tree(action));
        }
        true
    }

    pub fn step_combined(&self, back: bool, unread: bool, cx: &mut Context<Self>) -> bool {
        let Some(tree) = self.shared_tree("", unread, cx) else {
            return false;
        };
        let mut rows = tree
            .rows
            .iter()
            .filter_map(Node::address)
            .collect::<Vec<_>>();
        if back {
            rows.reverse();
        }
        let here = rows
            .iter()
            .position(|r| r.account.as_ref() == self.account_key() && r.channel == self.channel);
        let next = here.and_then(|i| rows.get(i + 1)).or_else(|| rows.first());
        if let Some(address) = next
            && let Some(action) = tree.visit(address, Visit::Open(false))
        {
            cx.emit(AccountEvent::Tree(action));
        }
        true
    }
}
