use crate::{Murmur, theme::icon};
use gpui_kit::{
    Focusable, FontWeight, SharedString, Task, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Command, Event, Feature,
    drafts::{Choice, Draft},
    quote::excerpt,
};

#[derive(Default, PartialEq, Eq)]
enum Sync {
    #[default]
    Idle,
    Running,
    Queued,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Send,
    Discard,
}
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    enabled: Option<bool>,
    changing: bool,
    sync: Sync,
    issue: Option<&'static str>,
    timer: Option<Task<()>>,
    confirmation: Option<(String, Option<Draft>, Action)>,
}
impl Panel {
    fn synced(&self) -> bool {
        self.enabled == Some(true) && !self.changing
    }
    pub fn close(&mut self) {
        self.open = false;
        self.confirmation = None;
    }
}

impl Murmur {
    pub fn sync_drafts(&mut self) {
        if self.team.is_empty() || self.channels.is_empty() || !self.drafts.synced() {
            return;
        }
        if self.drafts.sync != Sync::Idle {
            self.drafts.sync = Sync::Queued;
            return;
        }
        self.drafts.sync = Sync::Running;
        self.request(
            self.state
                .sync_drafts(&self.team, self.channels.iter().map(|r| r.id.as_str())),
        );
    }
    pub fn drafts_enabled(&mut self, enabled: bool) {
        if !self.config.enabled(Feature::Drafts) {
            return;
        }
        if self.drafts.enabled != Some(enabled) {
            self.drafts.enabled = Some(enabled);
            self.drafts.issue = None;
            self.drafts.timer = None;
            self.sync_drafts();
        }
    }
    fn set_drafts_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.drafts.changing = true;
        self.drafts.timer = None;
        self.request(Command::DraftPreference(enabled));
        cx.notify();
    }
    pub fn delay_drafts(&mut self, cx: &Context<Self>) {
        if !self.drafts.synced() {
            return;
        }
        self.drafts.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(750))
                .await;
            let _ = this.update(cx, |v, _| v.sync_drafts());
        }));
    }
    pub fn draft_changed(&mut self, key: &str, cx: &Context<Self>) {
        self.state.changed_draft(key);
        self.persist();
        self.delay_drafts(cx);
    }
    pub fn restore_draft_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let text = self
            .state
            .drafts
            .get(&self.slot())
            .cloned()
            .unwrap_or_default();
        if self.composer.read(cx).value() == text {
            return;
        }
        self.completion.clear();
        self.formatting = crate::composer::Formatting::default();
        self.composer.update(cx, |v, cx| {
            let end = text.len();
            v.set_value(text, w, cx);
            v.set_selected_range(end..end, cx);
        });
    }
    pub fn draft_event(&mut self, e: Event, w: &mut Window, cx: &mut Context<Self>) {
        match e {
            Event::DraftPreference(result) => {
                self.drafts.changing = false;
                match result {
                    Ok(enabled) => self.drafts_enabled(enabled),
                    Err(error) => {
                        self.drafts.issue = Some(error);
                        self.request(Command::Preferences);
                    }
                }
            }
            Event::DraftsChanged => self.delay_drafts(cx),
            Event::Drafts(result) => {
                let queued = self.drafts.sync == Sync::Queued;
                self.drafts.sync = Sync::Idle;
                if !self.drafts.synced() {
                    return;
                }
                match result {
                    Ok(reply) => {
                        self.drafts.issue = reply.issue;
                        self.state.apply_drafts(reply);
                        self.for_panes(|v| v.restore_draft_text(w, cx));
                        self.restore_draft_text(w, cx);
                        self.persist();
                    }
                    Err(e) => self.drafts.issue = Some(e),
                }
                if queued {
                    self.sync_drafts();
                }
            }
            _ => {}
        }
    }
    fn choose_version(
        &mut self,
        slot: &str,
        choice: Choice,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drafts.sync != Sync::Idle {
            return;
        }
        self.state.resolve_draft(slot, choice);
        self.for_panes(|v| v.restore_draft_text(w, cx));
        self.notice = "";
        self.restore_draft_text(w, cx);
        self.persist();
        if choice == Choice::Local {
            self.sync_drafts();
        }
        cx.notify();
    }
    fn manage_draft(&mut self, slot: &str, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let current = (slot.to_owned(), self.state.draft(slot), action);
        if self.drafts.confirmation.as_ref() == Some(&current)
            && self.state.conflict(slot).is_none()
        {
            self.drafts.confirmation = None;
            match action {
                Action::Send => {
                    let (channel, thread) = slot.split_once(':').unwrap_or((slot, ""));
                    self.resume_draft(channel.into(), thread.into(), w, cx);
                    self.submit(w, cx);
                }
                Action::Discard => {
                    self.state.discard_draft(slot);
                    self.for_panes(|v| v.restore_draft_text(w, cx));
                    self.restore_draft_text(w, cx);
                    self.persist();
                    self.sync_drafts();
                }
            }
        } else {
            self.drafts.confirmation = Some(current);
        }
        cx.notify();
    }

    pub fn show_drafts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        w.blur(cx);
        self.inbox.open = false;
        self.contacts.close();
        self.tools.feed.close();
        self.tools.menu.clear();
        self.navigation = false;
        self.drafts.open = true;
        self.schedule.open = false;
        self.drafts.confirmation = None;
        self.sync_drafts();
        cx.notify();
    }
    pub fn close_drafts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.drafts.close();
        if !cfg!(target_os = "android") {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    fn draft_slots(&self) -> impl Iterator<Item = &str> {
        self.state.draft_keys().into_iter().filter(|s| {
            self.browser
                .members
                .contains_key(s.split_once(':').map_or(*s, |(c, _)| c))
        })
    }
    pub fn drafts_button(&self, cx: &Context<Self>) -> Button {
        let count = self.draft_slots().count();
        icon("drafts", I::FilePenLine, "Drafts (Ctrl+Shift+D)")
            .small()
            .label(match count {
                0 => "Drafts".into(),
                100.. => "Drafts 99+".into(),
                _ => format!("Drafts {count}"),
            })
            .when(self.drafts.open, ButtonVariants::primary)
            .when(self.drafts.issue.is_some(), ButtonVariants::danger)
            .on_click(cx.listener(|v, e, w, cx| {
                v.tab_click(e);
                v.show_drafts(w, cx);
            }))
    }
    pub fn draft_conflict(
        &self,
        slot: &str,
        other: Option<&Draft>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let local = slot.to_owned();
        let server = slot.to_owned();
        let remote = other.map_or_else(
            || "Deleted on another device".into(),
            |d| excerpt(&d.body, !d.files.is_empty(), 190),
        );
        v_flex()
            .p_3()
            .gap_1()
            .rounded_lg()
            .border_l_2()
            .border_color(cx.theme().primary)
            .bg(cx.theme().muted)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Another device changed this draft"),
            )
            .child(div().text_sm().child(remote))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .mt_1()
                    .child(
                        Button::new(SharedString::from(format!("local-{slot}")))
                            .small()
                            .primary()
                            .disabled(self.drafts.sync != Sync::Idle)
                            .label(if self.state.draft(slot).is_some() {
                                "Keep mine"
                            } else {
                                "Keep deleted"
                            })
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.choose_version(&local, Choice::Local, w, cx);
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("remote-{slot}")))
                            .small()
                            .disabled(self.drafts.sync != Sync::Idle)
                            .label(if other.is_some() {
                                "Use server version"
                            } else {
                                "Accept deletion"
                            })
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.choose_version(&server, Choice::Server, w, cx);
                            })),
                    ),
            )
    }
}

