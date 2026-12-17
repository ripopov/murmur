//! Explicit consent and transient, account-local reads of disappearing posts.
mod compose;
mod files;
mod view;

use crate::Murmur;
use compose::Form;
use gpui_kit::{Context, Task, Window};
use murmur_core::{
    Command, Post,
    burn::{Change, Opened, Reply, Request},
    transfer::{Control, Id},
};
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

#[derive(Default)]
struct Entry {
    pending: Option<Control>,
    open: Option<Opened>,
    preview: Option<files::Preview>,
    loading_file: bool,
    error: &'static str,
}

impl Drop for Entry {
    fn drop(&mut self) {
        if let Some(c) = &self.pending {
            let _ = c.cancel();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Open,
    Erase,
}
struct Confirm {
    id: String,
    action: Action,
    remember: bool,
}

#[derive(Default)]
pub struct State {
    entries: HashMap<String, Entry>,
    early: VecDeque<Change>,
    prompt: Option<Confirm>,
    timer: Option<Task<()>>,
    pub form: Option<Form>,
}

impl State {
    pub fn cover(&mut self) {
        self.entries.clear();
        self.prompt = None;
    }
    fn forget(&mut self, id: &str) {
        self.entries.remove(id);
        if self.prompt.as_ref().is_some_and(|p| p.id == id) {
            self.prompt = None;
        }
    }
}

impl Murmur {
    fn find_burn(&self, id: &str) -> Option<&Post> {
        self.timeline
            .rows
            .iter()
            .find(|p| p.id == id && p.channel == self.channel && p.burn.is_some())
    }
    fn ask_burn(&mut self, id: &str, action: Action, cx: &mut Context<Self>) {
        let Some(post) = self.find_burn(id) else {
            return;
        };
        let mine = post.author == self.me;
        let read = post
            .burn
            .as_ref()
            .is_some_and(|stamp| stamp.opened_until.is_some());
        if action == Action::Open && (mine || read || self.state.skip_reveal_warning) {
            self.start_burn(id, action);
        } else {
            self.burn.prompt = Some(Confirm {
                id: id.to_owned(),
                action,
                remember: false,
            });
        }
        self.scroll.invalidate();
        cx.notify();
    }
    fn start_burn(&mut self, id: &str, action: Action) {
        let Some(post) = self.find_burn(id).cloned() else {
            return;
        };
        let entry = self.burn.entries.entry(id.to_owned()).or_default();
        if entry.pending.is_some() {
            return;
        }
        let control = Control::default();
        entry.pending = Some(control.clone());
        entry.error = "";
        let request = match action {
            Action::Open => Request::Open(Box::new(post)),
            Action::Erase => Request::Erase(Box::new(post)),
        };
        self.request(Command::Burn(request, control));
    }
    fn confirm_burn(&mut self, cx: &mut Context<Self>) {
        if let Some(prompt) = self.burn.prompt.take() {
            if prompt.remember && prompt.action == Action::Open {
                self.state.skip_reveal_warning = true;
                self.persist();
            }
            self.start_burn(&prompt.id, prompt.action);
        }
        self.scroll.invalidate();
        cx.notify();
    }
    fn forget_burn(&mut self, id: &str) {
        self.burn.forget(id);
        if let Some(p) = self.find_burn(id).cloned() {
            self.timeline.delete(&p);
        }
        self.tools.feed.remove(id);
        self.scroll.invalidate();
    }

    pub fn burn_result(
        &mut self,
        ticket: Id,
        reply: Result<Reply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.burn.form.as_ref().is_some_and(|f| f.waiting(ticket)) {
            self.sent_burn(reply, w, cx);
            return;
        }
        let Some((id, entry)) = self
            .burn
            .entries
            .iter_mut()
            .find(|(_, e)| e.pending.as_ref().is_some_and(|c| c.id() == ticket))
        else {
            return;
        };
        entry.pending = None;
        match reply {
            Ok(Reply::Erased(gone)) if gone == *id => self.forget_burn(&gone),
            Ok(Reply::Open(opened))
                if opened.post.id == *id && opened.post.channel == self.channel =>
            {
                self.timeline.merge((*opened.post).clone());
                entry.open = Some(opened);
            }
            Ok(Reply::Preview(view)) if entry.open.is_some() && entry.loading_file => {
                entry.loading_file = false;
                entry.preview = Some(files::Preview::new(view, cx));
            }
            Err(msg) if entry.loading_file => {
                entry.loading_file = false;
                entry.error = msg;
            }
            Err(msg) => {
                entry.preview = None;
                entry.error = msg;
                entry.open = None;
            }
            _ => return,
        }
        self.scroll.invalidate();
    }

    pub fn burn_changed(&mut self, change: Change) {
        let id = change.id();
        if let Change::Removed(_) = &change {
            self.forget_burn(id);
        } else if let Some(p) = self.timeline.rows.iter_mut().find(|p| p.id == id) {
            change.apply(p, &self.me);
            self.scroll.invalidate();
            return;
        }
        // A socket event may arrive while the corresponding page is loading.
        // Store only IDs, counts and deadlines, never live message bodies.
        if self.burn.early.len() >= 512 {
            self.burn.early.pop_front();
        }
        self.burn.early.push_back(change);
    }

    pub fn refresh_burn(&mut self, cx: &Context<Self>) {
        let at = now();
        let mut next = None;
        let mut expired = Vec::new();
        let mut changes = std::mem::take(&mut self.burn.early);
        changes.retain(|c| {
            let Some(post) = self.timeline.rows.iter_mut().find(|p| p.id == c.id()) else {
                return true;
            };
            if matches!(c, Change::Removed(_)) {
                expired.push(post.id.clone());
            } else {
                c.apply(post, &self.me);
            }
            false
        });
        self.burn.early = changes;
        for post in &self.timeline.rows {
            let Some(stamp) = post.burn.as_ref() else {
                continue;
            };
            if stamp.expired(at) {
                expired.push(post.id.clone());
            } else if let Some(until) = stamp.deadline() {
                let ms = until.saturating_sub(at);
                let wait = if stamp.opened_until.is_some() {
                    (ms - 1) % 1000 + 1
                } else {
                    ms.min(60_000)
                };
                next = Some(next.map_or(wait, |n: i64| n.min(wait)));
            }
        }
        for id in expired {
            self.forget_burn(&id);
        }
        self.burn.entries.retain(|id, _| {
            self.timeline
                .rows
                .iter()
                .any(|p| p.id == *id && p.burn.is_some())
        });
        if self
            .burn
            .prompt
            .as_ref()
            .is_some_and(|p| self.find_burn(&p.id).is_none())
        {
            self.burn.prompt = None;
        }
        self.burn.timer = next.map(|ms| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(ms.unsigned_abs()))
                    .await;
                let _ = this.update(cx, |v, cx| {
                    v.refresh_burn(cx);
                    v.scroll.invalidate();
                    cx.notify();
                });
            })
        });
    }
}
