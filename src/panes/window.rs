//! The native window is only a host. Closing the account, removing a view
//! or losing authorization retires the host even if opening is still pending.
use super::{Murmur, Panes, Place, Surface};
use crate::placement::Origin;
use gpui_kit::{
    AnyWindowHandle, App, EntityId, Focusable, InputPreference, Subscription, WeakEntity, Window,
    component::ActiveTheme, div, prelude::*,
};

struct ThreadWindow {
    owner: WeakEntity<Murmur>,
    input: EntityId,
    origin: Origin,
    _keys: Subscription,
}

impl ThreadWindow {
    fn new(
        owner: WeakEntity<Murmur>,
        input: EntityId,
        origin: Origin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let handle = w.window_handle();
        let receiver = owner.clone();
        let keys = cx.intercept_keystrokes(move |e, w, cx| {
            if w.window_handle() == handle
                && !matches!(e.input_preference, InputPreference::CharacterInput)
            {
                let _ = receiver.update(cx, |v, cx| {
                    v.thread_key(input, e, w, cx);
                });
            }
        });
        if let Some(view) = owner.upgrade() {
            cx.observe(&view, |_, _, cx| cx.notify()).detach();
            view.update(cx, |v, cx| {
                if let Some(entry) = v.panes.windows.get_mut(&input) {
                    *entry = Some(handle);
                    v.in_chat(input, |v| {
                        v.scroll.invalidate();
                        v.composer.read(cx).focus_handle(cx).focus(w, cx);
                    });
                }
            });
        }
        let closed = owner.clone();
        w.on_window_should_close(cx, move |_, cx| {
            let _ = closed.update(cx, |v, cx| v.retire_window(input, handle, cx));
            true
        });
        cx.observe_window_bounds(w, Self::capture).detach();
        cx.observe_window_activation(w, |v, w, cx| {
            if !w.is_window_active() {
                let _ = v.owner.update(cx, |app, cx| {
                    app.in_chat(v.input, |app| {
                        if app.voice.as_ref().is_some_and(|r| r.slot == app.slot()) {
                            app.cancel_recording();
                        }
                    });
                    cx.notify();
                });
            }
            cx.notify();
        })
        .detach();
        Self {
            owner,
            input,
            origin,
            _keys: keys,
        }
    }

    fn capture(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |v, cx| {
            let Some(pane) = v.panes.live.iter().find(|p| p.id() == self.input) else {
                return;
            };
            let root = &pane.place.root;
            if let Some(frame) = self.origin.frame(w, v.state.tabs.frame(root), cx)
                && v.state.tabs.place_window(root, frame)
            {
                v.persist();
            }
        });
    }
}
impl Render for ThreadWindow {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let child = self
            .owner
            .update(cx, |v, cx| {
                if v.gallery.visible(w) {
                    v.gallery_view(w, cx).into_any_element()
                } else {
                    v.pane_view(self.input, crate::chrome::viewport(w).width.into(), w, cx)
                }
            })
            .ok();
        let body = div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when_some(child, ParentElement::child);
        crate::chrome::frame(
            "Murmur · Thread",
            body,
            w,
            cx,
            cx.listener(|v, _, w, cx| {
                v.capture(w, cx);
                let _ = v.owner.update(cx, |app, cx| {
                    app.retire_window(v.input, w.window_handle(), cx);
                });
                w.remove_window();
            }),
        )
    }
}

fn remove(handle: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, w, _| w.remove_window());
    });
}

impl Panes {
    pub fn host(&self, id: EntityId) -> Option<AnyWindowHandle> {
        self.windows.get(&id).copied().flatten()
    }
    pub fn close_all(&mut self, cx: &mut App) {
        for (_, handle) in self.windows.drain() {
            if let Some(handle) = handle {
                remove(handle, cx);
            }
        }
        self.live.clear();
        self.checking.clear();
        self.pending = None;
        self.focused = None;
    }
}

impl Murmur {
    pub fn in_window(&self) -> bool {
        self.panes.scoped && self.panes.windows.contains_key(&self.composer.entity_id())
    }
    fn retire_window(&mut self, id: EntityId, handle: AnyWindowHandle, cx: &mut Context<Self>) {
        if self.panes.host(id) == Some(handle) {
            self.gallery.retire(handle);
            self.panes.windows.remove(&id);
            if let Some(p) = self.panes.take(id) {
                self.state.tabs.dismiss(&p.place);
                self.persist();
            }
            cx.notify();
        }
    }

