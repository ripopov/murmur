//! Device layout and session transitions. A profile describes connected
//! accounts. A view filters their presentation without opening another worker.
mod editor;
mod strip;
mod tree;
pub use tree::TreeAction;
pub use tree::Visit;

use super::{Accounts, Murmur};
use gpui_kit::{App, AppContext, Context, Entity, Window};
use murmur_core::{
    Account, Accounts as Vault, Login, Writer,
    workspaces::{ALL, Device, Layout},
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Spaces {
    layout: Layout,
    writer: Option<Writer<Layout>>,
    known: BTreeMap<String, Account>,
    issue: Option<&'static str>,
    editor: Option<editor::Editor>,
    busy: bool,
}
impl Spaces {
    pub(super) const fn editing(&self) -> bool {
        self.editor.is_some()
    }
    pub(super) fn alias(&self, key: &str) -> Option<&str> {
        self.layout.alias(key)
    }
    fn persist(&self) {
        if let Some(writer) = &self.writer {
            writer.submit(self.layout.clone());
        }
    }
    fn identify(&mut self, vault: &Vault) {
        for account in vault.entries.iter().filter_map(|l| l.expected.as_ref()) {
            self.known.insert(account.id().to_owned(), account.clone());
        }
    }
}

impl Murmur {
    pub(in crate::accounts) fn account_key(&self) -> &str {
        self.auth
            .bound
            .as_ref()
            .map_or(&self.account_key, Account::id)
    }

    fn change_view(&mut self, layout: &Layout, w: &mut Window, cx: &mut Context<Self>) {
        if self.me.is_empty() {
            return;
        }
        let key = self.account_key();
        let available = layout.views_for(key);
        let target = if layout.current().contains(key) {
            layout.current().id.clone()
        } else if available.iter().any(|id| id == self.state.view()) {
            self.state.view().to_owned()
        } else {
            ALL.to_owned()
        };
        let changing = target != self.state.view();
        if changing {
            self.save(cx);
        }
        if self.state.select_view(&target, &available) {
            self.panes.close_all(cx);
            self.tab_view = crate::navigation::View::default();
            self.tools.link = None;
            self.pending_link = None;
            if self.browser.loaded {
                if let Some(p) = self.state.tabs.current().cloned() {
                    if self.team != p.team {
                        self.team(p.team.clone());
                        self.tab_view.restoring = Some(p);
                    } else if self.browser.members.contains_key(&p.channel) {
                        self.resume_place(p, w, cx);
                    } else {
                        self.state.evict_room(&p.channel);
                        self.resume_draft(self.channel.clone(), String::new(), w, cx);
                    }
                } else if !self.channel.is_empty() {
                    self.resume_draft(self.channel.clone(), String::new(), w, cx);
                }
            }
            cx.notify();
        }
        self.persist();
    }
}

impl Accounts {
    pub(super) fn restore_accounts(
        &mut self,
        vault: Vault,
        device: Result<Device, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.spaces.identify(&vault);
        let mut issue = vault.issue;
        match device {
            Ok(Device {
                layout,
                writer,
                errors,
            }) => {
                crate::shutdown::observe(writer.drain(), cx);
                self.spaces.layout = layout;
                self.spaces.writer = Some(writer);
                cx.spawn(async move |this, cx| {
                    while let Ok(message) = errors.recv().await {
                        if this
                            .update(cx, |v, cx| v.workspace_error(message, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(error) => {
                issue = Some(error);
                self.spaces.issue = issue;
            }
        }
        let mut entries = vault.entries;
        if self.spaces.writer.is_none() {
            // An unreadable profile cannot authorize automatic network access.
            entries.retain(|login| login.expected.is_some());
            for account in entries.iter_mut().filter_map(|l| l.expected.as_mut()) {
                account.paused = true;
                self.spaces.layout.register(account.id());
            }
        }
        let profile = self.spaces.layout.profile().group.clone();
        entries.sort_by_key(|l| {
            l.expected
                .as_ref()
                .and_then(|a| profile.accounts.iter().position(|k| k == a.id()))
        });
        for login in entries {
            if login
                .expected
                .as_ref()
                .is_none_or(|a| profile.contains(a.id()))
            {
                self.add(Some(login), w, cx);
            }
        }
        if self.tabs.is_empty() {
            self.add(None, w, cx);
        }
        self.active = self.focused(cx);
        // A fast resume can request a code before the first account paint.
        if let Some(view) = self.tabs.get(self.active) {
            view.read(cx).foreground.set(true);
        }
        if let Some(issue) = issue
            && let Some(view) = self.tabs.get(self.active)
        {
            view.update(cx, |v, cx| {
                v.notice = issue;
                v.auth.issue = Some(issue.into());
                cx.notify();
            });
        }
        cx.notify();
    }

    pub(super) fn focused(&self, cx: &App) -> usize {
        let visible = self.visible(cx);
        let focus = self.spaces.layout.current().focused();
        visible
            .iter()
            .copied()
            .find(|&i| Some(self.tabs[i].read(cx).account_key()) == focus)
            .or_else(|| visible.first().copied())
            .unwrap_or_default()
    }

    pub(super) fn registered(
        &mut self,
        source: &Entity<Murmur>,
        alias: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = source.read(cx).account_key().to_owned();
        if !key.is_empty() {
            self.spaces.layout.register(&key);
            if let Some(name) = alias {
                self.spaces.layout.set_alias(&key, name);
            }
            if self.spaces.writer.is_none() {
                // An unavailable device catalog cannot prove any view was removed.
                // Keep all account-local navigation and the original catalog intact.
                return;
            }
            if !self.spaces.layout.profile().group.contains(&key) {
                // A sign-in finished after its originating profile was replaced.
                // Keep its credentials without implicitly joining another profile.
                self.change_layout(self.spaces.layout.clone(), w, cx);
                return;
            }
            if self.tabs.get(self.active) == Some(source) {
                self.reveal_account(self.active, w, cx);
            }
            source.update(cx, |v, cx| v.change_view(&self.spaces.layout, w, cx));
            self.spaces.persist();
        }
    }

    pub(super) fn account_removed(
        &mut self,
        source: &Entity<Murmur>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = source.read(cx).account_key();
        if !key.is_empty() {
            self.spaces.layout.forget(key);
            self.spaces.known.remove(key);
            self.spaces.persist();
        }
        let current = self.tabs.get(self.active).cloned();
        self.alerts.clear(source.entity_id(), cx);
        self.close_activity(w, cx);
        self.tabs.retain(|v| v != source);
        let visible = self.visible(cx);
        if self.tabs.is_empty() && self.spaces.layout.keys().is_empty() {
            self.add(None, w, cx);
        } else if visible.is_empty() {
            // The final account in an exclusive profile signed out. Revive the
            // remaining accounts of the fallback profile using their own tokens.
            self.change_layout(self.spaces.layout.clone(), w, cx);
        } else {
            self.project(w, cx);
            let active = visible
                .into_iter()
                .find(|i| Some(&self.tabs[*i]) == current.as_ref());
            self.select(active.unwrap_or_else(|| self.focused(cx)), w, cx);
        }
    }

    pub(super) fn add_account(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.spaces.layout.current().id != ALL {
            self.open_editor(w, cx);
            self.stage_add(w, cx);
        } else if let Some(i) = self
            .tabs
            .iter()
            .position(|v| v.read(cx).me.is_empty() && v.read(cx).auth.bound.is_none())
        {
            self.select(i, w, cx);
        } else {
            self.add(None, w, cx);
            self.select(self.active, w, cx);
        }
    }

    pub(super) fn reveal_account(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let key = self.tabs[i].read(cx).account_key();
        let before = self.spaces.layout.current().id.clone();
        if self.spaces.layout.reveal(key) {
            if self.spaces.layout.current().id != before {
                self.project(w, cx);
            }
            self.spaces.persist();
        }
    }

    fn project(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.spaces.writer.is_none() {
            return;
        }
        for account in &self.tabs {
            account.update(cx, |v, cx| v.change_view(&self.spaces.layout, w, cx));
        }
    }

    fn workspace_error(&mut self, message: &'static str, cx: &mut Context<Self>) {
        self.spaces.issue = Some(message);
        if let Some(tab) = self.tabs.get(self.active) {
            tab.update(cx, |v, cx| {
                v.notice = message;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn open_keys(&self, cx: &App) -> Vec<String> {
        self.tabs
            .iter()
            .map(|tab| tab.read(cx).account_key())
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn change_layout(&mut self, next: Layout, w: &mut Window, cx: &mut Context<Self>) {
        if self.spaces.busy {
            return;
        }
        if self.spaces.writer.is_none() {
            self.workspace_error(
                "Unlock your credential vault and restart to save workspace changes",
                cx,
            );
            return;
        }
        if let Err(message) = next.validate(self.spaces.layout.keys()) {
            self.workspace_error(message, cx);
            return;
        }
        let plan = next.plan(&self.open_keys(cx));
        if plan.disconnect.is_empty() && plan.connect.is_empty() {
            self.install(next, vec![], w, cx);
            return;
        }
        self.spaces.busy = true;
        cx.notify();
        let restore = cx.background_spawn(async { Vault::load() });
        cx.spawn_in(w, async move |owner, cx| {
            let vault = restore.await;
            let _ = owner.update_in(cx, |v, w, cx| {
                v.spaces.busy = false;
                let plan = next.plan(&v.open_keys(cx));
                let needed = plan.connect.iter().chain(&plan.disconnect);
                if let Err(msg) = next.validate(v.spaces.layout.keys()) {
                    v.workspace_error(msg, cx);
                } else if !needed.into_iter().all(|key| {
                    vault
                        .entries
                        .iter()
                        .any(|l| l.expected.as_ref().is_some_and(|a| a.id() == key))
                }) {
                    if v.tabs.is_empty() {
                        v.add(None, w, cx);
                    }
                    v.workspace_error(
                        "Sign in and unlock all affected accounts before switching profiles",
                        cx,
                    );
                } else {
                    v.spaces.identify(&vault);
                    v.install(next, vault.entries, w, cx);
                }
            });
        })
        .detach();
    }

    fn install(
        &mut self,
        next: Layout,
        entries: Vec<Login>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let plan = next.plan(&self.open_keys(cx));
        self.close_activity(w, cx);
        let adding = self
            .spaces
            .editor
            .take()
            .is_some_and(|editor| editor.adding);
        self.spaces.issue = None;
        w.blur(cx);
        // Release previous-only sessions first, including their notification
        // routes. Keep shared account entities and their subscriptions intact.
        self.tabs.retain(|tab| {
            let key = tab.read(cx).account_key();
            if !plan.disconnect.iter().any(|k| k == key) {
                return true;
            }
            self.alerts.clear(tab.entity_id(), cx);
            tab.update(cx, |v, cx| {
                v.foreground.set(false);
                v.cover_private();
                v.cancel_recording();
                v.stop_playback();
                v.leave_typing();
                v.save(cx);
                v.worker = None;
                v.commands = None;
                v.saver = None;
            });
            false
        });
        self.spaces.layout = next;
        self.spaces.persist();
        self.project(w, cx);
        for login in entries {
            if login
                .expected
                .as_ref()
                .is_some_and(|a| plan.connect.iter().any(|k| k == a.id()))
            {
                self.add(Some(login), w, cx);
            }
        }
        if self.tabs.is_empty() {
            self.add(None, w, cx);
        }
        if adding && self.spaces.layout.current().id == ALL {
            self.add_account(w, cx);
        } else {
            self.select(self.focused(cx), w, cx);
        }
        cx.notify();
    }
}
