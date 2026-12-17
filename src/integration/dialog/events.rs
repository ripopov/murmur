use super::{Action, Frame, Id, Job, Murmur, Query, Reply, Widget};
use gpui_kit::{PathPromptOptions, Window, prelude::*};
use murmur_core::{Attachment, Command, transfer::Control};
use std::time::Duration;

impl Frame {
    fn lookup_result(&mut self, ticket: Id, result: Result<Reply, &'static str>) {
        let Some(query) = self.queries.values_mut().find(|q| q.ticket == ticket) else {
            return;
        };
        query.busy = false;
        match result {
            Ok(Reply::Options(choices)) => query.rows = choices,
            Ok(Reply::Rejected(e)) => query.error = e.message,
            Err(e) => query.error = e.into(),
            _ => query.error = "Could not load choices".into(),
        }
    }

    fn upload_done(&mut self, name: &str, files: Vec<Attachment>) {
        let multiple = self.dialog.form.find(name).is_some_and(|e| e.kind.multi());
        if !multiple {
            self.values.set(name, serde_json::json!([]));
        }
        for f in files {
            self.labels.insert((name.into(), f.id.clone()), f.name);
            if !self.values.list(name).any(|s| s == f.id) {
                self.values.toggle(name, &f.id);
            }
        }
    }
}

impl Murmur {
    pub(super) fn dialog_changed(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(frame) = self.top() else { return };
        frame.edited.insert(key.to_owned());
        frame.errors.fields.remove(key);
        if frame.errors.fields.is_empty() {
            frame.errors.message.clear();
        }
        if frame.dialog.form.can_refresh() && frame.dialog.form.find(key).is_some_and(|e| e.refresh)
        {
            self.dialog_action(Action::Refresh(Some(key.into())), Job::Refresh, cx);
        }
        cx.notify();
    }
    pub(super) fn edit_dialog_text(
        &mut self,
        id: Id,
        key: &str,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = self.active_form(id) else {
            return;
        };
        if frame.values.text(key) != text {
            frame.values.set(key, text);
            frame.edited.insert(key.to_owned());
            frame.errors.fields.remove(key);
            if frame.errors.fields.is_empty() {
                frame.errors.message.clear();
            }
            cx.notify();
        }
    }
    pub(super) fn lookup_dialog(
        &mut self,
        id: Id,
        key: &str,
        term: String,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = self.active_form(id) else {
            return;
        };
        let ticket = Id::new_v4();
        let key = key.to_owned();
        frame.queries.insert(
            key.clone(),
            Query {
                ticket,
                rows: Vec::new(),
                cursor: None,
                scroll: gpui_kit::ScrollHandle::new(),
                error: String::new(),
                busy: true,
            },
        );
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(190))
                .await;
            let _ = this.update(cx, |v, cx| {
                let Some(f) = v.active_form(id) else { return };
                if f.queries.get(&key).is_none_or(|q| q.ticket != ticket) {
                    return;
                }
                let action = Action::Lookup {
                    field: key,
                    query: term,
                };
                match f.dialog.prepare(action, &f.values) {
                    Ok(request) => v.request(Command::Dialog(ticket, Box::new(request))),
                    Err(issues) => f.lookup_result(ticket, Ok(Reply::Rejected(issues))),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn choose_dynamic(
        &mut self,
        key: &str,
        value: &str,
        label: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = self.top().filter(|f| f.available()) else {
            return;
        };
        if !frame
            .queries
            .get(key)
            .is_some_and(|q| q.rows.iter().any(|r| r.value == value))
        {
            return;
        }
        frame
            .labels
            .insert((key.into(), value.into()), label.into());
        if frame.dialog.form.find(key).is_some_and(|e| e.kind.multi()) {
            frame.values.toggle(key, value);
        } else {
            frame.values.set(key, value);
        }
        frame.queries.remove(key);
        if let Some(Widget::Search(field)) = frame.inputs.get(key) {
            w.blur(cx);
            field.update(cx, |v, cx| v.set_value("", w, cx));
        }
        self.dialog_changed(key, cx);
    }

    pub(super) fn pick_dialog_files(
        &self,
        key: String,
        multi: bool,
        w: &Window,
        cx: &Context<Self>,
    ) {
        let Some(id) = self.integrations.dialogs.last().map(|f| f.id) else {
            return;
        };
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: multi,
            prompt: Some("Attach to form".into()),
        });
        cx.spawn_in(w, async move |this, cx| {
            let paths = prompt.await;
            let _ = this.update_in(cx, |v, _, cx| {
                let Some(frame) = v.active_form(id) else {
                    return;
                };
                match paths {
                    Ok(Ok(Some(files))) => {
                        let control = Control::default();
                        let action = Action::Upload {
                            field: key.clone(),
                            files: files.into_iter().map(Attachment::local).collect(),
                            control: control.clone(),
                        };
                        v.dialog_action(action, Job::Upload(key, control), cx);
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        frame.error("Could not open the file picker");
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn dialog_result(
        &mut self,
        ticket: Id,
        result: Result<Reply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stack = &mut self.integrations.dialogs;
        let Some(index) = stack
            .iter()
            .position(|f| f.pending.as_ref().is_some_and(|(id, _)| *id == ticket))
        else {
            if let Some(frame) = stack
                .iter_mut()
                .find(|f| f.queries.values().any(|q| q.ticket == ticket))
            {
                frame.lookup_result(ticket, result);
                cx.notify();
            }
            return;
        };
        if index + 1 != stack.len() {
            stack[index].deferred = Some((ticket, result));
            return;
        }
        let frame = &mut stack[index];
        let Some((_, job)) = frame.pending.take() else {
            return;
        };
        match result {
            Ok(Reply::Complete) if matches!(job, Job::Submit) => {
                self.notice = "Form submitted";
                self.finish_dialog(w, cx);
            }
            Ok(Reply::Complete) => {}
            Err(error) => frame.error(error),
            Ok(Reply::Rejected(mut issues)) => {
                frame.folded.clear();
                if issues.message.is_empty() {
                    issues.message = issues
                        .fields
                        .iter()
                        .find(|(k, _)| frame.dialog.form.find(k).is_none())
                        .map_or_else(
                            || "Check the highlighted fields".into(),
                            |(_, message)| message.clone(),
                        );
                }
                frame.errors = issues;
            }
            Ok(Reply::Options(_)) => frame.error("Unexpected lookup result"),
            Ok(Reply::Trigger(trigger)) => {
                let channel = frame.dialog.channel().to_owned();
                self.authorize_dialog(&trigger, &channel, w, cx);
            }
            Ok(Reply::Uploaded(files)) => {
                if let Job::Upload(name, _) = &job {
                    frame.upload_done(name, files);
                    self.dialog_changed(name, cx);
                }
            }
            Ok(Reply::Next(form, values, files)) => {
                if let Some(mut f) = self.integrations.dialogs.pop() {
                    f.dialog.advance(*form, values, files);
                    self.install_dialog(Frame::new(f.dialog), w, cx);
                }
            }
            Ok(Reply::Refreshed(form)) => {
                if let Some(mut f) = self.integrations.dialogs.pop() {
                    let kept = form.refreshed(&f.dialog.form, &f.values, &f.edited);
                    f.dialog.refresh(*form);
                    let mut next = Frame::new(f.dialog);
                    next.values = kept;
                    next.edited = f.edited;
                    next.labels = f.labels;
                    self.install_dialog(next, w, cx);
                }
            }
        }
        cx.notify();
    }
}