    fn popup(&mut self, id: EntityId, place: &Place, cx: &mut Context<Self>) {
        if self.panes.windows.contains_key(&id) {
            return;
        }
        self.panes.windows.insert(id, None);
        let owner = cx.weak_entity();
        let user = self
            .contacts
            .people
            .get(&self.me)
            .map_or_else(String::new, |p| format!("@{} · ", p.username));
        let title = format!("Murmur · Thread · {} · {user}{}", place.title, self.host);
        let origin = Origin::default();
        let options = origin.thread_options(self.state.tabs.frame(&place.root), cx);
        cx.defer(move |cx| {
            let Some(view) = owner.upgrade() else { return };
            if !view.read(cx).panes.windows.contains_key(&id) {
                return;
            }
            let builder = owner.clone();
            let open = gpui_kit::open_window(options, cx, move |w, cx| {
                w.set_window_title(&title);
                cx.new(|cx| ThreadWindow::new(builder, id, origin, w, cx))
            });
            cx.spawn(async move |cx| {
                let result = open.await;
                cx.update(|cx| match result {
                    Ok((handle, _)) => {
                        if owner
                            .upgrade()
                            .is_none_or(|a| a.read(cx).panes.host(id) != Some(handle))
                        {
                            remove(handle, cx);
                        }
                    }
                    Err(_) => {
                        let _ = owner.update(cx, |v, cx| {
                            if v.panes.windows.remove(&id).is_some()
                                && let Some(pane) = v.panes.live.iter().find(|p| p.id() == id)
                            {
                                v.state.tabs.present(pane.place.clone(), Surface::Dock);
                                v.notice = "Cannot open a separate window. Thread docked.";
                                v.persist();
                                cx.notify();
                            }
                        });
                    }
                });
            })
            .detach();
        });
    }

    pub(super) fn sync_windows(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.panes.windows.retain(|id, handle| {
            let keep = self.panes.live.iter().any(|p| {
                p.id() == *id && self.state.tabs.surface(&p.place) == Some(Surface::Window)
            });
            if !keep && let Some(handle) = handle {
                self.gallery.retire(*handle);
                remove(*handle, cx);
            }
            keep
        });
        if !self.browser.loaded {
            return;
        }
        let targets = self
            .state
            .tabs
            .windows()
            .iter()
            .chain(self.state.tabs.dock().filter(|p| p.team != self.team))
            .filter(|place| {
                place.valid()
                    && self
                        .panes
                        .find(place)
                        .is_none_or(|id| !self.panes.windows.contains_key(&id))
            })
            .cloned()
            .collect::<Vec<_>>();
        for place in targets {
            if self.panes.find(&place).is_none() {
                if self.team != place.team {
                    if self.teams.iter().any(|t| t.id == place.team)
                        && self.panes.checking.get(&place.team) != Some(&self.access_revision)
                    {
                        self.panes
                            .checking
                            .insert(place.team.clone(), self.access_revision);
                        self.request(murmur_core::Command::Channels(
                            self.access_revision,
                            place.team,
                        ));
                    }
                    continue;
                }
                if !self.browser.members.contains_key(&place.channel) {
                    continue;
                }
                self.new_pane(place.clone(), w, cx);
            }
            if self.state.tabs.surface(&place) == Some(Surface::Window)
                && let Some(input) = self.panes.find(&place)
            {
                self.popup(input, &place, cx);
            }
        }
    }
    /// Never reuse a directory from another team just because it has a DM
    /// with the same channel ID. Validate the saved destination's team too.
    pub fn pane_directory(
        &mut self,
        team: &str,
        members: &murmur_core::Memberships,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panes.checking.remove(team) != Some(self.access_revision) {
            return;
        }
        self.state.retain_rooms(team, members);
        let places = self
            .state
            .tabs
            .windows()
            .iter()
            .chain(self.state.tabs.dock())
            .filter(|p| {
                p.team == team && members.contains_key(&p.channel) && self.panes.find(p).is_none()
            })
            .cloned()
            .collect::<Vec<_>>();
        for place in places {
            self.new_pane(place, w, cx);
        }
        self.persist();
    }
    pub(super) fn focus_window(&self, place: &Place, cx: &mut Context<Self>) {
        if let Some(handle) = self.panes.find(place).and_then(|id| self.panes.host(id)) {
            let _ = handle.update(cx, |_, w, cx| {
                cx.activate(true);
                w.activate_window();
            });
        }
    }
    pub(super) fn move_from_window(&self, place: &Place, surface: Surface, cx: &mut Context<Self>) {
        if self.panes.live.iter().any(|p| p.place.same(place))
            && self.state.tabs.surface(place) == Some(Surface::Window)
        {
            cx.emit(crate::AccountEvent::Thread(place.clone(), surface));
        }
    }
}
