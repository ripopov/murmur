//! Fetch at most one all-team projection at a time and coalesce bursts of
//! socket traffic. The active channel and Activity filters do not affect it.
use crate::{AccountEvent, Murmur};
use gpui_kit::Context;
use murmur_core::{
    Command, Event,
    activity::{Badge, Request, Response},
};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Indicator {
    pub(super) badge: Badge,
    live: bool,
    waiting: Option<gpui_kit::Task<()>>,
    pending: Option<(u64, u64)>,
    changed: bool,
}

impl Murmur {
    pub const fn indicator(&self) -> Badge {
        self.overview.indicator.badge
    }

    pub fn watch_indicator(&mut self, enabled: bool, cx: &Context<Self>) {
        if enabled != self.overview.indicator.live {
            self.overview.indicator = Indicator {
                live: enabled,
                ..Indicator::default()
            };
            self.refresh_indicator(cx);
        }
    }

    pub fn observe_indicator(&mut self, event: &Event, cx: &mut Context<Self>) {
        if !self.overview.indicator.live {
            return;
        }
        match event {
            Event::Access(_) => {
                self.overview.indicator.badge = Badge::default();
                cx.emit(AccountEvent::Label);
            }
            Event::Teams(..)
            | Event::Channels(..)
            | Event::Activity(..)
            | Event::ThreadsChanged(..)
            | Event::Member(..)
            | Event::UnreadFrom(..)
            | Event::Marked(..)
            | Event::Reconnected(..)
            | Event::Deleted(..)
            | Event::Followed(..)
            | Event::Counts(..)
            | Event::Updated(..)
            | Event::Overview(_, Response::Marked { .. }) => {}
            _ => return,
        }
        self.refresh_indicator(cx);
    }

    fn refresh_indicator(&mut self, cx: &Context<Self>) {
        let state = &mut self.overview.indicator;
        if !state.live || self.me.is_empty() || state.waiting.is_some() {
            return;
        }
        if state.pending.is_some() {
            state.changed = true;
            return;
        }
        state.waiting = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(650))
                .await;
            let _ = owner.update(cx, |v, _| {
                v.overview.indicator.waiting = None;
                if v.me.is_empty() || !v.overview.indicator.live {
                    return;
                }
                let ticket = v.overview.ticket();
                v.overview.indicator.pending = Some((ticket, v.access_revision));
                v.overview.indicator.changed = false;
                v.request(Command::Overview(
                    ticket,
                    Request::Badge {
                        teams: v.teams.iter().map(|t| t.id.clone()).collect(),
                        manual: v.state.rewound.clone(),
                    },
                ));
            });
        }));
    }

    pub(super) fn receive_indicator(
        &mut self,
        ticket: u64,
        result: Result<Badge, &'static str>,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.overview.indicator;
        let Some((_, revision)) = state.pending.take_if(|(id, _)| *id == ticket) else {
            return;
        };
        if revision == self.access_revision
            && let Ok(badge) = result
            && state.badge != badge
        {
            state.badge = badge;
            cx.emit(AccountEvent::Label);
        }
        if state.changed || revision != self.access_revision {
            self.refresh_indicator(cx);
        }
    }
}
