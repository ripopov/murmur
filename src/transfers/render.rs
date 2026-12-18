use super::{Progress, Task};
use crate::{Murmur, chat::Shelf, theme::icon};
use gpui_kit::{
    FontWeight, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px, relative,
};
use murmur_core::Post;
use murmur_core::transfer;

pub(super) fn bytes(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{} KiB", n.div_ceil(1024)),
        _ => {
            let units = n / 1_048_576;
            let tenth = n % 1_048_576 * 10 / 1_048_576;
            format!("{units}.{tenth} MiB")
        }
    }
}
fn fraction(sent: u64, total: u64) -> u16 {
    let clamped = u128::from(sent.min(total)) * 100 / u128::from(total.max(1));
    u16::try_from(clamped).unwrap_or_default()
}
pub fn label(progress: Progress) -> String {
    match progress {
        Progress::Queued => "Queued".to_owned(),
        Progress::Connecting => "Connecting…".to_owned(),
        Progress::Finishing => "Confirming…".to_owned(),
        Progress::Bytes {
            index,
            count,
            sent,
            total,
        } => {
            let part = if count > 1 {
                format!("File {} of {count} · ", index + 1)
            } else {
                String::new()
            };
            let amount = bytes(sent);
            total.filter(|n| *n > 0).map_or_else(
                || format!("{part}{amount}"),
                |n| format!("{part}{amount} / {} · {}%", bytes(n), fraction(sent, n)),
            )
        }
    }
}
impl Task {
    fn status(&self) -> String {
        match self.result {
            Some(Ok(())) => self
                .save
                .as_ref()
                .map_or_else(|| "Sent".to_owned(), super::downloads::Download::status),
            Some(Err(error)) => error.to_owned(),
            None if self.control.cancelled() => "Stopping…".to_owned(),
            None if matches!(self.progress,Progress::Bytes{sent,total:Some(size),..} if size>0 && sent==size) =>
            {
                let stage = if self.save.is_some() {
                    "Saving…"
                } else {
                    "Awaiting server…"
                };
                format!("{} · {stage}", label(self.progress))
            }
            None => label(self.progress),
        }
    }
    fn indicator(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let width = if let Progress::Bytes {
            sent,
            total: Some(total),
            ..
        } = self.progress
        {
            fraction(sent, total)
        } else {
            0
        };
        v_flex()
            .min_w_0()
            .gap_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(self.status())
            .when(self.result.is_none() && width > 0, |d| {
                d.child(
                    div()
                        .h(px(3.))
                        .w_full()
                        .rounded_full()
                        .bg(cx.theme().border)
                        .child(
                            div()
                                .rounded_full()
                                .h_full()
                                .bg(cx.theme().primary)
                                .w(relative(f32::from(width) / 100.)),
                        ),
                )
            })
    }
    fn entry(
        &self,
        confirm: Option<transfer::Id>,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let id = self.control.id();
        h_flex()
            .id(SharedString::from(id.to_string()))
            .gap_3()
            .py_2()
            .px_3()
            .child(
                Icon::new(if self.save.is_some() {
                    I::Download
                } else {
                    I::Upload
                })
                .small()
                .text_color(cx.theme().primary),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_1()
                    .child(div().truncate().text_sm().child(self.name.clone()))
                    .child(self.indicator(cx)),
            )
            .when(self.result.is_none() && self.control.active(), |d| {
                d.child(
                    Button::new("cancel")
                        .small()
                        .ghost()
                        .label("Cancel")
                        .on_click(cx.listener(move |v, _, _, cx| v.cancel_transfer(id, cx))),
                )
            })
            .when_some(self.save.as_ref(), |d, file| {
                d.when_some(file.saved.as_ref(), |d, receipt| {
                    d.child(self.download_actions(receipt, confirm, cx))
                })
                .when(self.result.is_some_and(|r| r.is_err()), |d| {
                    d.child(
                        Button::new("retry")
                            .small()
                            .ghost()
                            .label("Retry")
                            .on_click(cx.listener(move |v, _, _, cx| v.retry_download(id, cx))),
                    )
                })
            })
    }
}
impl Murmur {
    pub fn transfer_button(&self, cx: &Context<Self>) -> Button {
        icon("transfer-list", I::ArrowDownToLine, "Transfers (Ctrl+J)")
            .when(self.shelf == Shelf::Transfers, ButtonVariants::primary)
            .on_click(cx.listener(|v, _, w, cx| v.toggle_transfers(w, cx)))
    }
    pub fn transfer_view(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .mx_4()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .px_3()
                    .py_1()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Transfers"))
                    .child(
                        div()
                            .truncate()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.transfers.library.summary()),
                    )
                    .child(
                        icon("refresh-transfers", I::RotateCw, "Refresh transfers (F5)")
                            .small()
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.reload_downloads();
                                cx.notify();
                            })),
                    )
                    .child(self.transfers.library.button(cx))
                    .when(
                        self.transfers
                            .rows
                            .iter()
                            .any(|r| r.result.is_some() && !r.name.is_empty()),
                        |d| {
                            d.child(
                                Button::new("clear-transfers")
                                    .ghost()
                                    .small()
                                    .label("Clear finished")
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.clear_downloads(None);
                                        cx.notify();
                                    })),
                            )
                        },
                    )
                    .child(
                        icon("close-transfers", I::X, "Close transfers")
                            .small()
                            .on_click(cx.listener(|v, _, w, cx| v.toggle_transfers(w, cx))),
                    ),
            )
            .children(self.transfers.library.form(cx))
            .children(self.batch_progress(cx))
            .child(
                v_flex()
                    .id("transfers")
                    .max_h(px(196.))
                    .overflow_y_scroll()
                    .when(!self.transfers.visible(), |d| {
                        d.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_color(cx.theme().muted_foreground)
                                .text_sm()
                                .child("No transfers yet"),
                        )
                    })
                    .children(
                        self.transfers
                            .rows
                            .iter()
                            .filter(|r| !r.name.is_empty())
                            .map(|r| r.entry(self.transfers.library.confirm, cx)),
                    ),
            )
    }
    pub fn delivery(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let row = self.transfers.rows.iter().find(|r| r.pending == p.key());
        let error = self
            .transfers
            .errors
            .get(p.key())
            .copied()
            .unwrap_or("Delivery unconfirmed. Check the conversation before retrying.");
        h_flex()
            .flex_wrap()
            .gap_2()
            .text_sm()
            .when(p.failed, |d| {
                let post = p.clone();
                d.when(!self.bubbles(), |d| {
                    d.child(
                        Icon::new(I::TriangleAlert)
                            .small()
                            .text_color(cx.theme().warning),
                    )
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(if error == transfer::CANCELLED {
                            "Cancelled • message kept for retry"
                        } else {
                            error
                        }),
                )
                .child(
                    Button::new(SharedString::from(format!("recover-{}", p.key())))
                        .ghost()
                        .small()
                        .label("Move to draft")
                        .on_click(cx.listener(move |v, _, w, cx| v.recover_post(&post, w, cx))),
                )
            })
            .when_some(row.filter(|r| !p.failed && !r.name.is_empty()), |d, r| {
                let id = r.control.id();
                d.child(r.indicator(cx)).when(r.control.active(), |d| {
                    d.child(
                        Button::new(SharedString::from(format!("stop-{id}")))
                            .small()
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(move |v, _, _, cx| v.cancel_transfer(id, cx))),
                    )
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_upload_still_waits_for_the_server() {
        let mut task = Task {
            control: transfer::Control::default(),
            name: "file.txt".into(),
            pending: "local".into(),
            save: None,
            progress: Progress::Queued,
            result: None,
        };
        let set = |sent| Progress::Bytes {
            index: 0,
            count: 1,
            sent,
            total: Some(100),
        };
        task.progress = set(42);
        assert!(task.status().contains("42%"));
        task.progress = set(100);
        assert!(task.status().contains("Awaiting server"));
        task.progress = Progress::Finishing;
        assert_eq!(task.status(), "Confirming…");
        task.result = Some(Ok(()));
        assert_eq!(task.status(), "Sent");
    }
    #[test]
    fn amounts_and_fractions() {
        assert_eq!(fraction(u64::MAX, u64::MAX), 100);
        assert_eq!(fraction(0, 0), 0);
        assert_eq!(fraction(55, 50), 100);
        assert_eq!(bytes(1_572_864), "1.5 MiB");
        assert_eq!(
            label(Progress::Bytes {
                index: 1,
                count: 3,
                sent: 1024,
                total: Some(4096)
            }),
            "File 2 of 3 · 1 KiB / 4 KiB · 25%"
        );
        assert_eq!(
            label(Progress::Bytes {
                index: 0,
                count: 1,
                sent: 113,
                total: None
            }),
            "113 B"
        );
    }
}
