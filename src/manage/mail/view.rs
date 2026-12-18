use super::super::view::{note, section};
use super::{Channel, Form, Invitation, Kind, Murmur, Panel, Report, Step, Tab};
use gpui_kit::{
    AnyElement, FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, Textarea},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::manage::mail::Delivery;

const fn kind_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Member => "Team member",
        Kind::Guest => "Guest",
        Kind::GuestLink => "Guest with sign-in link",
    }
}
const fn room_icon(r: &Channel) -> I {
    if r.private { I::LockKeyhole } else { I::Hash }
}
fn room_label(r: &Channel) -> String {
    format!(
        "{} · #{}{}",
        r.name,
        r.slug,
        if r.private { " · Private" } else { "" }
    )
}

impl Panel {
    pub(in crate::manage) const fn content_page(&self) -> usize {
        match self.tab {
            Tab::Details => 0,
            Tab::Members => 1,
            Tab::Invite => 2,
            Tab::Archives => 3,
            Tab::Email => match self.mail.as_ref() {
                Some(Form {
                    step: Step::Review(_),
                    ..
                }) => 5,
                Some(Form {
                    step: Step::Results(_),
                    ..
                }) => 6,
                _ => 4,
            },
        }
    }
    pub(in crate::manage) fn mail_panel(&self, cx: &Context<Murmur>) -> AnyElement {
        let Some(form) = &self.mail else {
            return div().into_any_element();
        };
        match &form.step {
            Step::Draft => form.draft(cx),
            Step::Review(letter) => review(letter, self.writing(), cx),
            Step::Results(report) => results(report, form.options.is_none(), cx),
        }
    }
}

impl Form {
    fn channel_choices(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let rooms = self.matches(cx);
        let selected = self.selected.len();
        let limit = 40;
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(section(if self.kind == Kind::Member {
                        "Channels · Optional"
                    } else {
                        "Channels · Select at least one"
                    }))
                    .child(note(format!("{selected} selected"), cx)),
            )
            .child(
                Input::new(&self.filter)
                    .cleanable(true)
                    .aria_label("Filter channels (Ctrl+F)"),
            )
            .child(
                h_flex()
                    .id("invite-rooms")
                    .flex_wrap()
                    .gap_1()
                    .max_h(px(110.))
                    .overflow_y_scroll()
                    .children(rooms.iter().take(limit).enumerate().map(|(i, r)| {
                        let selected = self.selected.contains(&r.id);
                        let id = r.id.clone();
                        Button::new(("invite-room", i))
                            .small()
                            .icon(room_icon(r))
                            .label(r.name.clone())
                            .tooltip(room_label(r))
                            .when(selected, ButtonVariants::primary)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.toggle_email_channel(Some(&id), cx);
                            }))
                    })),
            )
            .when(rooms.is_empty(), |d| {
                d.child(note("No available channels match.", cx))
            })
            .when(rooms.len() > limit, |d| {
                d.child(note(
                    "Showing the first 40 matches. Refine the filter for more.",
                    cx,
                ))
            })
    }
    fn draft(&self, cx: &Context<Murmur>) -> AnyElement {
        let Some(options) = &self.options else {
            return div().into_any_element();
        };
        let kinds = [
            (Kind::Member, options.access.members),
            (Kind::Guest, options.access.guests),
            (Kind::GuestLink, options.access.magic),
        ];
        v_flex()
            .gap_3()
            .flex_shrink_0()
            .child(
                h_flex().flex_wrap().gap_1().children(
                    kinds
                        .into_iter()
                        .enumerate()
                        .filter(|(_, (_, show))| *show)
                        .map(|(i, (kind, _))| {
                            Button::new(("mail-type", i))
                                .small()
                                .label(kind_title(kind))
                                .tooltip(format!("{} (Alt+{})", kind_title(kind), i + 1))
                                .when(kind == self.kind, ButtonVariants::primary)
                                .on_click(cx.listener(move |v, _, _, cx| v.mail_kind(kind, cx)))
                        }),
                ),
            )
            .when(self.kind == Kind::GuestLink, |d| {
                d.child(note(
                    "Each guest will receive a link to sign in by email.",
                    cx,
                ))
            })
            .child(
                v_flex()
                    .gap_1()
                    .child(section("Email addresses"))
                    .child(
                        Textarea::new(&self.emails)
                            .aria_label("Recipient email addresses (Ctrl+L)"),
                    )
                    .child(note(
                        "Separate addresses with commas, spaces or line breaks.",
                        cx,
                    )),
            )
            .child(self.channel_choices(cx))
            .child(
                v_flex()
                    .gap_1()
                    .child(section("Message · Optional"))
                    .child(Textarea::new(&self.note).aria_label("Invitation message (Ctrl+M)")),
            )
            .child(
                h_flex().justify_end().child(
                    Button::new("review-mail")
                        .primary()
                        .label("Review invitations")
                        .tooltip("Review invitations (Ctrl+Enter)")
                        .on_click(cx.listener(|v, _, w, cx| v.review_mail(w, cx))),
                ),
            )
            .into_any_element()
    }
}

