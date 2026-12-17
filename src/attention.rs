use crate::{Murmur, profiles::prefilled, theme::icon};
use gpui_kit::{
    Entity, Focusable, FontWeight, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::*,
};
use jiff::{Timestamp, Zoned};
use murmur_core::{Command, Feature, Level, Post, Priority, Receipt, Role, When};

impl Murmur {
    pub fn priority(&self) -> Priority {
        self.state
            .priorities
            .get(&self.slot())
            .copied()
            .unwrap_or_default()
    }
    pub fn set_priority(
        &mut self,
        priority: Priority,
        close: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if priority.active() {
            self.state.priorities.insert(self.slot(), priority);
        } else {
            self.state.priorities.remove(&self.slot());
        }
        self.tools.priority = !close;
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        self.draft_changed(&self.slot(), cx);
        cx.notify();
    }
    pub fn priority_button(&self, cx: &Context<Self>) -> Button {
        let current = self.priority();
        icon("priority", I::Flag, "Message priority")
            .when(current.level == Level::Urgent, ButtonVariants::danger)
            .when(
                current.level != Level::Urgent && (current.active() || self.tools.priority),
                ButtonVariants::primary,
            )
            .on_click(cx.listener(|v, _, _, cx| {
                v.tools.priority = !v.tools.priority;
                cx.notify();
            }))
    }
    pub fn priority_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let current = self.priority();
        let licensed = self.config.enabled(Feature::Acknowledgements);
        let guests = self.config.enabled(Feature::PersistentGuests);
        let can_repeat = self.config.enabled(Feature::Persistent)
            && (guests
                || self
                    .contacts
                    .people
                    .get(&self.me)
                    .is_some_and(|p| !matches!(p.role, Role::Guest)));
        h_flex()
            .flex_wrap()
            .gap_1()
            .px_1()
            .children(
                [Level::Standard, Level::Important, Level::Urgent].map(|level| {
                    let mut next = current;
                    next.level = level;
                    next.persistent &= level == Level::Urgent;
                    Button::new(next.label())
                        .label(next.label())
                        .small()
                        .when(level == current.level, ButtonVariants::primary)
                        .on_click(
                            cx.listener(move |v, _, w, cx| v.set_priority(next, !licensed, w, cx)),
                        )
                }),
            )
            .when(licensed, |d| {
                d.child(
                    Button::new("ask-ack")
                        .small()
                        .label("Request acknowledgement")
                        .when(current.ack, ButtonVariants::primary)
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.set_priority(
                                Priority {
                                    ack: !current.ack,
                                    ..current
                                },
                                false,
                                w,
                                cx,
                            );
                        })),
                )
            })
            .when(can_repeat && current.level == Level::Urgent, |d| {
                d.child(
                    Button::new("repeat")
                        .small()
                        .label(format!("Repeat every {} min", self.config.notify_minutes))
                        .when(current.persistent, ButtonVariants::primary)
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.set_priority(
                                Priority {
                                    persistent: !current.persistent,
                                    ..current
                                },
                                false,
                                w,
                                cx,
                            );
                        })),
                )
            })
            .child(
                icon("close-priority", I::X, "Close priority")
                    .small()
                    .on_click(cx.listener(move |v, _, w, cx| v.set_priority(current, true, w, cx))),
            )
    }
    pub fn priority_tag(p: Priority, cx: &Context<Self>) -> impl IntoElement + use<> {
        let text = if p.level == Level::Urgent {
            cx.theme().danger
        } else {
            cx.theme().primary
        };
        let title = if p.level == Level::Standard && p.ack {
            "Acknowledgement requested"
        } else {
            p.label()
        };
        h_flex()
            .gap_1()
            .px_1()
            .rounded_sm()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(text)
            .bg(text.opacity(0.13))
            .child(Icon::new(if p.persistent { I::BellRing } else { I::Flag }).xsmall())
            .child(title)
    }
    pub fn receipt(&mut self, row: &Receipt) {
        for p in self
            .timeline
            .rows
            .iter_mut()
            .chain(self.timeline.parent.iter_mut())
            .chain(self.tools.feed.rows.iter_mut())
        {
            p.receipt(row);
        }
        self.load_profiles([row.user.clone()], false);
        self.scroll.invalidate();
    }
    pub fn receipt_button(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mine = p.acknowledgements.get(&self.me);
        let expired =
            mine.is_some_and(|t| Timestamp::now().as_millisecond().saturating_sub(*t) > 300_000);
        let add = mine.is_none();
        let id = p.id.clone();
        let users = p
            .acknowledgements
            .iter()
            .take(40)
            .map(|(user, t)| {
                format!(
                    "{} · {}",
                    self.contacts.people.username(user),
                    crate::timestamp(*t)
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        h_flex()
            .gap_1()
            .mt_1()
            .child(
                Button::new("acknowledge")
                    .small()
                    .icon(I::CheckCheck)
                    .label(if add {
                        "Acknowledge"
                    } else if expired {
                        "Acknowledged"
                    } else {
                        "Undo acknowledgement"
                    })
                    .when(!add, ButtonVariants::primary)
                    .disabled(expired || !self.config.enabled(Feature::Acknowledgements))
                    .on_click(cx.listener(move |v, _, _, _| {
                        v.request(Command::Acknowledge(id.clone(), add));
                    })),
            )
            .when(!users.is_empty(), |d| {
                d.child(
                    Button::new("receipt-count")
                        .ghost()
                        .small()
                        .label(p.acknowledgements.len().to_string())
                        .tooltip(users),
                )
            })
    }
}
pub struct Reminder {
    source: Post,
    ticket: u64,
    field: Entity<InputState>,
    sending: bool,
    error: &'static str,
}
impl Murmur {
    pub fn reminder_button(p: &Post, i: usize, cx: &Context<Self>) -> Button {
        let post = p.clone();
        icon(("reminder", i), I::Bell, "Remind me")
            .small()
            .on_click(cx.listener(move |v, _, w, cx| v.open_reminder(&post, w, cx)))
    }
    fn open_reminder(&mut self, p: &Post, w: &mut Window, cx: &mut Context<Self>) {
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        let ticket = self.tools.ticket;
        let field = prefilled("YYYY-MM-DD HH:MM", "", w, cx);
        cx.subscribe(&field, move |v, s, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. })
                && v.tools
                    .reminder
                    .as_ref()
                    .is_some_and(|r| r.ticket == ticket)
            {
                v.remind(When::Custom(&s.read(cx).value()), cx);
            }
        })
        .detach();
        self.tools.menu.clear();
        self.tools.reminder = Some(Reminder {
            source: p.clone(),
            ticket,
            field,
            sending: false,
            error: "",
        });
        self.scroll.invalidate();
        cx.notify();
    }
    fn remind(&mut self, when: When<'_>, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.tools.reminder
            && !f.sending
        {
            match when.resolve(&Zoned::now()) {
                Ok(time) => {
                    f.sending = true;
                    f.error = "";
                    let command = Command::Remind(f.ticket, f.source.id.clone(), time.as_second());
                    self.request(command);
                }
                Err(e) => f.error = e,
            }
            cx.notify();
        }
    }
    pub fn reminded(
        &mut self,
        ticket: u64,
        result: Result<(), &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(f) = self.tools.reminder.as_mut().filter(|f| f.ticket == ticket) {
            f.sending = false;
            if let Err(e) = result {
                f.error = e;
            } else {
                if !self.tools.private.iter().any(|r| {
                    r.reminder
                        .as_ref()
                        .is_some_and(|(id, _)| *id == f.source.id)
                }) {
                    self.notice = "Reminder set";
                }
                self.tools.reminder = None;
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
    }
}
pub const PRESETS: [(&str, When<'static>); 6] = [
    ("20 minutes", When::Minutes(20)),
    ("1 hour", When::Minutes(60)),
    ("3 hours", When::Minutes(180)),
    ("Tomorrow at 9", When::Tomorrow),
    ("Monday at 9", When::Monday),
    ("Next week", When::Minutes(10080)),
];
impl Reminder {
    pub fn render(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .mx_3()
            .gap_2()
            .rounded_lg()
            .p_3()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(I::Bell).small())
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Remind me"))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_sm()
                            .child(murmur_core::quote::excerpt(
                                &self.source.body,
                                !self.source.files.is_empty(),
                                80,
                            )),
                    )
                    .child(
                        icon("cancel-reminder", I::X, "Cancel")
                            .small()
                            .disabled(self.sending)
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.tools.reminder = None;
                                v.composer.read(cx).focus_handle(cx).focus(w, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(PRESETS.map(|(title, delay)| {
                        Button::new(title)
                            .small()
                            .label(title)
                            .disabled(self.sending)
                            .on_click(cx.listener(move |v, _, _, cx| v.remind(delay, cx)))
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.field).aria_label("Local reminder time")),
                    )
                    .child(
                        Button::new("set-reminder")
                            .primary()
                            .label("Set time")
                            .disabled(self.sending)
                            .on_click(cx.listener(|v, _, _, cx| {
                                if let Some(f) = &v.tools.reminder {
                                    v.remind(When::Custom(&f.field.read(cx).value()), cx);
                                }
                            })),
                    ),
            )
            .when(!self.error.is_empty(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(self.error),
                )
            })
    }
}

