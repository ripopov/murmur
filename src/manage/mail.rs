//! Collect a draft, review the exact recipients, then submit once. Preserve
//! failures separately from addresses with unknown delivery.
mod view;
use super::{Murmur, Panel, Request, Tab};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, KeystrokeEvent, Window,
    component::input::{InputEvent, InputState, TextareaState},
};
use murmur_core::manage::{
    Info,
    mail::{Access, Audience, Channel, Invitation, Kind, Report},
};
use std::collections::BTreeSet;

enum Step {
    Draft,
    Review(Invitation),
    Results(Report),
}

pub(super) struct Form {
    emails: Entity<TextareaState>,
    note: Entity<TextareaState>,
    filter: Entity<InputState>,
    selected: BTreeSet<String>,
    kind: Kind,
    options: Option<Audience>,
    step: Step,
}

impl Form {
    pub fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let filter = crate::input("Find a channel", w, cx);
        cx.subscribe(&filter, |v, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
            if matches!(e, InputEvent::PressEnter { .. }) {
                v.toggle_email_channel(None, cx);
            }
        })
        .detach();
        let emails = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(2, 5)
                .placeholder("alex@example.com, cam@example.com")
        });
        let note = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(2, 4)
                .placeholder("Tell people why you’re inviting them")
        });
        Self {
            emails,
            note,
            filter,
            selected: BTreeSet::new(),
            kind: Kind::Member,
            options: None,
            step: Step::Draft,
        }
    }
    fn matches(&self, cx: &Context<Murmur>) -> Vec<&Channel> {
        let term = self
            .filter
            .read(cx)
            .value()
            .trim()
            .trim_start_matches('#')
            .to_lowercase();
        self.options
            .iter()
            .flat_map(|o| o.channels.iter())
            .filter(|r| {
                (r.guest_allowed || self.kind == Kind::Member)
                    && (term.is_empty()
                        || r.name.to_lowercase().contains(&term)
                        || r.slug.contains(&term))
            })
            .collect()
    }
    fn pick(&mut self, kind: Kind) -> bool {
        let Some(options) = &self.options else {
            return false;
        };
        if !options.access.allows(kind) || !matches!(self.step, Step::Draft) {
            return false;
        }
        self.kind = kind;
        let old = self.selected.len();
        self.selected.retain(|id| {
            options
                .channels
                .iter()
                .any(|r| r.id == *id && (kind == Kind::Member || r.guest_allowed))
        });
        self.selected.len() != old
    }
    fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        self.emails.read(cx).focus_handle(cx).focus(w, cx);
    }
    fn resume(&mut self, w: &mut Window, cx: &mut Context<Murmur>) -> &'static str {
        let Some(options) = &self.options else {
            return "Reload to check your access.";
        };
        let access = options.access;
        let change = !access.allows(self.kind);
        let kind = if !change {
            self.kind
        } else if access.guests {
            Kind::Guest
        } else {
            Kind::Member
        };
        let channels = self.pick(kind);
        self.focus(w, cx);
        if change && !self.emails.read(cx).value().trim().is_empty() {
            "Permissions changed. Check the invitation type and channels before continuing."
        } else if channels {
            "Removed channels you can no longer invite to."
        } else {
            ""
        }
    }
    pub fn reset(&mut self) {
        self.options = None;
        if matches!(self.step, Step::Review(_)) {
            self.step = Step::Draft;
        }
    }
}

impl Panel {
    pub(super) fn mail_visible(info: &Info, app: &Murmur) -> bool {
        Access::for_team(info, &app.config).is_some()
    }
    fn mail_mut(&mut self) -> Option<&mut Form> {
        if self.pending.is_some() || self.tab != Tab::Email {
            return None;
        }
        self.mail.as_mut()
    }
    pub(super) fn recipients(
        &mut self,
        audience: Audience,
        w: &mut Window,
        cx: &mut Context<Murmur>,
    ) {
        let Some(f) = self.mail_mut() else {
            return;
        };
        f.options = Some(audience);
        if matches!(f.step, Step::Draft) {
            self.message = f.resume(w, cx).into();
        }
    }
    pub(super) fn delivery(&mut self, report: Report, w: &mut Window, cx: &mut Context<Murmur>) {
        if let Some(f) = self.mail_mut() {
            f.step = Step::Results(report);
            f.emails.update(cx, |v, cx| v.set_value("", w, cx));
            w.blur(cx);
        }
    }
}

