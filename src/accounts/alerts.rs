//! Keep notification destinations inside the originating window. OS buttons
//! only carry action names and an opaque ticket, never server or login data.
#[cfg(target_os = "linux")]
mod linux;
mod policy;

use super::{Accounts, Murmur};
#[cfg(target_os = "linux")]
use async_channel::Sender;
use gpui_kit::{Context, EntityId, Window};
use murmur_core::{
    activity::{Key, Target},
    alerts::Banner,
    links::{Destination, Target as Link},
    manage::Scope,
};
use std::collections::BTreeMap;

pub enum Change {
    New {
        banner: Banner,
        post: String,
        target: Target,
    },
    Read(Key, i64),
    Remove(String),
    Revoke(Scope),
    Clear,
}
struct Route {
    owner: EntityId,
    target: Target,
    post: String,
    #[cfg(target_os = "linux")]
    _cancel: Sender<()>,
}
impl Change {
    fn replaces(&self, target: &Target, post: &str) -> bool {
        match self {
            Self::New { target: next, .. } => next.key == target.key && next.time >= target.time,
            Self::Read(key, at) => key == &target.key && *at >= target.time,
            Self::Remove(id) => id == post || *id == target.key.root,
            Self::Revoke(Scope::Channel(id)) => id == &target.key.channel,
            Self::Revoke(Scope::Team(id)) => id == &target.team,
            Self::Clear => true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Open,
    Read,
    Closed,
}
impl Action {
    fn from_id(id: Option<&str>) -> Self {
        match id {
            None | Some("default") => Self::Open,
            Some("read") => Self::Read,
            Some(_) => Self::Closed,
        }
    }
}

pub(super) struct Center {
    next: u64,
    live: BTreeMap<u64, Route>,
    #[cfg(target_os = "linux")]
    feedback: Sender<(u64, Action)>,
}

impl Center {
    pub fn new(w: &Window, cx: &Context<Accounts>) -> Self {
        let (feedback, incoming) = async_channel::unbounded();
        cx.spawn_in(w, async move |this, cx| {
            while let Ok((id, action)) = incoming.recv().await {
                if this
                    .update_in(cx, |v, w, cx| v.respond(id, action, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        #[cfg(not(target_os = "linux"))]
        cx.on_system_notification_response(move |reply, _| {
            if let Ok(id) = reply.tag.parse() {
                let _ = feedback.try_send((id, Action::from_id(reply.action_id.as_deref())));
            }
        });
        Self {
            next: 0,
            live: BTreeMap::new(),
            #[cfg(target_os = "linux")]
            feedback,
        }
    }
    fn dismiss(&mut self, id: u64, cx: &Context<Accounts>) -> Option<Route> {
        let route = self.live.remove(&id)?;
        #[cfg(target_os = "linux")]
        let _ = cx;
        #[cfg(not(target_os = "linux"))]
        cx.dismiss_system_notification(&id.to_string()).detach();
        Some(route)
    }
    pub fn clear(&mut self, owner: EntityId, cx: &Context<Accounts>) {
        self.receive(owner, &Change::Clear, cx);
    }
    pub fn receive(&mut self, owner: EntityId, change: &Change, cx: &Context<Accounts>) {
        let removed: Vec<_> = self
            .live
            .iter()
            .filter_map(|(id, r)| {
                (owner == r.owner && change.replaces(&r.target, &r.post)).then_some(*id)
            })
            .collect();
        for id in removed {
            self.dismiss(id, cx);
        }
        let Change::New {
            banner,
            post,
            target,
        } = change
        else {
            return;
        };
        if self
            .live
            .values()
            .any(|r| r.owner == owner && r.target.key == target.key)
        {
            return;
        }
        // Also bound retained state on desktops that never report dismissals.
        if self.live.len() >= 32
            && let Some(&id) = self.live.keys().next()
        {
            self.dismiss(id, cx);
        }
        self.next = self.next.wrapping_add(1);
        let id = self.next;
        #[cfg(target_os = "linux")]
        let cancel = linux::deliver(id, banner.clone(), self.feedback.clone(), cx);
        #[cfg(not(target_os = "linux"))]
        cx.show_system_notification(gpui_kit::SystemNotification {
            tag: id.to_string().into(),
            title: banner.title.clone().into(),
            body: banner.body.clone().into(),
            actions: vec![gpui_kit::SystemNotificationAction {
                id: "read".into(),
                label: "Mark as read".into(),
            }],
        });
        self.live.insert(
            id,
            Route {
                owner,
                target: target.clone(),
                post: post.clone(),
                #[cfg(target_os = "linux")]
                _cancel: cancel,
            },
        );
    }
}
impl Accounts {
    fn respond(&mut self, id: u64, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let Some(route) = self.alerts.dismiss(id, cx) else {
            return;
        };
        let Some(index) = self.tabs.iter().position(|v| v.entity_id() == route.owner) else {
            return;
        };
        if self.tabs[index].read(cx).me.is_empty() {
            return;
        }
        match action {
            Action::Closed => return,
            Action::Read => self.tabs[index].update(cx, |v, _| v.read_overview(vec![route.target])),
            Action::Open => {
                self.select(index, w, cx);
                self.tabs[index].update(cx, |v, cx| v.open_alert(route, w, cx));
                cx.activate(true);
                w.activate_window();
            }
        }
        cx.notify();
    }
}

impl Murmur {
    fn open_alert(&mut self, route: Route, w: &mut Window, cx: &mut Context<Self>) {
        let team = self
            .teams
            .iter()
            .find(|t| t.id == route.target.team)
            .map(|t| t.slug.clone());
        if !route.target.team.is_empty() && team.is_none() {
            self.notice = "This team is no longer available.";
        } else {
            self.pending_link = Some(Destination {
                team,
                target: Link::Post(route.post),
            });
            self.continue_link(w, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target(root: &str) -> Target {
        Target {
            key: Key {
                channel: "design".into(),
                root: root.into(),
            },
            team: "orbit".into(),
            time: 100,
        }
    }
    #[test]
    fn read_and_revoke_only_clear_covered_destinations() {
        let reply = target("root");
        let room = target("");
        let channel = Change::Read(room.key.clone(), 101);
        assert!(channel.replaces(&room, "p"));
        assert!(!channel.replaces(&reply, "p"));
        assert!(!Change::Read(reply.key.clone(), 99).replaces(&reply, "p"));
        assert!(Change::Read(reply.key.clone(), 100).replaces(&reply, "p"));
        assert!(!Change::Revoke(Scope::Team("other".into())).replaces(&reply, "p"));
        assert!(Change::Revoke(Scope::Channel("design".into())).replaces(&reply, "p"));
        assert!(Change::Remove("root".into()).replaces(&reply, "p"));
        assert!(!Change::Remove("older".into()).replaces(&reply, "p"));
        assert!(Change::Clear.replaces(&reply, "p"));
        assert!(Action::from_id(Some("unsupported")) == Action::Closed);
    }
}