impl Murmur {
    pub fn private_note(&mut self, note: murmur_core::Ephemeral) {
        if note.reminder.is_some() && self.notice == "Reminder set" && note.channel == self.channel
        {
            self.notice = "";
        }
        let notes = &mut self.tools.private;
        notes.retain(|n| n.id != note.id);
        if notes.len() >= 64 {
            notes.pop_front();
        }
        notes.push_back(note);
    }
    pub fn private_card(
        &self,
        note: &murmur_core::Ephemeral,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = note.id.clone();
        let text = note.reminder.as_ref().map_or_else(
            || note.message.clone(),
            |(_, time)| {
                format!(
                    "Reminder set for {}",
                    time.to_zoned(jiff::tz::TimeZone::system())
                        .strftime("%a, %b %-d, %Y at %H:%M %Z")
                )
            },
        );
        h_flex()
            .mx_4()
            .gap_2()
            .rounded_md()
            .py_2()
            .px_3()
            .bg(cx.theme().muted)
            .text_sm()
            .child(
                Icon::new(if note.reminder.is_some() {
                    I::Bell
                } else {
                    I::Lock
                })
                .small()
                .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .id("private-text")
                    .flex_1()
                    .min_w_0()
                    .max_h(gpui_kit::px(if note.presentation.is_some() {
                        290.
                    } else {
                        104.
                    }))
                    .overflow_y_scroll()
                    .when(!text.is_empty(), |d| d.child(text))
                    .when_some(note.presentation.as_deref(), |d, rich| {
                        d.child(self.cards(&note.id, rich, false, cx))
                    }),
            )
            .when_some(note.reminder.as_ref(), |d, (post, _)| {
                let target = post.clone();
                d.child(
                    icon("open-reminder", I::ExternalLink, "Open original message")
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| v.locate(&target, cx))),
                )
            })
            .child(
                icon("close-private", I::X, "Dismiss")
                    .small()
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.tools.private.retain(|n| n.id != id);
                        cx.notify();
                    })),
            )
    }
}
