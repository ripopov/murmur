//! Request state lives in the account. A fresh identity owns every step,
//! so late input, file chooser, and lookup events cannot edit a later page.
mod controls;
mod events;
mod view;

use super::{Murmur, select};
use gpui_kit::{
    Entity, Focusable, KeystrokeEvent, Window,
    component::{
        date_picker::DatePickerState,
        input::{InputState, TextareaState},
    },
    prelude::*,
};
use murmur_core::{
    Command,
    dialog::{Action, Answers, Dialog, Issues, Kind, MAX_OPEN, Open, Reply},
    integration::Choice,
    transfer::{Control, Id},
};
use std::collections::{HashMap, HashSet};

enum Widget {
    Text(Entity<InputState>),
    Area(Entity<TextareaState>),
    Date(Entity<DatePickerState>),
    Select(Entity<select::Field>),
    Search(Entity<InputState>),
}

struct Query {
    ticket: Id,
    cursor: Option<usize>,
    scroll: gpui_kit::ScrollHandle,
    rows: Vec<Choice>,
    error: String,
    busy: bool,
}

enum Job {
    Refresh,
    Upload(String, Control),
    Execute,
    Submit,
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Self::Upload(_, control) = self {
            let _ = control.cancel();
        }
    }
}

pub(in crate::integration) struct Frame {
    id: Id,
    dialog: Dialog,
    values: Answers,
    inputs: HashMap<String, Widget>,
    folded: HashSet<String>,
    edited: HashSet<String>,
    errors: Issues,
    labels: HashMap<(String, String), String>,
    queries: HashMap<String, Query>,
    pending: Option<(Id, Job)>,
    // A second authorized form may cover this one before its reply arrives.
    deferred: Option<(Id, Result<Reply, &'static str>)>,
}

impl Frame {
    fn new(dialog: Dialog) -> Self {
        let values = dialog.form.defaults();
        let folded = dialog
            .form
            .fields
            .iter()
            .filter(|f| {
                matches!(
                    f.kind,
                    Kind::Section {
                        collapsed: true,
                        ..
                    }
                )
            })
            .map(|f| f.name.clone())
            .collect();
        Self {
            id: Id::new_v4(),
            dialog,
            values,
            folded,
            edited: HashSet::new(),
            inputs: HashMap::new(),
            errors: Issues::default(),
            labels: HashMap::new(),
            queries: HashMap::new(),
            pending: None,
            deferred: None,
        }
    }
    fn error(&mut self, error: &str) {
        error.clone_into(&mut self.errors.message);
    }
    const fn available(&self) -> bool {
        self.pending.is_none()
    }
    fn send(&mut self, action: Action, job: Job) -> Option<Command> {
        if !self.available() {
            return None;
        }
        match self.dialog.prepare(action, &self.values) {
            Ok(request) => {
                let ticket = Id::new_v4();
                self.pending = Some((ticket, job));
                self.errors = Issues::default();
                Some(Command::Dialog(ticket, Box::new(request)))
            }
            Err(mut issues) => {
                if !issues.fields.is_empty() {
                    self.folded.clear();
                    if issues.message.is_empty() {
                        issues.message = "Check the highlighted fields".into();
                    }
                }
                self.errors = issues;
                None
            }
        }
    }
}

impl Murmur {
    pub const fn dialog_open(&self) -> bool {
        !self.integrations.dialogs.is_empty()
    }

    pub fn show_dialog(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        gpui_kit::div()
            .size_full()
            .children(self.integrations.dialogs.last().map(|f| f.render(self, cx)))
    }
    fn top(&mut self) -> Option<&mut Frame> {
        self.integrations.dialogs.last_mut()
    }
    fn active_form(&mut self, id: Id) -> Option<&mut Frame> {
        self.top().filter(|f| f.id == id && f.available())
    }

    fn lookup_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(form) = self.top().filter(|f| f.available()) else {
            return false;
        };
        let Some(field) = form.inputs.iter().find_map(|(name, widget)| {
            matches!(widget,Widget::Search(input) if input.read(cx).focus_handle(cx).is_focused(w))
                .then(|| name.clone())
        }) else {
            return false;
        };
        let Some(query) = form.queries.get_mut(&field) else {
            return false;
        };
        let n = query.rows.len();
        match key {
            "escape" => {
                form.queries.remove(&field);
            }
            "up" | "down" if n > 0 => {
                let index = if key == "up" {
                    query.cursor.unwrap_or(0).checked_sub(1).unwrap_or(n - 1)
                } else {
                    query.cursor.map_or(0, |i| (i + 1) % n)
                };
                query.cursor = Some(index);
                query.scroll.scroll_to_item(index);
            }
            "enter" | "return" if n > 0 => {
                let item = query.rows[query.cursor.unwrap_or(0)].clone();
                self.choose_dynamic(&field, &item.value, &item.text, w, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub fn dialog_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers == gpui_kit::Modifiers::default()
            && self.lookup_key(e.keystroke.key.as_str(), w, cx)
        {
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        let Some(form) = self.top() else { return };
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.cancel_dialog(w, cx),
            "s" | "enter" | "return" if m.control && form.dialog.form.buttons.is_empty() => {
                self.dialog_action(Action::Submit(None), Job::Submit, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
    }

    fn install_dialog(&mut self, mut frame: Frame, w: &mut Window, cx: &mut Context<Self>) {
        if self.integrations.dialogs.len() >= MAX_OPEN {
            self.notice = "Close an open dialog before starting another";
            return;
        }
        if self.foreground.get() {
            w.blur(cx);
        }
        frame.build(self, w, cx);
        self.integrations.dialogs.push(frame);
        self.leave_typing();
        cx.notify();
    }
    fn match_dialog(
        &mut self,
        result: Result<Option<Dialog>, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(Some(dialog)) if dialog.team() == self.team => {
                self.install_dialog(Frame::new(dialog), w, cx);
            }
            Err(error) => self.notice = error,
            _ => {}
        }
    }
    pub fn authorize_dialog(
        &mut self,
        trigger: &str,
        channel: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self
            .integrations
            .triggers
            .authorize(trigger, &self.team, channel);
        self.match_dialog(result, w, cx);
    }
    pub fn receive_dialog(&mut self, open: Open, w: &mut Window, cx: &mut Context<Self>) {
        let result = self.integrations.triggers.received(open);
        self.match_dialog(result, w, cx);
    }
    fn dialog_action(&mut self, action: Action, job: Job, cx: &mut Context<Self>) {
        if let Some(cmd) = self.top().and_then(|f| f.send(action, job)) {
            self.request(cmd);
        }
        cx.notify();
    }
    fn cancel_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(frame) = self.top() else { return };
        if let Some((_, job)) = &frame.pending {
            if let Job::Upload(_, control) = job {
                let _ = control.cancel();
            }
            return;
        }
        if frame.dialog.form.notify_cancel
            && let Ok(request) = frame.dialog.prepare(Action::Cancel, &frame.values)
        {
            self.request(Command::Dialog(Id::new_v4(), Box::new(request)));
        }
        self.finish_dialog(w, cx);
    }
    fn finish_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.integrations.dialogs.pop();
        if let Some(parent) = self.top() {
            if let Some((ticket, result)) = parent.deferred.take() {
                self.dialog_result(ticket, result, w, cx);
            } else if parent.dialog.form.refresh_on_return && parent.dialog.form.can_refresh() {
                self.dialog_action(Action::Refresh(None), Job::Refresh, cx);
            }
        } else if self.foreground.get() {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
}
