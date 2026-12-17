use super::{Action, local};
use crate::{Murmur, theme::icon};
use gpui_kit::{
    FontWeight, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::scheduled::{Row, count};

impl Murmur {
    pub fn schedule_count(&self) -> usize {
        count(&self.schedule.rows, &self.channel, &self.reply)
    }
    pub fn scheduled_button(n: usize, cx: &Context<Self>) -> Button {
        icon("scheduled-items", I::Clock, "Scheduled messages")
            .small()
            .label(n.to_string())
            .on_click(cx.listener(|v, _, w, cx| v.show_scheduled(w, cx)))
    }
    pub fn scheduled_link(&self, cx: &Context<Self>) -> Button {
        let n = self.schedule.rows.len();
        Button::new("open-scheduled")
            .small()
            .ghost()
            .icon(I::CalendarClock)
            .label(if n == 0 {
                "Scheduled".into()
            } else {
                format!("Scheduled  {n}")
            })
            .on_click(cx.listener(|v, _, w, cx| v.show_scheduled(w, cx)))
    }
    fn scheduled_heading(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                icon("close-scheduled", I::ArrowLeft, "Return to conversation")
                    .on_click(cx.listener(|v, _, w, cx| v.close_drafts(w, cx))),
            )
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .child("Scheduled"),
            )
            .child(div().flex_1())
            .child(
                Button::new("back-drafts")
                    .small()
                    .ghost()
                    .icon(I::FilePenLine)
                    .label("Drafts")
                    .on_click(cx.listener(|v, _, w, cx| v.show_drafts(w, cx))),
            )
            .child(
                icon("refresh-scheduled", I::RefreshCw, "Refresh")
                    .small()
                    .disabled(self.schedule.listing.is_some())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.refresh_scheduled();
                        cx.notify();
                    })),
            )
    }
    fn scheduled_controls(
        &self,
        row: &Row,
        i: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let busy = self.schedule.pending.is_some();
        let send = row.id.clone();
        let delete = row.id.clone();
        let copy = row.draft.body.clone();
        let edit = row.id.clone();
        h_flex()
            .flex_wrap()
            .gap_1()
            .when(row.editable(), |d| {
                d.child(
                    Button::new(("edit-scheduled", i))
                        .small()
                        .ghost()
                        .label("Edit")
                        .icon(I::Pencil)
                        .disabled(busy)
                        .on_click(
                            cx.listener(move |v, _, w, cx| v.schedule_existing(&edit, w, cx)),
                        ),
                )
            })
            .when(row.immediate(), |d| {
                d.child(
                    Button::new(("now", i))
                        .small()
                        .ghost()
                        .label("Send now")
                        .icon(I::SendHorizontal)
                        .disabled(busy)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.schedule_action(&send, Action::Send, cx);
                        })),
                )
            })
            .when(!copy.is_empty(), |d| {
                d.child(
                    icon(("copy-scheduled", i), I::Copy, "Copy text")
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                copy.clone(),
                            ));
                            v.schedule.last_action = "Copied message";
                            cx.notify();
                        })),
                )
            })
            .child(div().flex_1())
            .child(
                icon(("cancel-delivery", i), I::Trash, "Cancel schedule")
                    .small()
                    .disabled(busy)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.schedule_action(&delete, Action::Cancel, cx);
                    })),
            )
    }
    fn confirm_schedule(
        &self,
        row: &Row,
        action: Action,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let busy = self.schedule.pending.is_some();
        let id = row.id.clone();
        let (warning, label) = match action {
            Action::Send => (
                "This posts immediately, then cancels the schedule. If cancellation fails, another copy could arrive later.",
                "Send now",
            ),
            Action::Cancel if row.plan.weekly.is_some() => (
                "Cancel all future messages in this weekly series?",
                "End series",
            ),
            Action::Cancel => (
                "Cancel delivery and remove this scheduled message?",
                "Cancel delivery",
            ),
        };
        v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(cx.theme().muted)
            .text_sm()
            .child(warning)
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("keep-schedule")
                            .small()
                            .label("Go back")
                            .disabled(busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.schedule.confirm = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("confirm-schedule")
                            .small()
                            .label(label)
                            .when(action == Action::Send, ButtonVariants::primary)
                            .when(action == Action::Cancel, ButtonVariants::danger)
                            .disabled(busy)
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.schedule_action(&id, action, cx)),
                            ),
                    ),
            )
    }
    fn row_title(&self, row: &Row, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = self
            .channels
            .iter()
            .find(|r| r.id == row.channel)
            .map_or_else(|| "Conversation".to_owned(), |r| r.name.clone());
        let target = row.id.clone();

        let when =
            local(row.plan.millis).map_or_else(String::new, |v| v.strftime("%H:%M %Z").to_string());
        h_flex()
            .gap_2()
            .child(
                Icon::new(if row.root.is_empty() {
                    I::Hash
                } else {
                    I::MessagesSquare
                })
                .small()
                .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .min_w_0()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                Button::new(("edit-time", i))
                    .small()
                    .ghost()
                    .icon(I::Clock)
                    .label(when)
                    .disabled(!row.editable() || self.schedule.pending.is_some())
                    .on_click(cx.listener(move |v, _, w, cx| v.schedule_existing(&target, w, cx))),
            )
    }
    fn scheduled_item(&self, row: &Row, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let open = row.id.clone();
        let id = SharedString::from(format!("scheduled-{}", row.id));
        let confirm = self
            .schedule
            .confirm
            .as_ref()
            .filter(|(r, _)| r.id == row.id);
        v_flex()
            .min_w_0()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .p_3()
            .when(self.bubbles(), |d| {
                d.bg(cx.theme().sidebar_accent.opacity(0.5))
            })
            .child(self.row_title(row, i, cx))
            .when(!row.root.is_empty(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Thread reply"),
                )
            })
            .when_some(row.plan.weekly.as_ref(), |d, zone| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().primary)
                        .child(format!("Weekly · {zone}")),
                )
            })
            .when(row.draft.priority.active(), |d| {
                d.child(h_flex().child(Self::priority_tag(row.draft.priority, cx)))
            })
            .when_some(row.draft.quote.as_deref(), |d, q| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(format!("{} · {}", q.author, q.excerpt)),
                )
            })
            .child(
                div()
                    .id(id)
                    .cursor_pointer()
                    .child(self.markdown(
                        SharedString::from(format!("scheduled-text-{i}")),
                        &row.draft.body,
                        cx,
                    ))
                    .on_click(cx.listener(move |v, e: &gpui_kit::ClickEvent, w, cx| {
                        if cfg!(target_os = "android") || e.click_count() == 2 {
                            v.schedule_existing(&open, w, cx);
                        }
                    })),
            )
            .children(
                row.draft
                    .files
                    .iter()
                    .map(|f| div().text_sm().truncate().child(format!("📎 {}", f.name))),
            )
            .when_some(row.issue(), |d, error| {
                d.child(div().text_color(cx.theme().danger).text_sm().child(error))
            })
            .map(|d| {
                if let Some((_, action)) = confirm {
                    d.child(self.confirm_schedule(row, *action, cx))
                } else {
                    d.child(self.scheduled_controls(row, i, cx))
                }
            })
    }
    pub fn scheduled_view(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rows = &self.schedule.rows;
        let mut day = None;
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.scheduled_heading(cx))
            .when_some(self.schedule.issue, |d, e| {
                d.child(
                    div()
                        .mt_3()
                        .mx_4()
                        .text_color(cx.theme().danger)
                        .text_sm()
                        .child(e),
                )
            })
            .when(!self.schedule.last_action.is_empty(), |d| {
                d.child(
                    div()
                        .p_2()
                        .mx_4()
                        .mt_2()
                        .rounded_md()
                        .bg(cx.theme().muted)
                        .text_sm()
                        .child(self.schedule.last_action),
                )
            })
            .when(rows.is_empty(), |d| {
                d.child(
                    v_flex()
                        .flex_1()
                        .gap_2()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(I::CalendarClock)
                                .large()
                                .text_color(cx.theme().primary),
                        )
                        .child(if self.schedule.listing.is_some() {
                            "Checking delivery times…"
                        } else {
                            "No scheduled messages"
                        }),
                )
            })
            .when(!rows.is_empty(), |d| {
                d.child(
                    v_flex()
                        .id("scheduled-list")
                        .overflow_y_scroll()
                        .flex_1()
                        .gap_3()
                        .p_3()
                        .when(!compact, Styled::px_5)
                        .children(rows.iter().enumerate().map(|(i, row)| {
                            let date = local(row.plan.millis).map(|t| t.date());
                            let changed = day != date;
                            day = date;
                            v_flex()
                                .flex_shrink_0()
                                .when_some(date.filter(|_| changed), |d, date| {
                                    d.child(Self::date_line(date, cx))
                                })
                                .child(self.scheduled_item(row, i, cx))
                        })),
                )
            })
    }
}
