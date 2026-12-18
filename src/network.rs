//! Connection feedback is independent of transient notices and incoming posts.
mod settings;
use crate::Murmur;
use gpui_kit::{
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
    },
    div,
    prelude::*,
};
use murmur_core::{
    Command, Connection,
    fallback::{Poller, Reply, Watches},
};
use std::time::Duration;

#[derive(Default)]
pub struct State {
    pub link: Option<Connection>,
    pub panel: Option<settings::Panel>,
    timer: Option<gpui_kit::Task<()>>,
    polls: Poller,
    waiting: Option<(Duration, &'static str)>,
}

impl State {
    pub fn hint(&self) {
        if let Some(link) = &self.link {
            link.network_changed();
        }
    }

    pub fn connected(&mut self) {
        self.timer = None;
        self.polls = Poller::default();
        self.waiting = None;
    }

    pub const fn disconnected(&mut self, delay: Duration, reason: &'static str) {
        self.waiting = Some((delay, reason));
    }

    pub const fn waiting(&self) -> bool {
        self.waiting.is_some()
    }
}

impl Murmur {
    fn watches(&self) -> Watches {
        let mut watches = Watches::new(self.browser.loaded);
        watches.include(&self.channel, &self.timeline);
        self.panes.watch(&mut watches);
        watches
    }

    fn poll_changes(&mut self) {
        if let Some(link) = &self.network.link {
            let watched = self.watches();
            let requests = self.network.polls.due(
                link,
                &watched,
                self.state.polling,
                std::time::Instant::now(),
            );
            for request in requests {
                self.request(Command::Poll(request));
            }
        }
    }

    pub fn observe_link(&mut self, link: Connection, cx: &Context<Self>) {
        self.network.link = Some(link);
        self.start_polls(cx);
    }

    fn start_polls(&mut self, cx: &Context<Self>) {
        if self.network.timer.is_some() {
            return;
        }
        // The socket may still be negotiating its first handshake. Allow a
        // short grace period for it and the account directory to load.
        self.network.timer = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update(cx, |v, _| v.poll_changes()).is_err() {
                    break;
                }
            }
        }));
    }

    pub fn reconnecting(&mut self, delay: Duration, reason: &'static str, cx: &Context<Self>) {
        self.network.disconnected(delay, reason);
        self.start_polls(cx);
        self.poll_changes();
    }

    pub fn polled(&mut self, reply: Reply, w: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        let Some(link) = &self.network.link else {
            return;
        };
        let watches = self.watches();
        let events = self
            .network
            .polls
            .finish(reply, link, &watches, &mut self.browser.members);
        for event in events {
            self.apply(event, w, cx);
        }
    }

    pub fn connection_status(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (delay, reason) = self.network.waiting.unwrap_or_default();
        let link = self.network.link.clone();
        h_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .px_2()
            .py_1()
            .bg(cx.theme().muted)
            .text_color(cx.theme().foreground)
            .child(Icon::new(I::RefreshCw).small())
            .child(
                div()
                    .text_sm()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child("Reconnecting…"),
            )
            .child(
                Button::new("network-retry")
                    .small()
                    .ghost()
                    .label("Retry now")
                    .tooltip(format!(
                        "{reason} Automatic retry after {} s.",
                        delay.as_secs_f32()
                    ))
                    .on_click(move |_, _, _| {
                        if let Some(link) = &link {
                            link.retry();
                        }
                    }),
            )
    }
}
