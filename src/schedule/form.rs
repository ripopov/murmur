use super::local;
use crate::{Murmur, profiles::prefilled, theme::icon};
use gpui_kit::{
    Entity, Focusable, FontWeight, KeystrokeEvent, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use jiff::{Timestamp, Zoned, tz::TimeZone};
use murmur_core::{
    Feature, When,
    drafts::Draft,
    scheduled::{Plan, Request, Row},
};

enum Source {
    Draft { slot: String, snapshot: Draft },
    Edit(Box<Row>),
}
impl Source {
    fn data(&self) -> &Draft {
        match self {
            Self::Draft { snapshot, .. } => snapshot,
            Self::Edit(row) => &row.draft,
        }
    }
}
pub struct Form {
    source: Source,
    title: String,
    text: Entity<TextareaState>,
    time: Entity<InputState>,
    original: String,
    weekly: Option<String>,
    pub(super) error: &'static str,
}

fn time_text(millis: i64) -> String {
    local(millis).map_or_else(String::new, |v| v.strftime("%Y-%m-%d %H:%M").to_string())
}

impl Murmur {
    pub fn schedule_button(&self, cx: &Context<Self>) -> Button {
        let active = self.state.draft(&self.slot()).is_some();
        icon("schedule", I::Clock, "Schedule message (Ctrl+Shift+Enter)")
            .disabled(self.schedule.pending.is_some())
            .on_click(self.listen(cx, move |v, _, w, cx| {
                if active {
                    v.schedule_new(&v.slot(), w, cx);
                } else {
                    v.show_scheduled(w, cx);
                }
            }))
    }
    pub fn schedule_new(&mut self, slot: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !self.config.enabled(Feature::Scheduled) || self.schedule.pending.is_some() {
            return;
        }
        if self.importing.contains_key(slot) {
            self.notice = "Wait for attachments to finish preparing";
        } else if self.state.conflict(slot).is_some() {
            self.notice = "Choose a draft version before scheduling";
        } else if let Some(snapshot) = self.state.draft(slot) {
            let next = When::Minutes(60)
                .resolve(&Zoned::now())
                .unwrap_or_else(|_| Timestamp::now());
            self.schedule_form(
                Source::Draft {
                    slot: slot.to_owned(),
                    snapshot,
                },
                Plan {
                    millis: next.as_millisecond(),
                    weekly: None,
                },
                w,
                cx,
            );
        } else {
            self.show_scheduled(w, cx);
        }
        cx.notify();
    }
    pub(super) fn schedule_existing(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.schedule.pending.is_some() {
            return;
        }
        if let Some(row) = self
            .schedule
            .rows
            .iter()
            .find(|r| r.id == id && r.editable())
        {
            let plan = row.plan.clone();
            self.schedule_form(Source::Edit(Box::new(row.clone())), plan, w, cx);
        }
    }
    fn schedule_form(
        &mut self,
        source: Source,
        plan: Plan,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (channel, reply) = match &source {
            Source::Draft { slot, .. } => slot
                .split_once(':')
                .map_or((slot.as_str(), false), |(channel, _)| (channel, true)),
            Source::Edit(row) => (row.channel.as_str(), !row.root.is_empty()),
        };
        let mut title = self
            .channels
            .iter()
            .find(|c| c.id == channel)
            .map_or_else(|| "Conversation".into(), |c| c.name.clone());
        if reply {
            title.push_str(" · Thread reply");
        }
        let original = time_text(plan.millis);
        let time = prefilled("YYYY-MM-DD HH:MM", &original, w, cx);
        let text = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(3, 6)
                .submit_on_enter(false)
                .placeholder("Message")
        });
        text.update(cx, |v, cx| {
            let body = &source.data().body;
            v.set_value(body.clone(), w, cx);
            v.set_selected_range(body.len()..body.len(), cx);
        });
        cx.subscribe(&time, |v, field, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(f) = v
                    .schedule
                    .form
                    .as_mut()
                    .filter(|f| f.time == field && !f.error.is_empty())
            {
                f.error = "";
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&text, |v, field, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(f) = v
                    .schedule
                    .form
                    .as_mut()
                    .filter(|f| f.text == field && !f.error.is_empty())
            {
                f.error = "";
                cx.notify();
            }
        })
        .detach();
        w.blur(cx);
        self.schedule.confirm = None;
        self.schedule.form = Some(Form {
            source,
            title,
            text,
            time,
            original,
            weekly: plan.weekly,
            error: "",
        });
        cx.notify();
    }
    fn close_schedule_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.schedule.pending.is_some() {
            return;
        }
        self.schedule.form = None;
        if !self.drafts.open && !cfg!(target_os = "android") {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    fn submit_schedule(&mut self, cx: &mut Context<Self>) {
        if self.schedule.pending.is_some() {
            return;
        }
        if let Some(form) = &mut self.schedule.form {
            match form.job(&self.state, cx) {
                Ok(job) => {
                    form.error = "";
                    self.schedule.pending = Some(self.schedule_job(job));
                }
                Err(error) => form.error = error,
            }
            cx.notify();
        }
    }
    pub fn schedule_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        match e.keystroke.key.as_str() {
            "escape" => self.close_schedule_form(w, cx),
            "enter" | "return" if e.keystroke.modifiers.control => self.submit_schedule(cx),
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
    }
}
impl Form {
    pub(super) fn original(&self) -> Option<(&str, &Draft)> {
        match &self.source {
            Source::Draft { slot, snapshot } => Some((slot, snapshot)),
            Source::Edit(_) => None,
        }
    }
    fn job(
        &self,
        state: &murmur_core::Workspace,
        cx: &Context<Murmur>,
    ) -> Result<Request, &'static str> {
        let local = self.time.read(cx).value();
        let millis = match &self.source {
            Source::Edit(row) if self.original == local.as_str() => row.plan.millis,
            _ => When::Custom(&local)
                .resolve(&Zoned::now())?
                .as_millisecond(),
        };
        let plan = Plan {
            millis,
            weekly: self.weekly.clone(),
        };
        let body = self.text.read(cx).value().to_string();
        Ok(match &self.source {
            Source::Draft { slot, snapshot } => {
                if state.draft(slot).as_ref() != Some(snapshot) || state.conflict(slot).is_some() {
                    return Err(
                        "The draft changed. Copy your edits and review both versions before scheduling.",
                    );
                }
                let draft = Draft {
                    body,
                    ..snapshot.clone()
                };
                Request::Create {
                    slot: slot.clone(),
                    draft,
                    plan,
                }
            }
            Source::Edit(row) => Request::Edit {
                original: row.clone(),
                body,
                plan,
            },
        })
    }
    fn preset(&mut self, when: When<'_>, w: &mut Window, cx: &mut Context<Murmur>) {
        match when.resolve(&Zoned::now()) {
            Ok(t) => {
                self.time.update(cx, |v, cx| {
                    v.set_value(time_text(t.as_millisecond()), w, cx);
                });
                self.error = "";
            }
            Err(error) => self.error = error,
        }
        cx.notify();
    }
    fn toggle_weekly(&mut self, cx: &mut Context<Murmur>) {
        if self.weekly.is_some() {
            self.weekly = None;
        } else if let Some(zone) = TimeZone::system().iana_name() {
            self.weekly = Some(zone.to_owned());
        } else {
            self.error = "The device has no named time zone";
        }
        cx.notify();
    }
}

