//! Thread presentation belongs to the encrypted account view. This module
//! handles only destinations, never a post cache, a connection or a draft.
use super::{Book, Page, Place, Tabs};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Dock,
    Window,
    Tab,
}

/// Logical pixels, so the main window and other detached threads can move
/// independently. The frontend resolves display changes before placement.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub origin: [f32; 2],
    pub size: [f32; 2],
    pub maximized: bool,
    #[serde(default)]
    pub inset: f32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Panes {
    dock: Option<Place>,
    windows: Vec<Place>,
    #[serde(default)]
    frames: HashMap<String, Frame>,
    independent: bool,
    width: Option<u16>,
}

// Flatten the old central-only entry so pre-dock histories remain readable.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Visit {
    #[serde(flatten)]
    pub place: Place,
    #[serde(default)]
    pub dock: Option<Place>,
}

fn thread(place: &Place) -> bool {
    place.page == Page::Chat && !place.root.is_empty() && place.valid()
}

impl Panes {
    pub fn remove(&mut self, place: &Place) {
        if self.dock.as_ref().is_some_and(|p| p.same(place)) {
            self.dock = None;
        }
        self.windows.retain(|p| !p.same(place));
        if !place.root.is_empty() && !self.windows.iter().any(|p| p.root == place.root) {
            self.frames.remove(&place.root);
        }
    }
    pub fn retain(&mut self, keep: &impl Fn(&Place) -> bool) {
        if self.dock.as_ref().is_some_and(|p| !keep(p)) {
            self.dock = None;
        }
        self.windows.retain(keep);
        self.frames
            .retain(|root, _| self.windows.iter().any(|p| p.root == *root));
    }
    fn adjust(&mut self, place: &Place) {
        self.remove(place);
        if !self.independent
            && place.page == Page::Chat
            && place.root.is_empty()
            && self
                .dock
                .as_ref()
                .is_some_and(|p| p.channel != place.channel)
        {
            self.dock = None;
        }
    }
}

impl Book {
    pub fn location(&self) -> Option<Visit> {
        self.current().map(|p| Visit {
            place: p.clone(),
            dock: self.panes.dock.clone(),
        })
    }

    pub fn different(&self, visit: &Visit) -> bool {
        self.current().is_some_and(|p| !p.same(&visit.place))
            || match (&self.panes.dock, &visit.dock) {
                (Some(a), Some(b)) => !a.same(b),
                (None, None) => false,
                _ => true,
            }
    }

    pub fn adjust(&mut self) {
        if let Some(place) = self
            .overlay
            .as_ref()
            .or_else(|| self.items.get(self.active).map(|t| &t.place))
        {
            self.panes.adjust(place);
        }
    }

    fn release_tab(&mut self, place: &Place) {
        if let Some(i) = self.items.iter().position(|t| t.place.same(place)) {
            self.items.remove(i);
            if i < self.active {
                self.active -= 1;
            }
            self.active = self.active.min(self.items.len().saturating_sub(1));
        }
    }

    fn dock(&mut self, place: Place) {
        self.release_tab(&place);
        self.panes.remove(&place);
        self.overlay = None;
        if self.items.is_empty()
            || (!self.panes.independent
                && self.items.get(self.active).is_some_and(|t| {
                    !t.pinned && t.place.root.is_empty() && t.place.channel != place.channel
                }))
        {
            self.choose(place.parent(), false);
        }
        self.panes.dock = Some(place);
    }
    pub fn restore(&mut self, location: Visit) {
        self.panes.dock = None;
        self.choose(location.place, false);
        if let Some(dock) = location.dock.filter(thread)
            && !self.current().is_some_and(|p| p.same(&dock))
        {
            // The saved central destination already carries its own context.
            // In particular a pinned or independently tabbed conversation can
            // coexist with a dock belonging to a different channel.
            self.release_tab(&dock);
            self.panes.remove(&dock);
            self.panes.dock = Some(dock);
        }
    }
}
impl Place {
    #[must_use]
    pub fn parent(&self) -> Self {
        Self {
            page: Page::Chat,
            root: String::new(),
            ..self.clone()
        }
    }
}

impl Tabs {
    #[must_use]
    pub fn dock(&self) -> Option<&Place> {
        self.0.panes.dock.as_ref()
    }
    #[must_use]
    pub fn windows(&self) -> &[Place] {
        &self.0.panes.windows
    }
    #[must_use]
    pub fn frame(&self, root: &str) -> Option<Frame> {
        self.0.panes.frames.get(root).copied()
    }
    pub fn place_window(&mut self, root: &str, frame: Frame) -> bool {
        if self.frame(root) == Some(frame) || !self.windows().iter().any(|p| p.root == root) {
            return false;
        }
        Arc::make_mut(&mut self.0)
            .panes
            .frames
            .insert(root.into(), frame);
        true
    }
    #[must_use]
    pub fn surface(&self, place: &Place) -> Option<Surface> {
        if self.dock().is_some_and(|d| d.same(place)) {
            Some(Surface::Dock)
        } else if self.windows().iter().any(|d| d.same(place)) {
            Some(Surface::Window)
        } else if self.items().iter().any(|t| t.place.same(place)) {
            Some(Surface::Tab)
        } else {
            None
        }
    }
    #[must_use]
    pub fn contextual(&self) -> bool {
        !self.0.panes.independent
    }
    pub fn set_contextual(&mut self, follow: bool) {
        Arc::make_mut(&mut self.0).panes.independent = !follow;
    }
    pub fn resize(&mut self, width: u16) {
        Arc::make_mut(&mut self.0).panes.width = Some(width);
    }
    /// Keep a manual split while there is room on both sides. A temporary
    /// small viewport never overwrites the user's preferred size.
    #[must_use]
    pub fn dock_width(&self, space: u16, comfortable: u16) -> u16 {
        let minimum = 300.min(space / 2);
        self.0.panes.width.map_or_else(
            || comfortable.min(space.div_ceil(2)),
            |width| width.clamp(minimum, space - minimum),
        )
    }

    pub fn present(&mut self, place: Place, surface: Surface) -> bool {
        if !thread(&place) {
            return false;
        }
        if surface == Surface::Tab {
            return self.visit(place, true);
        }
        if self.surface(&place) == Some(surface) && !(surface == Surface::Dock && self.overlay()) {
            return false;
        }
        let book = Arc::make_mut(&mut self.0);
        if surface == Surface::Dock {
            book.remember();
            book.dock(place);
        } else {
            book.release_tab(&place);
            book.panes.remove(&place);
            if book.items.is_empty() {
                book.choose(place.parent(), false);
            }
            book.panes.windows.push(place);
        }
        true
    }
    pub fn dismiss(&mut self, place: &Place) {
        let book = Arc::make_mut(&mut self.0);
        if book.panes.dock.as_ref().is_some_and(|p| p.same(place)) {
            book.remember();
        }
        book.panes.remove(place);
    }
}
