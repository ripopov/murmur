use super::{Conversation, Murmur};
use gpui_kit::{Context, EntityId, Window};
use murmur_core::{Event, Post, Workspace};

impl Murmur {
    /// Single-recipient results are consumed once. The request identity also
    /// rejects delayed replies if a root was closed and opened again.
    pub fn pane_target(&self, event: &Event) -> Option<EntityId> {
        self.panes
            .live
            .iter()
            .find(|p| {
                let at = &p.place;
                match event {
                    Event::Document(..) => self.gallery.pane() == Some(p.id()),
                    Event::History(q, _) => p.timeline.current(q),
                    Event::ThreadState(team, root, _) => *team == at.team && *root == at.root,
                    Event::Marked(m, _) => m
                        .thread
                        .as_ref()
                        .is_some_and(|(t, r)| *t == at.team && *r == at.root),
                    Event::Typing(t) => t.channel == at.channel && t.root == at.root,
                    Event::Executed(job, _) => job.channel == at.channel && job.root == at.root,
                    Event::MentionScope(ticket, _) => p.completion.fetching == Some(*ticket),
                    Event::Suggestions(ticket, _) => p.completion.generation == *ticket,
                    Event::Revised(ticket, _) => {
                        p.tools.edit.as_ref().is_some_and(|e| e.ticket == *ticket)
                    }
                    Event::Voice(id, _) => self.voice.as_ref().is_some_and(|r| {
                        r.id == *id && r.slot == Workspace::slot(&at.channel, &at.root)
                    }),
                    Event::Prepared(slot, ..) => *slot == Workspace::slot(&at.channel, &at.root),
                    _ => false,
                }
            })
            .map(Conversation::id)
    }
    pub fn for_panes(&mut self, mut f: impl FnMut(&mut Self)) {
        let ids = self
            .panes
            .live
            .iter()
            .map(Conversation::id)
            .collect::<Vec<_>>();
        for id in ids {
            self.in_chat(id, &mut f);
        }
    }

    fn update_pane_post(&mut self, post: &Post) {
        if post.channel != self.channel || !(post.id == self.reply || post.root == self.reply) {
            return;
        }
        self.authors(std::slice::from_ref(post));
        self.route_post(post.clone());
        self.scroll.invalidate();
        if !self.timeline.detached() {
            self.state.cache(&self.slot(), &self.timeline.rows);
            self.persist();
        }
    }

    pub fn broadcast_panes(&mut self, event: &Event) {
        if self.panes.live.is_empty() {
            return;
        }
        self.for_panes(|v| match event {
            Event::Connected | Event::Reconnected(_) => {
                v.inspect_thread();
                v.refresh_history();
            }
            Event::ThreadsChanged(team) if team.is_empty() || team == &v.team => v.inspect_thread(),
            Event::Followed(team, root, _) if team == &v.team && root == &v.reply => {
                v.inspect_thread();
            }
            Event::Posts(channel, posts) if channel == &v.channel => {
                for post in posts {
                    v.update_pane_post(post);
                }
            }
            Event::Changed(post, _) | Event::LiveEdit(post) => v.update_pane_post(post),
            Event::Parent(post)
                if (v.reply.as_str(), v.channel.as_str())
                    == (post.id.as_str(), post.channel.as_str()) =>
            {
                v.timeline.parent = Some(post.clone());
            }
            Event::Reaction(id, emoji, user, add) => {
                if v.timeline.react(id, emoji.clone(), user.clone(), *add) {
                    v.scroll.invalidate();
                }
            }
            Event::Acknowledged(r) => v.receipt(r),
            Event::Deleted(p) if p.channel == v.channel => {
                if p.id == v.reply {
                    v.timeline.parent = None;
                    v.notice = "The original message was deleted";
                }
                if v.tools.edit.as_ref().is_some_and(|e| e.targets(&p.id)) {
                    v.tools.edit = None;
                    v.notice = "The edited post was deleted";
                }
                v.timeline.delete(p);
                v.scroll.invalidate();
            }
            _ => {}
        });
    }

    pub fn pane_shortcut(
        &mut self,
        e: &gpui_kit::KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.dock_id() else {
            return false;
        };
        if self.panes.focused != Some(id) || !self.chat_visible(w) {
            return false;
        }
        self.thread_key(id, e, w, cx)
    }
    pub(super) fn thread_key(
        &mut self,
        id: EntityId,
        e: &gpui_kit::KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.gallery.visible(w) {
            self.gallery_key(e, w, cx);
            return true;
        }
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let handled = self
            .in_chat(id, |v| {
                if v.voice_key(e, w, cx) || v.composer_shortcut(e, w, cx) {
                    return true;
                }
                match key {
                    "escape" if !v.tools.menu.is_empty() => {
                        v.tools.menu.clear();
                        v.scroll.invalidate();
                    }
                    "escape" if v.tools.selection.take().is_some() => {
                        gpui_kit::base::TextSelection::clear(w, cx);
                        v.scroll.invalidate();
                    }
                    "escape" if v.tools.edit.is_some() => v.cancel_edit(w, cx),
                    "enter" | "return"
                        if m.control
                            && m.shift
                            && v.config.enabled(murmur_core::Feature::Scheduled) =>
                    {
                        v.schedule_new(&v.slot(), w, cx);
                    }
                    "f5" => v.reload_conversation(),
                    _ => return false,
                }
                true
            })
            .unwrap_or_default();
        if !handled && (key == "escape" || key == "w" && m.control && !m.shift) {
            if let Some(place) = self
                .panes
                .live
                .iter()
                .find(|p| p.id() == id)
                .map(|p| p.place.clone())
            {
                self.dismiss_pane(&place, w, cx);
            }
        } else if !handled {
            return false;
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
        true
    }
}
