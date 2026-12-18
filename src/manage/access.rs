//! Membership changes can race in-flight REST results, both on reconnect and
//! while an administrator on another device changes the active conversation.
use super::{Murmur, Scope};
use gpui_kit::{Context, Window};
use murmur_core::{Command, Item, manage::Change};

impl Murmur {
    pub fn access_changed(&mut self, change: Change, w: &mut Window, cx: &mut Context<Self>) {
        match change {
            Change::Removed(scope) => self.forget_scope(&scope, w, cx),
            Change::Teams => self.request(Command::Teams(self.access_revision)),
            Change::Channels(team) => {
                if !self.team.is_empty() && (team.is_empty() || team == self.team) {
                    self.request(Command::Channels(self.access_revision, self.team.clone()));
                }
            }
            Change::Members(scope) => {
                if !scope.team() && scope.id() == self.channel {
                    self.load_members(self.channel.clone());
                }
                if let Some(f) = &self.manage
                    && f.scope == scope
                    && f.tab.directory()
                    && f.pending.is_none()
                    && f.confirm.is_none()
                {
                    self.manage_page(f.page, cx);
                }
            }
        }
    }

    pub fn team_list(&mut self, rows: Vec<Item>, w: &mut Window, cx: &mut Context<Self>) {
        self.state.retain_teams(&rows);
        if !self.team.is_empty() && !rows.iter().any(|r| r.id == self.team) {
            self.drop_access(&Scope::Team(self.team.clone()), w, cx);
        }
        if self.team.is_empty() {
            let requested = self
                .pending_link
                .as_ref()
                .and_then(|link| link.team.as_ref());
            if let Some(row) = rows
                .iter()
                .find(|r| Some(&r.slug) == requested)
                .or_else(|| rows.iter().find(|r| r.id == self.state.team))
                .or_else(|| rows.first())
            {
                self.team(row.id.clone());
            } else {
                self.notice = "No teams available";
                if self.team_picker.is_none() {
                    self.choose_team(w, cx);
                }
            }
        }
        // Never rebase a pending change on another client's edit.
        if let Some(panel) = &mut self.manage
            && panel.scope.team()
            && panel.candidate.is_none()
            && panel.decoding.is_none()
            && panel.confirm.is_none()
            && !panel.writing()
            && let Some(info) = &mut panel.info
        {
            info.icon_version = self.team_icons.version(panel.scope.id());
        }
        self.teams = rows;
        self.continue_link(w, cx);
        self.persist();
    }

    pub(super) fn forget_scope(&mut self, scope: &Scope, w: &mut Window, cx: &mut Context<Self>) {
        self.drop_access(scope, w, cx);
        self.request(Command::Teams(self.access_revision));
        if !self.team.is_empty() {
            self.request(Command::Channels(self.access_revision, self.team.clone()));
        }
    }

    pub fn drop_access(&mut self, scope: &Scope, w: &mut Window, cx: &mut Context<Self>) {
        self.access_revision = self.access_revision.wrapping_add(1);
        self.revoke_alerts(scope, cx);
        self.discovery_access(scope);
        self.archive_access(scope);
        self.cancel_recording();
        self.stop_playback();
        self.gallery.clear();
        self.integrations = crate::integration::Interactions::default();
        let team = scope.team();
        let id = scope.id();
        let active = if team {
            id == self.team
        } else {
            id == self.channel
        };
        let affected = |room: &str| {
            if team {
                id == self.team && self.browser.members.get(room).is_some_and(|m| !m.direct())
            } else {
                id == room
            }
        };
        if self.manage.as_ref().is_some_and(|f| {
            f.scope == *scope || team && f.info.as_ref().is_some_and(|i| i.team_id == id)
        }) {
            self.manage = None;
            w.blur(cx);
        }
        if self
            .tools
            .forward
            .as_ref()
            .is_some_and(|f| affected(f.source_channel()))
        {
            self.tools.forward = None;
        }
        self.tools.private.retain(|p| !affected(&p.channel));
        self.inbox.queue.rows.retain(|t| !affected(&t.root.channel));
        if self.tools.feed.query.is_some() {
            self.tools.feed.close();
            self.tools.link = None;
            self.preview_id.clear();
            self.preview = None;
        }
        self.mentions = crate::mentions::Panel::default();
        self.invalidate_overview(scope);
        if active {
            self.save(cx);
            self.leave_typing();
            self.tools.edit = None;
            self.tools.menu.clear();
            self.tools.reminder = None;
            self.completion.clear();
            self.timeline = murmur_core::Timeline::default();
            self.preview_id.clear();
            self.preview = None;
            self.picker = None;
            self.reply.clear();
            self.signals.clear_roster();
            self.channel.clear();
            self.burn = crate::burn::State::default();
            self.bookmarks = crate::bookmarks::Bar::default();
            self.reset_composer(String::new(), w, cx);
            self.state.channel.clear();
            self.state.thread.clear();
            self.inbox.reset();
            self.shelf = crate::chat::Shelf::None;
            self.notice = if team {
                "Team access changed"
            } else {
                "Channel access changed"
            };
        }
        if team {
            self.state.evict_team(id);
            self.team_icons.forget(id);
            self.teams.retain(|t| t.id != id);
            if active {
                self.state.team.clear();
                self.browser = crate::directory::Browser::default();
                self.channels.clear();
                self.team.clear();
                self.schedule = crate::schedule::Panel::default();
            }
        } else {
            self.state.evict_room(id);
            self.browser.members.remove(id);
            self.channels.retain(|c| c.id != id);
            self.refresh_threads();
            self.refresh_scheduled();
        }
        self.chat_access(scope);
        self.persist();
    }
}
