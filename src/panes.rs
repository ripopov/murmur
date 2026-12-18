//! Each account has one transport, durable workspace and outbox. A live
//! conversation owns only its transient timeline, inputs and viewport.
//! Route deferred Kit work by the input entity, never the active channel.
mod events;
mod view;
mod window;
use crate::{Murmur, history::History};
use gpui_kit::{
    App, Context, Entity, EntityId, Focusable, Window, component::input::TextareaState,
};
use murmur_core::{
    Thread, Timeline,
    navigation::{Page, Place, Surface},
};
use std::mem::swap;

struct Conversation {
    place: Place,
    timeline: Timeline,
    scroll: History,
    composer: Entity<TextareaState>,
    active: Option<Thread>,
    tools: crate::conversation::Tools,
    formatting: crate::composer::Formatting,
    completion: crate::complete::Completion,
    proof: crate::spelling::Proof,
    picker: Option<crate::picker::Picker>,
    notice: &'static str,
}

impl Conversation {
    fn new(place: Place, w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let composer = Murmur::make_composer(w, cx);
        Self {
            place,
            timeline: Timeline::default(),
            scroll: History::new(cx, composer.entity_id()),
            composer,
            active: None,
            tools: crate::conversation::Tools::default(),
            formatting: crate::composer::Formatting::default(),
            completion: crate::complete::Completion::default(),
            proof: crate::spelling::Proof::default(),
            picker: None,
            notice: "",
        }
    }

    /// The same conversation code runs on every surface. Only move its local
    /// fields into the event handler. Saved posts, command receipts, tickets
    /// and other account state remain shared, without cloning the workspace.
    const fn exchange(&mut self, v: &mut Murmur) {
        swap(&mut self.place.team, &mut v.team);
        swap(&mut self.place.channel, &mut v.channel);
        swap(&mut self.place.root, &mut v.reply);
        swap(&mut self.timeline, &mut v.timeline);
        swap(&mut self.scroll, &mut v.scroll);
        swap(&mut self.composer, &mut v.composer);
        swap(&mut self.active, &mut v.inbox.active);
        swap(&mut self.tools, &mut v.tools);
        swap(&mut self.tools.saved, &mut v.tools.saved);
        swap(&mut self.tools.ticket, &mut v.tools.ticket);
        swap(&mut self.tools.private, &mut v.tools.private);
        swap(&mut self.tools.link, &mut v.tools.link);
        swap(&mut self.tools.forward, &mut v.tools.forward);
        swap(&mut self.tools.reminder, &mut v.tools.reminder);
        swap(&mut self.formatting, &mut v.formatting);
        swap(&mut self.completion, &mut v.completion);
        swap(&mut self.proof, &mut v.proof);
        swap(&mut self.picker, &mut v.picker);
        swap(&mut self.notice, &mut v.notice);
    }
    fn id(&self) -> EntityId {
        self.composer.entity_id()
    }
}

#[derive(Default)]
pub struct Panes {
    live: Vec<Conversation>,
    windows: std::collections::HashMap<EntityId, Option<gpui_kit::AnyWindowHandle>>,
    checking: std::collections::HashMap<String, u64>,
    pending: Option<(Place, Surface)>,
    pub scoped: bool,
    pub focused: Option<EntityId>,
}

impl Panes {
    pub fn watch(&self, watches: &mut murmur_core::fallback::Watches) {
        for pane in &self.live {
            watches.include(&pane.place.channel, &pane.timeline);
        }
    }

    pub fn composers(&self) -> Vec<EntityId> {
        self.live.iter().map(Conversation::id).collect()
    }
    fn find(&self, place: &Place) -> Option<EntityId> {
        self.live
            .iter()
            .find(|p| p.place.same(place))
            .map(Conversation::id)
    }
    fn take(&mut self, id: EntityId) -> Option<Conversation> {
        let i = self.live.iter().position(|p| p.id() == id)?;
        Some(self.live.swap_remove(i))
    }
}

impl Murmur {
    /// A callback may outlive its originating pane. A dropped or replaced
    /// composer can never act on the channel now occupying the same area.
    pub fn in_chat<R>(&mut self, id: EntityId, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if self.composer.entity_id() == id {
            return Some(f(self));
        }
        let mut pane = self.panes.take(id)?;
        pane.exchange(self);
        self.panes.scoped = true;
        let result = f(self);
        self.panes.scoped = false;
        pane.exchange(self);
        self.panes.live.push(pane);
        Some(result)
    }

