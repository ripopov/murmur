use super::{Change, Key, Murmur, Scope, Target};
use crate::AccountEvent;
use gpui_kit::{Context, Window};
use murmur_core::{
    Command, Event, Membership,
    alerts::{self, Incoming},
};

fn visible(focused: bool, active: (&str, &str), incoming: (&str, &str), collapsed: bool) -> bool {
    focused
        && active.0 == incoming.0
        && (active.1 == incoming.1 || !collapsed && active.1.is_empty())
}

impl Murmur {
    pub fn clear_alerts(&mut self, cx: &mut Context<Self>) {
        self.waiting_alerts.clear();
        cx.emit(AccountEvent::Alerts(Change::Clear));
    }
    pub fn revoke_alerts(&mut self, scope: &Scope, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.notifications {
            f.revoke(scope);
        }
        self.waiting_alerts.retain(|p| {
            if scope.team() {
                p.team != scope.id()
            } else {
                p.channel != scope.id()
            }
        });
        cx.emit(AccountEvent::Alerts(Change::Revoke(scope.clone())));
    }
    pub fn observe_alerts(&mut self, event: &Event, w: &Window, cx: &mut Context<Self>) {
        let read = |channel: &str, root: &str, at| {
            Change::Read(
                Key {
                    channel: channel.into(),
                    root: root.into(),
                },
                at,
            )
        };
        let change = match event {
            Event::Activity(p) if self.state.alerts.enabled => {
                if self.contacts.people.get(&self.me).is_none() {
                    if self.waiting_alerts.len() >= 16 {
                        self.waiting_alerts.pop_front();
                    }
                    self.waiting_alerts.push_back(p.as_ref().clone());
                    self.load_profiles([self.me.clone()], false);
                } else {
                    self.alert(p, None, w, cx);
                }
                return;
            }
            Event::AlertContext(revision, Some(r)) if *revision == self.access_revision => {
                self.alert(&r.post, Some(&r.room), w, cx);
                return;
            }
            Event::Marked(m, Ok(at)) if !m.manual => {
                read(&m.channel, m.thread.as_ref().map_or("", |(_, id)| id), *at)
            }
            Event::Member(id, true, _, _) => Change::Revoke(Scope::Channel(id.clone())),
            Event::Member(id, false, Some(at), _) => read(id, "", *at),
            Event::ThreadState(_, id, Some(t)) => read(&t.root.channel, id, t.state.last_viewed),
            Event::Deleted(p) => {
                self.waiting_alerts
                    .retain(|v| ![&v.id, &v.root].contains(&&p.id));
                Change::Remove(p.id.clone())
            }
            _ => return,
        };
        cx.emit(AccountEvent::Alerts(change));
    }
    pub fn pending_alerts(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.contacts.people.get(&self.me).is_some() {
            while let Some(p) = self.waiting_alerts.pop_front() {
                self.alert(&p, None, w, cx);
            }
        }
    }
    fn alert(
        &self,
        p: &Incoming,
        background: Option<&Membership>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.contacts.people.get(&self.me) else {
            return;
        };
        let Some(room) = self.browser.members.get(&p.channel).or(background) else {
            self.request(Command::AlertContext(
                self.access_revision,
                Box::new(p.clone()),
            ));
            return;
        };
        let followed = self
            .inbox
            .active
            .as_ref()
            .filter(|t| t.root.id == p.root)
            .or_else(|| self.inbox.queue.find(&p.root))
            .map(|t| &t.state);
        let collapsed = self.inbox.collapsed;
        let context = alerts::Context {
            local: self.state.alerts,
            profile,
            room,
            followed,
            collapsed,
            visible: visible(
                self.reading_visible(w),
                (&self.channel, &self.reply),
                (&p.channel, &p.root),
                collapsed,
            ),
            now: jiff::Timestamp::now().as_millisecond(),
        };
        let Some(mut banner) = context.decide(p) else {
            return;
        };
        let thread = if collapsed {
            p.root.clone()
        } else {
            String::new()
        };
        let team = if p.team.is_empty() && !thread.is_empty() {
            self.team.clone()
        } else {
            p.team.clone()
        };
        let target = Target {
            key: Key {
                channel: p.channel.clone(),
                root: thread,
            },
            team,
            time: p.time,
        };
        if let Some(event) = banner.sound.take()
            && let Some(cue) = self.state.sounds.cue(event)
        {
            if cfg!(target_os = "linux") && cue.source == alerts::sounds::Source::System {
                banner.sound = Some(event);
            } else {
                let _ = crate::sound::play(cue);
            }
        }
        if !w.is_window_active() {
            w.request_attention();
        }
        cx.emit(AccountEvent::Alerts(Change::New {
            banner,
            post: p.id.clone(),
            target,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_focused_destination() {
        let room = ("a", "");
        let thread = ("a", "thread");
        for focused in [false, true] {
            for collapsed in [false, true] {
                assert_eq!(visible(focused, room, room, collapsed), focused);
                assert_eq!(visible(focused, thread, thread, collapsed), focused);
                assert_eq!(
                    visible(focused, room, thread, collapsed),
                    focused && !collapsed
                );
                assert!(!visible(focused, thread, room, collapsed));
                assert!(!visible(focused, thread, ("a", "other"), collapsed));
                assert!(!visible(focused, room, ("b", ""), collapsed));
            }
        }
    }
}
