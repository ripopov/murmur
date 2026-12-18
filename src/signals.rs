//! GPUI inputs and typing labels. The server sees a channel and parent only.
use crate::{Murmur, accounts::Accounts};
use gpui_kit::{Context, Focusable, Task, Window};
use murmur_core::{
    Command, Event, Feature, Participants,
    signals::{Publisher, Writer, Writers},
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Session {
    writers: Writers,
    timer: Option<Task<()>>,
    pub members: Option<u64>,
    revision: u64,
    group: Option<(String, Participants)>,
    pub publisher: Publisher,
}
impl Session {
    pub fn clear_roster(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.group = None;
    }
    pub fn group(&self, room: &str) -> Option<&Participants> {
        self.group
            .as_ref()
            .filter(|(id, _)| id == room)
            .map(|(_, group)| group)
    }
}
impl Murmur {
    pub fn load_members(&mut self, room: String) {
        self.signals.clear_roster();
        if self
            .browser
            .members
            .get(&room)
            .is_some_and(|m| m.kind == "G")
        {
            self.request(Command::Participants(self.signals.revision, room));
        } else {
            self.request(Command::MemberCount(room));
        }
    }

    pub fn typing_changed(&mut self, w: &Window, cx: &Context<Self>) {
        let area = self.composer.read(cx);
        if (self.in_window() || self.foreground.get())
            && !self.channel.is_empty()
            && w.is_window_active()
            && area.focus_handle(cx).is_focused(w)
            && !area.value().trim().is_empty()
        {
            self.signals.publisher.typing(
                &self.channel,
                &self.reply,
                self.signals.members,
                &self.config,
                Instant::now(),
            );
        }
    }
    fn receive_typing(&mut self, writer: Writer, cx: &Context<Self>) {
        if !self.config.enabled(Feature::Typing)
            || writer.channel != self.channel
            || writer.root != self.reply
        {
            return;
        }
        self.load_profiles([writer.user.clone()], false);
        if self
            .signals
            .writers
            .observe(writer, Instant::now(), self.config.typing)
        {
            self.schedule_expiry(cx);
        }
    }
    fn schedule_expiry(&mut self, cx: &Context<Self>) {
        self.signals.timer = self.signals.writers.next_expiry().map(|at| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(at.saturating_duration_since(Instant::now()))
                    .await;
                let _ = this.update(cx, |v, cx| {
                    v.signals.writers.expire(Instant::now());
                    v.schedule_expiry(cx);
                    cx.notify();
                });
            })
        });
    }
    pub fn signal_event(&mut self, event: Event, cx: &Context<Self>) {
        match event {
            Event::Socket(output) => {
                self.leave_typing();
                self.signals.publisher.connect(output, Instant::now());
            }
            Event::Participants(rev, room, result)
                if rev == self.signals.revision && room == self.channel =>
            {
                if let Ok(group) = result {
                    let ids: Vec<_> = group.ids().map(str::to_owned).collect();
                    self.signals.members = Some(ids.len() as u64);
                    self.load_profiles(ids, false);
                    self.signals.group = Some((room, group));
                } else {
                    self.request(Command::MemberCount(room));
                }
            }
            Event::MemberCount(room, result) if room == self.channel => {
                self.signals.members = result.ok();
            }
            Event::Typing(writer) => self.receive_typing(writer, cx),
            Event::Posts(channel, posts) => {
                if let Some(time) = posts
                    .iter()
                    .filter(|p| !p.id.is_empty())
                    .map(|p| p.time)
                    .max()
                {
                    self.show_direct(&channel, Some(time));
                }
                for p in &posts {
                    self.signals.writers.posted(&channel, &p.root, &p.author);
                }
                self.merge(&channel, posts);
            }
            Event::LiveEdit(p) => {
                if let Some(row) = self.tools.feed.rows.iter_mut().find(|r| r.id == p.id) {
                    row.clone_from(&p);
                    self.tools.result_list.invalidate();
                }
                self.gallery.changed(&p);
                self.merge(&p.channel.clone(), vec![p]);
            }
            _ => {}
        }
    }
    pub fn leave_typing(&mut self) {
        self.signals.writers = Writers::default();
        self.signals.timer = None;
    }
    pub fn typing_label(&self) -> Option<String> {
        let mut users = self
            .signals
            .writers
            .users(&self.channel, &self.reply, Instant::now());
        let name = |user: &str| {
            self.contacts
                .people
                .get(user)
                .map_or_else(|| "Someone".to_owned(), murmur_core::Profile::display)
        };
        let first = name(users.next()?);
        let Some(other) = users.next() else {
            return Some(format!("{first} is typing…"));
        };
        Some({
            let more = users.count();
            if more == 0 {
                format!("{first} and {} are typing…", name(other))
            } else {
                format!("{first} and {} others are typing…", more + 1)
            }
        })
    }
}

#[derive(Default, Clone)]
pub struct InputClock {
    input: Rc<Cell<Option<Instant>>>,
    mouse: Rc<Cell<Option<gpui_kit::Point<gpui_kit::Pixels>>>>,
}
impl InputClock {
    pub fn record(&self) {
        self.input.set(Some(Instant::now()));
    }
    pub fn motion(&self, point: gpui_kit::Point<gpui_kit::Pixels>) {
        if self
            .mouse
            .replace(Some(point))
            .is_some_and(|last| last != point)
        {
            self.record();
        }
    }
    pub fn watch(&self, cx: &Context<Accounts>) -> Task<()> {
        let evidence = self.input.clone();
        let native = crate::idle::samples();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                if let Ok(at) = native.try_recv()
                    && evidence.get().is_none_or(|current| current < at)
                {
                    evidence.set(Some(at));
                }
                let Some(seen) = evidence.get() else {
                    continue;
                };
                if this
                    .update(cx, |v, cx| v.record_activity(seen, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }
}