impl Murmur {
    fn draft_title(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                icon("close-drafts", I::ArrowLeft, "Return to conversation")
                    .on_click(cx.listener(|v, _, w, cx| v.close_drafts(w, cx))),
            )
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .child("Drafts"),
            )
            .child(div().flex_1())
            .when(self.config.enabled(Feature::Scheduled), |d| {
                d.child(self.scheduled_link(cx))
            })
            .when_some(self.drafts.enabled, |d, on| {
                d.child(
                    Button::new("draft-pref")
                        .small()
                        .ghost()
                        .icon(if on { I::Cloud } else { I::CloudOff })
                        .label(if on { "Sync on" } else { "Sync off" })
                        .tooltip("Sync supported drafts with your other devices")
                        .disabled(self.drafts.changing || self.drafts.sync != Sync::Idle)
                        .on_click(cx.listener(move |v, _, _, cx| v.set_drafts_enabled(!on, cx))),
                )
                .when(on, |d| {
                    d.child(
                        icon("draft-refresh", I::RefreshCw, "Refresh drafts")
                            .small()
                            .disabled(self.drafts.sync != Sync::Idle)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sync_drafts();
                                cx.notify();
                            })),
                    )
                })
            })
    }
    fn draft_list_item(
        &self,
        slot: &str,
        draft: Option<&Draft>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (channel, root) = slot.split_once(':').unwrap_or((slot, ""));
        let title = self
            .channels
            .iter()
            .find(|r| r.id == channel)
            .map_or_else(|| "Conversation".to_owned(), |r| r.name.clone());
        let reply = !root.is_empty();
        let body = draft.map_or_else(
            || "Removed from this device".into(),
            |d| {
                if d.body.is_empty() && d.quote.is_some() {
                    "Quoted reply".into()
                } else {
                    excerpt(&d.body, !d.files.is_empty(), 270)
                }
            },
        );
        let conflict = self.state.conflict(slot);
        let timestamp = self.state.draft_time(slot);
        let id = slot.to_owned();
        let confirm = self
            .drafts
            .confirmation
            .as_ref()
            .filter(|(key, value, _)| key == slot && draft == value.as_ref())
            .map(|(_, _, action)| *action);
        let open = channel.to_owned();
        let thread = root.to_owned();
        v_flex()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .px_4()
                    .pt_3()
                    .child(
                        Icon::new(if reply { I::MessagesSquare } else { I::Hash })
                            .small()
                            .text_color(cx.theme().primary),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .when(timestamp > 0, |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(crate::timestamp(timestamp)),
                        )
                    })
                    .when(conflict.is_none(), |d| {
                        d.child(self.draft_actions(&id, confirm, draft, cx))
                    }),
            )
            .child(
                v_flex()
                    .id(SharedString::from(format!("open-draft-{slot}")))
                    .cursor_pointer()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .hover(|d| d.bg(cx.theme().muted))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.resume_draft(open.clone(), thread.clone(), w, cx);
                        cx.notify();
                    }))
                    .child(self.draft_info(slot, draft, reply, cx))
                    .child(div().child(body)),
            )
            .when_some(conflict, |d, other| {
                d.child(self.draft_conflict(slot, other, cx))
            })
    }
    fn draft_info(
        &self,
        slot: &str,
        draft: Option<&Draft>,
        reply: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .when(reply, |d| d.child("Thread reply"))
            .when_some(draft, |d, row| {
                d.when(row.priority.active(), |d| {
                    d.child(Self::priority_tag(row.priority, cx))
                })
                .when(!self.drafts.synced() || row.local_only(), |d| {
                    d.child("On this device")
                })
                .when(
                    self.drafts.synced() && !row.local_only() && self.state.draft_dirty(slot),
                    |d| d.child("Pending sync"),
                )
                .when_some(row.quote.as_deref(), |d, q| {
                    d.child(div().truncate().child(format!("Replying to {}", q.author)))
                })
                .children(
                    row.files
                        .iter()
                        .map(|f| div().truncate().child(format!("📎 {}", f.name))),
                )
            })
    }
    fn draft_actions(
        &self,
        slot: &str,
        confirm: Option<Action>,
        row: Option<&Draft>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let sending = confirm == Some(Action::Send);
        let removing = confirm == Some(Action::Discard);
        let send = slot.to_owned();
        let schedule = slot.to_owned();
        let normal = row.is_some_and(|d| {
            (!d.body.trim().is_empty() || !d.files.is_empty())
                && !d.body.starts_with('/')
                && murmur_core::reaction_expression(&d.body).is_none()
        });

        let id = slot.to_owned();
        h_flex()
            .gap_1()
            .when(confirm.is_some(), |d| {
                d.child(
                    Button::new("cancel-draft-action")
                        .small()
                        .ghost()
                        .label("Cancel")
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.drafts.confirmation = None;
                            cx.notify();
                        })),
                )
            })
            .when(
                confirm.is_none() && normal && self.config.enabled(Feature::Scheduled),
                |d| {
                    d.child(
                        icon(
                            SharedString::from(format!("schedule-{schedule}")),
                            I::Clock,
                            "Schedule draft",
                        )
                        .small()
                        .on_click(cx.listener(move |v, _, w, cx| v.schedule_new(&schedule, w, cx))),
                    )
                },
            )
            .when(!removing && normal, |d| {
                d.child(
                    icon(
                        SharedString::from(format!("send-{send}")),
                        I::SendHorizontal,
                        "Send draft",
                    )
                    .small()
                    .when(sending, |b| b.primary().label("Send now"))
                    .on_click(
                        cx.listener(move |v, _, w, cx| v.manage_draft(&send, Action::Send, w, cx)),
                    ),
                )
            })
            .when(!sending, |d| {
                d.child(
                    icon(
                        SharedString::from(format!("discard-{id}")),
                        I::Trash,
                        "Discard draft",
                    )
                    .small()
                    .when(removing, |b| b.danger().label("Discard"))
                    .on_click(
                        cx.listener(move |v, _, w, cx| v.manage_draft(&id, Action::Discard, w, cx)),
                    ),
                )
            })
    }
    pub fn drafts_view(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut keys: Vec<_> = self.draft_slots().collect();
        keys.sort_by_key(|s| std::cmp::Reverse(self.state.draft_time(s)));
        v_flex()
            .h_full()
            .flex_1()
            .min_w_0()
            .child(self.draft_title(cx))
            .when_some(self.drafts.issue, |d, error| {
                d.child(
                    div()
                        .mx_4()
                        .mt_3()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            })
            .when(keys.is_empty(), |d| {
                d.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(
                            Icon::new(I::FilePenLine)
                                .with_size(px(32.))
                                .text_color(cx.theme().primary),
                        )
                        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                            if self.drafts.sync == Sync::Idle {
                                "No drafts in this workspace"
                            } else {
                                "Checking drafts…"
                            },
                        ))
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child("Your unsent messages and replies will appear here."),
                        ),
                )
            })
            .when(!keys.is_empty(), |d| {
                d.child(
                    v_flex()
                        .flex_1()
                        .id("draft-list")
                        .overflow_y_scroll()
                        .gap_3()
                        .p_3()
                        .when(!compact, Styled::p_5)
                        .children(keys.into_iter().map(|slot| {
                            self.draft_list_item(slot, self.state.draft(slot).as_ref(), cx)
                        })),
                )
            })
    }
}