impl Murmur {
    fn toggle_email_channel(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        let Some(f) = self
            .manage
            .as_mut()
            .and_then(Panel::mail_mut)
            .filter(|f| matches!(f.step, Step::Draft))
        else {
            return;
        };
        let row = f
            .matches(cx)
            .into_iter()
            .find(|row| id.is_none_or(|key| key == row.id))
            .map(|row| row.id.clone());
        if let Some(key) = row
            && !f.selected.remove(&key)
        {
            f.selected.insert(key);
        }
        cx.notify();
    }
    fn mail_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.manage
            && let Some(f) = form.mail_mut()
        {
            form.message = if f.pick(kind) {
                "Only channels open to these recipients remain selected.".into()
            } else {
                String::new()
            };
        }
        cx.notify();
    }
    fn review_mail(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.manage else {
            return;
        };
        let Some(f) = form.mail_mut().filter(|f| matches!(f.step, Step::Draft)) else {
            return;
        };
        let Some(options) = &f.options else {
            return;
        };
        match options.review(
            f.kind,
            &f.emails.read(cx).value(),
            &f.selected,
            &f.note.read(cx).value(),
        ) {
            Ok(letter) => {
                f.step = Step::Review(letter);
                form.message.clear();
                w.blur(cx);
            }
            Err(error) => form.message = error.into(),
        }
        cx.notify();
    }
    fn send_mail(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.manage.as_mut().and_then(Panel::mail_mut)
            && let Step::Review(letter) = &f.step
        {
            let request = Request::SendEmail(Box::new(letter.clone()));
            self.manage_send(request, cx);
        }
    }
    fn edit_mail(&mut self, failed: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.manage else {
            return;
        };
        let Some(f) = form.mail_mut() else {
            return;
        };
        if let Step::Results(report) = &f.step {
            if f.options.is_none() || (failed && report.failed().is_empty()) {
                return;
            }
            let addresses = if failed {
                report.failed().join(", ")
            } else {
                String::new()
            };
            f.emails.update(cx, |v, cx| v.set_value(addresses, w, cx));
            if !failed {
                f.selected.clear();
                f.note.update(cx, |v, cx| v.set_value("", w, cx));
            }
            f.filter.update(cx, |v, cx| v.set_value("", w, cx));
        }
        f.step = Step::Draft;
        form.message = f.resume(w, cx).into();
        cx.notify();
    }

    pub(super) fn mail_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panel) = self
            .manage
            .as_ref()
            .filter(|panel| panel.tab == Tab::Email && panel.pending.is_none())
        else {
            return false;
        };
        let Some(draft_form) = &panel.mail else {
            return false;
        };
        let m = e.keystroke.modifiers;
        let draft = matches!(draft_form.step, Step::Draft);
        let results = matches!(draft_form.step, Step::Results(_));
        match e.keystroke.key.as_str() {
            "escape" if matches!(draft_form.step, Step::Review(_)) => self.edit_mail(false, w, cx),
            "1" if m.alt && draft => self.mail_kind(Kind::Member, cx),
            "2" if m.alt && draft => self.mail_kind(Kind::Guest, cx),
            "3" if m.alt && draft => self.mail_kind(Kind::GuestLink, cx),
            "f" if m.control && draft => draft_form.filter.read(cx).focus_handle(cx).focus(w, cx),
            "l" if m.control && draft => draft_form.focus(w, cx),
            "m" if m.control && draft => draft_form.note.read(cx).focus_handle(cx).focus(w, cx),
            "enter" | "return" if m.control && draft => self.review_mail(w, cx),
            "s" if m.control && matches!(draft_form.step, Step::Review(_)) => self.send_mail(cx),
            "r" if m.control && results => self.edit_mail(true, w, cx),
            "n" if m.control && results => self.edit_mail(false, w, cx),
            _ => return false,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }
}
