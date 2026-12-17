//! The server owns delivery and recurrence. No scheduled item enters the outbox.
mod form;
mod list;
use crate::Murmur;
use gpui_kit::{Context, Focusable, Window};
use jiff::{Timestamp, Zoned, tz::TimeZone};
use murmur_core::{
    Command, Feature,
    scheduled::{Reply, Request, Row},
};

fn local(millis: i64) -> Option<Zoned> {
    Timestamp::from_millisecond(millis)
        .ok()
        .map(|t| t.to_zoned(TimeZone::system()))
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Cancel,
    Send,
}
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub form: Option<form::Form>,
    rows: Vec<Row>,
    listing: Option<u64>,
    reload: bool,
    pending: Option<u64>,
    confirm: Option<(Row, Action)>,
    issue: Option<&'static str>,
    last_action: &'static str,
}

impl Murmur {
    fn schedule_job(&mut self, job: Request) -> u64 {
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        self.request(Command::Schedule(self.team.clone(), self.tools.ticket, job));
        self.tools.ticket
    }
    pub fn refresh_scheduled(&mut self) {
        if self.team.is_empty() || !self.config.enabled(Feature::Scheduled) {
            return;
        }
        if self.schedule.listing.is_some() {
            self.schedule.reload = true;
        } else {
            self.schedule.reload = false;
            self.schedule.listing = Some(self.schedule_job(Request::List));
        }
    }
    pub fn show_scheduled(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_drafts(w, cx);
        self.schedule.open = true;
        self.schedule.confirm = None;
        self.schedule.last_action = "";
        self.refresh_scheduled();
    }
    fn scheduled_rows(&mut self, result: Result<Reply, &'static str>) {
        self.schedule.listing = None;
        match result {
            Ok(Reply::Listed(rows)) => {
                self.schedule.rows = rows;
                self.schedule.issue = None;
                if let Some((old, _)) = &self.schedule.confirm
                    && !self
                        .schedule
                        .rows
                        .iter()
                        .any(|r| r.id == old.id && r.plan == old.plan && r.draft == old.draft)
                {
                    self.schedule.confirm = None;
                }
            }
            Err(error) => self.schedule.issue = Some(error),
            _ => {}
        }
        if self.schedule.reload {
            self.refresh_scheduled();
        }
    }
    pub fn schedule_reply(
        &mut self,
        team: &str,
        ticket: u64,
        result: Result<Reply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if team != self.team {
            return;
        }
        if self.schedule.listing == Some(ticket) {
            self.scheduled_rows(result);
            return;
        }
        if self.schedule.pending != Some(ticket) {
            return;
        }
        self.schedule.pending = None;
        self.schedule.confirm = None;
        match result {
            Err(error) => {
                if let Some(f) = &mut self.schedule.form {
                    f.error = error;
                } else {
                    self.schedule.last_action = error;
                }
            }
            Ok(Reply::Saved(row)) => {
                if let Some(f) = self.schedule.form.take() {
                    if let Some((slot, draft)) = f.original()
                        && self.state.scheduled(slot, draft)
                    {
                        self.for_panes(|v| v.restore_draft_text(w, cx));
                        self.restore_draft_text(w, cx);
                        self.persist();
                        self.sync_drafts();
                    }
                    self.schedule.last_action = if f.original().is_some() {
                        "Message scheduled"
                    } else {
                        "Scheduled message updated"
                    };
                    if self.drafts.open {
                        self.schedule.open = true;
                    } else {
                        self.composer.read(cx).focus_handle(cx).focus(w, cx);
                        self.notice = self.schedule.last_action;
                    }
                    self.schedule.issue = None;
                }
                self.schedule.rows.retain(|r| r.id != row.id);
            }
            Ok(Reply::Removed(id)) => {
                self.schedule.rows.retain(|r| r.id != id);
                self.schedule.last_action = "Schedule cancelled";
            }
            Ok(Reply::Sent {
                id,
                post,
                cancelled,
            }) => {
                self.merge(&post.channel.clone(), vec![*post]);
                self.schedule.last_action = if cancelled {
                    self.schedule.rows.retain(|r| r.id != id);
                    "Message sent"
                } else {
                    "Message sent. The schedule may still deliver another copy. Check and cancel it."
                };
            }
            Ok(Reply::Listed(_)) => {}
        }
        self.refresh_scheduled();
        cx.notify();
    }
    fn schedule_action(&mut self, id: &str, action: Action, cx: &mut Context<Self>) {
        if self.schedule.pending.is_some() {
            return;
        }
        let Some(row) = self.schedule.rows.iter().find(|r| r.id == id) else {
            return;
        };
        let next = if let Some((original, choice)) = &self.schedule.confirm
            && original.id == id
            && *choice == action
        {
            let item = Box::new(original.clone());
            match action {
                Action::Cancel => Request::Cancel(item),
                Action::Send => Request::SendNow(item),
            }
        } else {
            self.schedule.last_action = "";
            self.schedule.confirm = Some((row.clone(), action));
            cx.notify();
            return;
        };
        self.schedule.pending = Some(self.schedule_job(next));
        cx.notify();
    }
}