fn review(letter: &Invitation, busy: bool, cx: &Context<Murmur>) -> AnyElement {
    let count = letter.addresses().len();
    v_flex()
        .gap_3()
        .flex_shrink_0()
        .child(
            h_flex()
                .gap_2()
                .child(Icon::new(I::Mail).text_color(cx.theme().primary))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Review invitations"),
                ),
        )
        .child(
            v_flex()
                .gap_1()
                .child(section(kind_title(letter.kind())))
                .child(div().child(letter.addresses().join(", "))),
        )
        .when(!letter.channels().is_empty(), |d| {
            d.child(v_flex().gap_1().child(section("Channels")).children(
                letter.channels().iter().map(|r| {
                    h_flex()
                        .gap_2()
                        .child(Icon::new(room_icon(r)).small())
                        .child(div().child(room_label(r)))
                }),
            ))
        })
        .when(!letter.message().is_empty(), |d| {
            d.child(
                v_flex().gap_1().child(section("Message")).child(
                    div()
                        .rounded_md()
                        .bg(cx.theme().muted)
                        .p_3()
                        .child(letter.message().to_owned()),
                ),
            )
        })
        .child(
            h_flex()
                .flex_wrap()
                .gap_2()
                .justify_end()
                .child(
                    Button::new("edit-mail")
                        .label("Edit")
                        .tooltip("Edit (Esc)")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, w, cx| v.edit_mail(false, w, cx))),
                )
                .child(
                    Button::new("send-mail")
                        .primary()
                        .icon(I::SendHorizontal)
                        .label(if count == 1 {
                            "Send invitation".into()
                        } else {
                            format!("Send {count} invitations")
                        })
                        .tooltip("Send invitations (Ctrl+S)")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, _, cx| v.send_mail(cx))),
                ),
        )
        .into_any_element()
}

fn results(report: &Report, disabled: bool, cx: &Context<Murmur>) -> AnyElement {
    let failed = report
        .recipients
        .iter()
        .any(|(_, r)| matches!(r, Delivery::Refused(_)));
    v_flex()
        .gap_3()
        .flex_shrink_0()
        .child(section("Invitation results"))
        .children(report.recipients.iter().map(|(address, state)| {
            let (label, color) = match state {
                Delivery::Accepted => ("Accepted by server", cx.theme().primary),
                Delivery::Refused(reason) => (*reason, cx.theme().danger),
                Delivery::Unknown => (
                    "Unconfirmed · Check before resending",
                    cx.theme().muted_foreground,
                ),
            };
            h_flex()
                .gap_2()
                .flex_wrap()
                .justify_between()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().child(address.clone()))
                .child(div().text_sm().text_color(color).child(label))
        }))
        .child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .justify_end()
                .when(failed, |d| {
                    d.child(
                        Button::new("retry-refused")
                            .disabled(disabled)
                            .label("Edit declined invitations")
                            .tooltip("Edit declined addresses only (Ctrl+R)")
                            .on_click(cx.listener(|v, _, w, cx| v.edit_mail(true, w, cx))),
                    )
                })
                .child(
                    Button::new("new-mail")
                        .disabled(disabled)
                        .primary()
                        .label("Invite more")
                        .tooltip("New invitation (Ctrl+N)")
                        .on_click(cx.listener(|v, _, w, cx| v.edit_mail(false, w, cx))),
                ),
        )
        .into_any_element()
}