impl Form {
    fn time_controls(
        &self,
        app: &Murmur,
        busy: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let weekly = app.config.enabled(Feature::Recurring) && self.source.data().files.is_empty();
        let zone = TimeZone::system()
            .iana_name()
            .unwrap_or("Local time")
            .to_owned();
        let repeat = self
            .weekly
            .as_ref()
            .map_or_else(|| "Repeat weekly".into(), |z| format!("Weekly · {z}"));
        let presets = [
            ("In 1 hour", When::Minutes(60)),
            ("Tomorrow at 9", When::Tomorrow),
            ("Monday at 9", When::Monday),
        ];
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(I::Clock).small().text_color(cx.theme().primary))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Delivery time"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(zone),
                    ),
            )
            .child(
                Input::new(&self.time)
                    .disabled(busy)
                    .aria_label("Local delivery time, YYYY-MM-DD HH:MM"),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children(presets.into_iter().map(|(label, when)| {
                        Button::new(label)
                            .small()
                            .label(label)
                            .disabled(busy)
                            .on_click(cx.listener(move |v, _, w, cx| {
                                if let Some(f) = &mut v.schedule.form {
                                    f.preset(when, w, cx);
                                }
                            }))
                    }))
                    .when(weekly || self.weekly.is_some(), |d| {
                        d.child(
                            Button::new("weekly")
                                .small()
                                .label(repeat)
                                .when(self.weekly.is_some(), ButtonVariants::primary)
                                .disabled(busy)
                                .on_click(cx.listener(|v, _, _, cx| {
                                    if let Some(f) = &mut v.schedule.form {
                                        f.toggle_weekly(cx);
                                    }
                                })),
                        )
                    }),
            )
    }
    fn form_title(busy: bool, editing: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .justify_between()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if editing {
                        "Edit scheduled message"
                    } else {
                        "Schedule message"
                    }),
            )
            .child(
                icon("close-schedule", I::X, "Cancel")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, w, cx| v.close_schedule_form(w, cx))),
            )
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let busy = app.schedule.pending.is_some();
        let editing = matches!(self.source, Source::Edit(_));
        let draft = self.source.data();
        v_flex()
            .size_full()
            .p_3()
            .items_center()
            .when(!compact, Styled::justify_center)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(580.))
                    .max_h_full()
                    .id("edit-scheduled")
                    .overflow_y_scroll()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().muted)
                    .p_4()
                    .gap_3()
                    .child(Self::form_title(busy, editing, cx))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .text_color(cx.theme().primary)
                                    .child(self.title.clone()),
                            )
                            .when(draft.priority.active(), |d| {
                                d.child(Murmur::priority_tag(draft.priority, cx))
                            }),
                    )
                    .when_some(draft.quote.as_deref(), |d, q| {
                        d.child(
                            div()
                                .text_sm()
                                .truncate()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{} · {}", q.author, q.excerpt)),
                        )
                    })
                    .child(
                        Textarea::new(&self.text)
                            .disabled(busy)
                            .aria_label("Scheduled message"),
                    )
                    .children(
                        draft
                            .files
                            .iter()
                            .map(|f| div().text_sm().truncate().child(format!("📎 {}", f.name))),
                    )
                    .child(self.time_controls(app, busy, cx))
                    .when(!self.error.is_empty(), |d| {
                        d.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().danger)
                                .child(self.error),
                        )
                    })
                    .child(
                        h_flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("cancel-schedule")
                                    .ghost()
                                    .label("Cancel")
                                    .disabled(busy)
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.close_schedule_form(w, cx)),
                                    ),
                            )
                            .child(
                                Button::new("save-schedule")
                                    .icon(I::CalendarClock)
                                    .primary()
                                    .label(if busy {
                                        "Saving…"
                                    } else if editing {
                                        "Save changes"
                                    } else {
                                        "Schedule"
                                    })
                                    .disabled(busy)
                                    .tooltip("Ctrl+Enter")
                                    .on_click(cx.listener(|v, _, _, cx| v.submit_schedule(cx))),
                            ),
                    ),
            )
    }
}
