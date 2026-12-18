//! Connection feedback is independent of transient notices and incoming posts.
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
use murmur_core::Connection;
use std::time::Duration;

#[derive(Default)]
pub struct State {
    pub link: Option<Connection>,
    waiting: Option<(Duration, &'static str)>,
}

impl State {
    pub fn hint(&self) {
        if let Some(link) = &self.link {
            link.network_changed();
        }
    }

    pub const fn connected(&mut self) {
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
