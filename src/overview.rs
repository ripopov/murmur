//! Each session owns its network work. The window merges visible rows only.
mod indicator;
use crate::{AccountEvent, Murmur};
use gpui_kit::{Context, Window};
use murmur_core::{
    Command, Event,
    activity::{Request, Response, Snapshot, Target},
};
#[derive(Default)]
pub struct Overview {
    indicator: indicator::Indicator,
    pub snapshot: Snapshot,
    pub message: String,
    pub issue: Option<&'static str>,
    pub open: bool,
    pages: usize,
    serial: u64,
    listing: Option<u64>,
    dirty: bool,
    marking: Option<u64>,
    pending: Vec<Target>,
}

impl Overview {
    pub const fn busy(&self) -> bool {
        self.listing.is_some() || self.marking.is_some()
    }
    pub const fn marking(&self) -> bool {
        self.marking.is_some()
    }
    const fn ticket(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }
}
impl Murmur {
    pub fn start_overview(&mut self) {
        self.overview.open = true;
        self.overview.pages = 1;
        self.overview.message.clear();
        self.reload_overview(false);
    }
    pub fn reload_overview(&mut self, more: bool) {
        if !self.overview.open || self.me.is_empty() {
            return;
        }
        if self.overview.busy() {
            self.overview.dirty = true;
            return;
        }
        if more && self.overview.snapshot.more {
            self.overview.pages = self.overview.pages.saturating_add(1);
        }
        self.overview.dirty = false;
        self.overview.issue = None;
        let ticket = self.overview.ticket();
        self.overview.listing = Some(ticket);
        self.request(Command::Overview(
            ticket,
            Request::Load {
                teams: self.teams.iter().map(|t| t.id.clone()).collect(),
                pages: self.overview.pages,
            },
        ));
    }
    pub fn read_overview(&mut self, items: Vec<Target>) {
        if items.is_empty() {
            return;
        }
        if self.overview.marking() {
            // Notification actions can arrive while a bulk read is in flight.
            for next in items {
                if let Some(item) = self.overview.pending.iter_mut().find(|t| t.key == next.key) {
                    item.time = item.time.max(next.time);
                } else {
                    self.overview.pending.push(next);
                }
            }
            return;
        }
        self.overview.message.clear();
        let ticket = self.overview.ticket();
        self.overview.marking = Some(ticket);
        self.request(Command::Overview(ticket, Request::Read(items)));
    }
    fn overview_result(&mut self, ticket: u64, result: Response) {
        match result {
            Response::Listed(rows) if self.overview.listing == Some(ticket) => {
                self.overview.listing = None;
                match rows {
                    Ok(snapshot) => {
                        if snapshot.failed_teams != 0 {
                            self.overview.issue =
                                Some("Some followed threads could not be loaded.");
                        }
                        self.overview.snapshot = snapshot;
                    }
                    Err(message) => {
                        self.overview.issue = Some(message);
                        self.overview.snapshot = Snapshot::default();
                    }
                }
            }
            Response::Marked { count, total } if self.overview.marking == Some(ticket) => {
                self.overview.marking = None;
                self.overview.message = if count == total {
                    format!("Marked {count} read")
                } else {
                    format!(
                        "Marked {count} of {total} read. Check for new activity or a change in permissions."
                    )
                };
                let pending = std::mem::take(&mut self.overview.pending);
                self.read_overview(pending);
                self.overview.dirty = true;
                if !self.team.is_empty() {
                    self.request(Command::Channels(self.access_revision, self.team.clone()));
                    self.refresh_threads();
                    self.inspect_thread();
                }
            }
            _ => return,
        }
        if self.overview.dirty {
            self.reload_overview(false);
        }
    }
    pub fn invalidate_overview(&mut self, scope: &murmur_core::manage::Scope) {
        let snapshot = &mut self.overview.snapshot;
        snapshot.rows.retain(|key, row| {
            if scope.team() {
                row.target.team != scope.id()
            } else {
                key.channel != scope.id()
            }
        });
        self.overview.listing = None;
        self.reload_overview(false);
    }
    pub fn observe_overview(&mut self, event: &Event) {
        if !self.overview.open {
            return;
        }
        if matches!(
            event,
            Event::Activity(_)
                | Event::ThreadsChanged(_)
                | Event::Member(..)
                | Event::UnreadFrom(..)
                | Event::Marked(..)
                | Event::Reconnected(_)
                | Event::Deleted(..)
                | Event::Teams(..)
                | Event::Followed(..)
        ) {
            self.reload_overview(false);
        }
    }
    pub fn receive_overview(&mut self, ticket: u64, data: Response, cx: &mut Context<Self>) {
        if let Response::Badge(result) = data {
            self.receive_indicator(ticket, result, cx);
            return;
        }
        self.overview_result(ticket, data);
        cx.emit(AccountEvent::Label);
    }
    pub fn visit_activity(&mut self, t: &Target, w: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        if !t.team.is_empty() && t.team != self.team {
            if !self.teams.iter().any(|room| room.id == t.team) {
                self.notice = "Team unavailable";
                return;
            }
            self.team(t.team.clone());
        }
        if !t.key.root.is_empty() && self.browser.members.contains_key(&t.key.channel) {
            self.show_thread(
                &self.thread_place(&t.key.channel, t.key.root.clone()),
                w,
                cx,
            );
        } else {
            self.resume_draft(t.key.channel.clone(), t.key.root.clone(), w, cx);
        }
        self.browser.panel = false;
        self.browser.popup = crate::sidebar::Popup::None;
        cx.notify();
    }
    pub fn badge_count(&self) -> u64 {
        let rooms = self
            .browser
            .members
            .values()
            .filter(|row| row.attention())
            .count();
        u64::try_from(rooms)
            .unwrap_or_default()
            .saturating_add(self.inbox.queue.unread)
    }
}
