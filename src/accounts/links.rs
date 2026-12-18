//! Resolve links against authenticated sessions before changing selection.
//! The pending destination stays with that session through startup or a team
//! switch. A link never joins a team, channel or DM without user action.
use super::{Accounts, Murmur};
use gpui_kit::{Context, Focusable, Window};
use murmur_core::{
    Directory, Item,
    links::{Destination, Target},
};

impl Accounts {
    pub(super) fn open_link(&mut self, link: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !link.is_empty() {
            if let Some(i) = self
                .tabs
                .iter()
                .position(|tab| tab.update(cx, |v, cx| v.accept_browser(link, w, cx)))
            {
                self.select(i, w, cx);
            } else if let Some((i, destination)) = self.route(link, cx) {
                self.select(i, w, cx);
                self.tabs[i].update(cx, |v, cx| {
                    v.pending_link = Some(destination);
                    v.continue_link(w, cx);
                    cx.notify();
                });
            } else {
                if link.starts_with("https://") || link.starts_with("http://") {
                    cx.open_url(link);
                }
                return;
            }
        }
        self.present(w, cx);
    }

    pub(super) fn select(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.reveal_account(i, w, cx);
        self.active = i;
        self.close_activity(w, cx);
        let editing = self.spaces.editing();
        if !editing {
            w.blur(cx);
        }
        for (index, tab) in self.tabs.iter().enumerate() {
            tab.update(cx, |v, cx| {
                v.foreground.set(index == i && !editing);
                if index == i && !editing {
                    v.connection_hint(w, cx);
                    if let Some(gate) = &v.admission {
                        gate.focus(w, cx);
                    } else if v.me.is_empty() {
                        v.auth.server.read(cx).focus_handle(cx).focus(w, cx);
                    } else if v.chat_visible(w) && v.tools.edit.is_none() && !v.channel.is_empty() {
                        v.composer.read(cx).focus_handle(cx).focus(w, cx);
                    }
                }
                if index != i {
                    v.cover_private();
                    v.cancel_recording();
                    v.stop_playback();
                }
            });
        }
        self.refresh_theme(w, cx);
        cx.notify();
    }

    fn route(&self, link: &str, cx: &Context<Self>) -> Option<(usize, Destination)> {
        self.tabs
            .iter()
            .enumerate()
            .filter_map(|(i, tab)| {
                let view = tab.read(cx);
                let host = Destination::parse(&view.host, link);
                let direct = host.is_some();
                let dest = host.or_else(|| Destination::parse(&view.config.site_url, link))?;
                let member = dest
                    .team
                    .as_ref()
                    .is_none_or(|name| view.teams.iter().any(|row| row.slug == *name));
                let score = (
                    direct,
                    member,
                    !view.me.is_empty(),
                    self.active == i,
                    std::cmp::Reverse(i),
                );
                Some((score, i, dest))
            })
            .max_by_key(|(score, _, _)| *score)
            .map(|(_, i, dest)| (i, dest))
    }
}

impl Murmur {
    fn channel_for(&self, target: &Target) -> Option<Item> {
        self.channels
            .iter()
            .find(|room| {
                let Some(m) = self.browser.members.get(&room.id) else {
                    return false;
                };
                match target {
                    Target::Channel(slug) => !m.direct() && &m.slug == slug,
                    Target::Group(slug) => m.direct() && (&m.slug == slug || &room.id == slug),
                    Target::Person(peer) => {
                        !m.peer.is_empty()
                            && self
                                .contacts
                                .people
                                .username(&m.peer)
                                .eq_ignore_ascii_case(peer)
                    }
                    Target::Post(_) | Target::Thread(_) => false,
                }
            })
            .cloned()
    }
    pub fn continue_link(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.pending_link.as_ref() else {
            return;
        };
        if self.me.is_empty() || self.teams.is_empty() {
            return;
        }
        if let Some(slug) = &link.team {
            let Some(team) = self.teams.iter().find(|t| t.slug == *slug) else {
                self.pending_link = None;
                self.notice = "This account doesn’t belong to the linked team.";
                return;
            };
            if self.team != team.id {
                let team = team.id.clone();
                self.save(cx);
                self.reset_composer(String::new(), w, cx);
                self.team(team);
                return;
            }
        }
        if !self.browser.loaded {
            return;
        }
        let Some(Destination { target, .. }) = self.pending_link.take() else {
            return;
        };
        self.dismiss_archive();
        self.notifications = None;
        self.navigation = false;
        self.browser.panel = false;
        self.browser.popup = crate::sidebar::Popup::None;
        if let Some(room) = self.channel_for(&target) {
            self.navigate(&room, false, w, cx);
            return;
        }
        match target {
            Target::Post(id) => self.locate(&id, cx),
            Target::Thread(id) => self.locate_thread(&id, cx),
            Target::Group(_) => self.notice = "This conversation is unavailable.",
            Target::Person(name)
                if self
                    .browser
                    .members
                    .values()
                    .any(|m| !m.peer.is_empty() && self.contacts.people.loading(&m.peer)) =>
            {
                self.pending_link = Some(Destination {
                    team: None,
                    target: Target::Person(name),
                });
            }
            Target::Person(name) => self.offer_link(&name, Directory::People(name.clone()), w, cx),
            Target::Channel(name) => self.archive_address(name, w, cx),
        }
        cx.notify();
    }
    pub fn offer_link(
        &mut self,
        text: &str,
        action: Directory,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigation = true;
        self.browser.panel = true;
        self.browser.selected.clear();
        self.filter
            .update(cx, |v, cx| v.set_value(text.to_owned(), w, cx));
        self.directory(action);
    }
}