    pub fn listen<
        E: ?Sized + 'static,
        F: Fn(&mut Self, &E, &mut Window, &mut Context<Self>) + 'static,
    >(
        &self,
        cx: &Context<Self>,
        callback: F,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static + use<E, F> {
        let id = self.composer.entity_id();
        let owner = cx.weak_entity();
        move |e, w, cx| {
            let _ = owner.update(cx, |v, cx| v.in_chat(id, |v| callback(v, e, w, cx)));
        }
    }

    pub fn recover_thread(
        &mut self,
        channel: &str,
        root: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if root.is_empty() || self.panes.scoped {
            return false;
        }
        let Some(i) = self
            .panes
            .live
            .iter()
            .position(|p| p.place.channel == channel && p.place.root == root)
        else {
            return false;
        };
        let mut pane = self.panes.live.swap_remove(i);
        pane.exchange(self);
        self.panes.focused = None;
        self.drafts.close();
        self.inbox.open = false;
        self.shelf = crate::chat::Shelf::None;
        self.contacts.close();
        self.tools.feed.close();
        self.scroll.invalidate();
        self.save(cx);
        if self.foreground.get() {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        true
    }

    fn new_pane(&mut self, place: Place, w: &mut Window, cx: &mut Context<Self>) {
        let mut pane = Conversation::new(place, w, cx);
        pane.exchange(self);
        self.panes.scoped = true;
        self.composer.update(cx, |field, cx| {
            field.set_placeholder("Reply to this thread…", w, cx);
        });
        self.restore_draft_text(w, cx);
        self.inbox.active = self.inbox.queue.find(&self.reply).cloned();
        self.seed_history();
        self.panes.scoped = false;
        pane.exchange(self);
        self.panes.live.push(pane);
    }

    pub fn sync_panes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.panes.live.retain(|p| {
            matches!(
                self.state.tabs.surface(&p.place),
                Some(Surface::Dock | Surface::Window)
            )
        });
        if self.browser.loaded
            && let Some((place, surface)) = self.panes.pending.take()
            && place.team == self.team
            && self.state.tabs.surface(&place) == Some(Surface::Window)
        {
            self.present_thread(&place, surface, w, cx);
            return;
        }
        self.sync_windows(w, cx);
        if self.voice.as_ref().is_some_and(|r| {
            r.slot != self.slot()
                && !self.panes.live.iter().any(|p| {
                    r.slot == murmur_core::Workspace::slot(&p.place.channel, &p.place.root)
                })
        }) {
            self.cancel_recording();
        }
        if !self.browser.loaded {
            return;
        }
        if let Some(place) = self.state.tabs.dock()
            && place.team == self.team
            && self.browser.members.contains_key(&place.channel)
            && self.panes.find(place).is_none()
        {
            self.new_pane(place.clone(), w, cx);
        }
    }

    pub fn dock_id(&self) -> Option<EntityId> {
        self.panes.find(self.state.tabs.dock()?)
    }

    pub fn thread_place(&self, channel: &str, root: String) -> Place {
        let title = self
            .channels
            .iter()
            .find(|r| r.id == channel)
            .map_or_else(|| "Thread".into(), |row| self.room_title(row));
        Place {
            channel: channel.into(),
            root,
            team: self.team.clone(),
            title,
            page: Page::Chat,
        }
    }

    pub fn show_thread(&mut self, place: &Place, w: &mut Window, cx: &mut Context<Self>) {
        let surface = if self.tab_view.wants_tab() {
            Surface::Tab
        } else {
            self.state.tabs.surface(place).unwrap_or(Surface::Dock)
        };
        self.present_thread(place, surface, w, cx);
    }

    pub fn present_thread(
        &mut self,
        place: &Place,
        surface: Surface,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if place.team != self.team
            && self.teams.iter().any(|t| t.id == place.team)
            && self.state.tabs.surface(place) == Some(Surface::Window)
        {
            if surface == Surface::Window {
                self.focus_window(place, cx);
                return;
            }
            self.save(cx);
            self.team(place.team.clone());
            self.tab_view.restoring = Some(place.parent());
            self.panes.pending = Some((place.clone(), surface));
            cx.notify();
            return;
        }
        if !self.browser.members.contains_key(&place.channel) {
            self.notice = "Channel unavailable";
            return;
        }
        self.tools.menu.clear();
        self.save(cx);
        self.tab_view = crate::navigation::View::default();
        let prior = self.state.tabs.current().cloned();
        self.state.tabs.present(place.clone(), surface);
        if surface != Surface::Tab
            && (self.channel.as_str(), self.reply.as_str())
                == (place.channel.as_str(), place.root.as_str())
        {
            // Moving out of the central area reuses the whole conversation.
            // Leave no destination in the replacement input until activation.
            let mut pane = Conversation::new(place.clone(), w, cx);
            pane.place.channel.clear();
            pane.place.root.clear();
            pane.exchange(self);
            self.panes.live.push(pane);
        }
        if let Some(next) = self.state.tabs.current().cloned()
            && (Some(&next) != prior.as_ref() || self.channel.is_empty())
        {
            if next.team == self.team {
                self.resume_place(next, w, cx);
            } else {
                self.team(next.team.clone());
                self.tab_view.restoring = Some(next);
            }
        }
        self.navigation = false;
        self.sync_panes(w, cx);
        if surface == Surface::Window {
            self.panes.focused = None;
            self.focus_window(place, cx);
        } else if let Some(id) = self.panes.find(place) {
            self.panes.focused = Some(id);
            self.in_chat(id, |v| {
                v.scroll.invalidate();
                v.composer.read(cx).focus_handle(cx).focus(w, cx);
            });
        } else {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        self.persist();
        cx.notify();
    }

    pub fn visit_parent(
        &mut self,
        place: &Place,
        append: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.tabs.surface(place).is_none() {
            return;
        }
        let parent = place.parent();
        self.state
            .anchors
            .insert(parent.channel.clone(), (place.root.clone(), 0.));
        if append {
            self.append_tab();
        }
        if self.team == place.team {
            self.resume_place(parent, w, cx);
            self.scroll.target_post(&place.root);
        } else {
            self.save(cx);
            self.team(place.team.clone());
            self.tab_view.restoring = Some(parent);
        }
        cx.notify();
    }
    pub fn dismiss_pane(&mut self, place: &Place, w: &mut Window, cx: &mut Context<Self>) {
        let detached = self.state.tabs.surface(place) == Some(Surface::Window);
        self.state.tabs.dismiss(place);
        self.sync_panes(w, cx);
        if detached {
            self.persist();
            cx.notify();
            return;
        }
        self.panes.focused = None;
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        self.persist();
        cx.notify();
    }
}
