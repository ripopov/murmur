//! Drafts, pending messages and access rights belong to the account.
//! Destination tabs, history and viewport anchors belong to the active view.
use super::{HashMap, Workspace};
use crate::{
    navigation::{Place, Tabs},
    workspaces::ALL,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Resting {
    tabs: Tabs,
    anchors: HashMap<String, (String, f32)>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Views {
    active: String,
    others: Arc<HashMap<String, Resting>>,
}

impl Workspace {
    #[must_use]
    pub fn view(&self) -> &str {
        if self.views.active.is_empty() {
            ALL
        } else {
            &self.views.active
        }
    }

    /// The caller confirms membership in the view before handing it to the
    /// account. A newly created view starts without any previous history.
    pub fn select_view(&mut self, view: &str, available: &[String]) -> bool {
        let keep = |id: &str| available.iter().any(|a| a == id);
        if !keep(view) {
            return false;
        }
        if self.views.others.keys().any(|id| !keep(id)) {
            Arc::make_mut(&mut self.views.others).retain(|key, _| keep(key));
        }
        if view == self.view() {
            return false;
        }
        let old = self.view().to_owned();
        let other = Arc::make_mut(&mut self.views.others);
        let mut next = other.remove(view).unwrap_or_default();
        std::mem::swap(&mut self.tabs, &mut next.tabs);
        std::mem::swap(&mut self.anchors, &mut next.anchors);
        if keep(&old) {
            other.insert(old, next);
        }
        view.clone_into(&mut self.views.active);
        if let Some(p) = self.tabs.current() {
            self.team.clone_from(&p.team);
            self.channel.clone_from(&p.channel);
            self.thread.clone_from(&p.root);
        } else {
            self.thread.clear();
        }
        true
    }

    pub(super) fn retain_targets(&mut self, keep: impl Fn(&Place) -> bool) {
        self.tabs.retain(&keep);
        if !self.views.others.is_empty() {
            for view in Arc::make_mut(&mut self.views.others).values_mut() {
                view.tabs.retain(&keep);
            }
        }
    }

    pub(super) fn remove_anchors(&mut self, related: impl Fn(&str) -> bool) {
        self.anchors.retain(|slot, _| !related(slot));
        if !self.views.others.is_empty() {
            for view in Arc::make_mut(&mut self.views.others).values_mut() {
                view.anchors.retain(|slot, _| !related(slot));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::{Action, Page};
    fn chat(channel: &str) -> Place {
        Place {
            team: "office".into(),
            channel: channel.into(),
            title: channel.into(),
            root: String::new(),
            page: Page::Chat,
        }
    }

    #[test]
    fn separate_views_share_drafts_but_not_anchors_history_or_pins() -> crate::fixture::Test {
        let mut state = Workspace::default();
        let allow = [ALL.into(), "focus".into()];
        state.tabs.visit(chat("design"), false);
        state.tabs.apply(Action::Pin(0));
        state.tabs.visit(chat("sales"), false);
        state.anchors.insert("design".into(), ("early".into(), 3.));
        state.edit("design", "shared".into());
        assert!(!state.select_view("missing", &allow));
        assert!(state.select_view("focus", &allow));
        assert!(state.anchors.is_empty());
        assert!(!state.tabs.can_step(false));
        assert_eq!(state.drafts["design"], "shared");
        state.tabs.visit(chat("design"), false);
        state.anchors.insert("design".into(), ("later".into(), 44.));
        let mut restored: Workspace = serde_json::from_slice(&serde_json::to_vec(&state)?)?;
        assert!(restored.select_view(ALL, &allow));
        assert_eq!(restored.channel, "sales");
        assert!(restored.tabs.items()[0].pinned);
        assert!(restored.tabs.can_step(false));
        assert_eq!(restored.anchors["design"].0, "early");
        assert!(restored.select_view("focus", &allow));
        assert_eq!(restored.channel, "design");
        assert!(!restored.tabs.items()[0].pinned);
        assert_eq!(restored.anchors["design"].0, "later");
        restored.select_view(ALL, &allow);
        restored.evict_room("design");
        restored.select_view("focus", &allow);
        assert!(restored.tabs.items().is_empty());
        assert!(restored.anchors.is_empty());
        assert_eq!(restored.drafts["design"], "shared");
        Ok(())
    }

    #[test]
    fn removing_an_account_from_a_view_forgets_only_its_navigation() {
        let mut state = Workspace::default();
        let allow = [ALL.into(), "focus".into(), "office".into()];
        state.tabs.visit(chat("design"), false);
        for id in ["focus", "office"] {
            state.select_view(id, &allow);
            state.tabs.visit(chat(id), false);
        }
        assert!(!state.select_view("office", &[ALL.into(), "office".into()]));
        state.select_view("focus", &allow);
        assert!(state.tabs.current().is_none());
        state.select_view(ALL, &allow);
        assert_eq!(state.channel, "design");
        state.select_view("office", &allow);
        assert_eq!(state.channel, "office");
        state.select_view(ALL, &[ALL.into()]);
        state.select_view("office", &allow);
        assert!(state.tabs.current().is_none());
    }
}
