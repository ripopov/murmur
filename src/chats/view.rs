use super::{Entry, Intent, Murmur, Picker, Target};
use crate::{profiles::role_badge, status::status_label, theme::icon};
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        v_flex,
    },
    div,
    prelude::*,
    px, uniform_list,
};
use murmur_core::discover::chats::MAX;
use std::ops::Range;

impl Picker {
    fn header(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let team = app
            .teams
            .iter()
            .find(|t| t.id == self.team)
            .map_or_else(String::new, |t| t.name.clone());
        let title = if self.inspected.is_some() {
            "Profile"
        } else if compact {
            "New chat"
        } else {
            "Direct & group messages"
        };
        h_flex()
            .flex_shrink_0()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                icon("close-chats", I::ArrowLeft, "Go back (Esc)")
                    .disabled(self.pending.is_some())
                    .on_click(cx.listener(|v, _, w, cx| v.close_chats(w, cx))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_lg()
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(team),
                    ),
            )
            .when(self.inspected.is_none(), |d| {
                d.child(
                    h_flex().gap_1().children(
                        [(false, "Chats"), (true, "People")]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (all, label))| {
                                Button::new(("chat-mode", i))
                                    .small()
                                    .ghost()
                                    .label(label)
                                    .when(all == self.catalog.everyone(), ButtonVariants::primary)
                                    .disabled(self.pending.is_some())
                                    .tooltip(if all {
                                        "Browse people (Alt+2)"
                                    } else {
                                        "Recent chats (Alt+1)"
                                    })
                                    .on_click(
                                        cx.listener(move |v, _, w, cx| v.chat_mode(all, w, cx)),
                                    )
                            }),
                    ),
                )
            })
    }
    fn chips(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let ids = self.catalog.participants();
        let busy = self.pending.is_some();
        let muted = cx.theme().muted_foreground;
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .pt_3()
            .child(
                Input::new(&self.search)
                    .cleanable(true)
                    .disabled(busy)
                    .prefix(Icon::new(I::Search).small())
                    .aria_label("Search people and conversations (Ctrl+F)"),
            )
            .child(
                h_flex()
                    .gap_2()
                    .text_sm()
                    .text_color(muted)
                    .child(div().font_weight(FontWeight::MEDIUM).child("Participants"))
                    .when(ids.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .child("Add people with Enter or a double click"),
                        )
                    })
                    .when(!ids.is_empty(), |d| {
                        d.child(
                            div()
                                .flex_1()
                                .when(ids.len() > MAX, |d| d.text_color(cx.theme().danger))
                                .child(format!("{} / {MAX}", ids.len())),
                        )
                        .child(
                            Button::new("clear-participants")
                                .small()
                                .ghost()
                                .label("Clear")
                                .disabled(busy)
                                .on_click(cx.listener(|v, _, w, cx| v.chat_remove(None, w, cx))),
                        )
                    }),
            )
            .when(!ids.is_empty(), |d| {
                d.child(
                    h_flex()
                        .id("chat-chips")
                        .flex_wrap()
                        .gap_1()
                        .max_h(px(100.))
                        .overflow_y_scroll()
                        .children(ids.iter().enumerate().map(|(i, id)| {
                            let username = app.contacts.people.username(id);
                            let label = format!("@{username}");
                            let user = id.clone();
                            h_flex()
                                .rounded_lg()
                                .gap_1()
                                .pl_2()
                                .max_w(px(192.))
                                .bg(cx.theme().muted)
                                .child(div().min_w_0().truncate().text_sm().child(label.clone()))
                                .child(
                                    icon(("remove-person", i), I::X, "Remove participant")
                                        .small()
                                        .disabled(busy)
                                        .accessibility_label(format!("Remove {label}"))
                                        .on_click(cx.listener(move |v, _, w, cx| {
                                            v.chat_remove(Some(&user), w, cx);
                                        })),
                                )
                        })),
                )
            })
    }
    fn identity(
        &self,
        i: usize,
        r: &Entry,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> (gpui_kit::AnyElement, String, bool) {
        match &r.target {
            Target::Person(id) => {
                let user = id.clone();
                let mut text = format!("@{}", r.username);
                if r.room.is_some() {
                    text.push_str("  ·  Direct message");
                }
                if let Some(p) = app.contacts.people.get(id).filter(|p| p.status.active()) {
                    text.push_str("  ·  ");
                    text.push_str(&status_label(&p.status));
                }
                (
                    div()
                        .id(("chat-person", i))
                        .cursor_pointer()
                        .child(app.avatar(id, 38., cx))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            cx.stop_propagation();
                            v.inspect_chat_person(user.clone(), w, cx);
                        }))
                        .into_any_element(),
                    text,
                    self.catalog.participants().contains(id),
                )
            }
            Target::Group(id) => {
                let (details, added) = self.catalog.group(id).map_or_else(
                    || ("Group message".into(), false),
                    |members| {
                        let selected = self.catalog.participants();
                        let n = members.iter().filter(|id| !selected.contains(id)).count();
                        let detail = match (selected.is_empty(), n) {
                            (true, _) => format!("Group message  ·  {} people", members.len() + 1),
                            (false, 0) => "Group message  ·  Exact match".into(),
                            (false, 1) => "Group message  ·  Includes 1 more person".into(),
                            (false, _) => format!("Group message  ·  Includes {n} more people"),
                        };
                        (detail, n == 0)
                    },
                );
                (
                    h_flex()
                        .size(px(38.))
                        .rounded_full()
                        .justify_center()
                        .bg(cx.theme().muted)
                        .child(Icon::new(I::Users).text_color(cx.theme().primary))
                        .into_any_element(),
                    details,
                    added,
                )
            }
        }
    }
    fn row(
        &self,
        i: usize,
        r: &Entry,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let selected = self.cursor == i;
        let (avatar, details, added) = self.identity(i, r, app, cx);
        let role = if r.active {
            r.role.label()
        } else {
            Some("Deactivated")
        };
        let target = r.target.clone();
        let action = target.clone();
        let disabled = self.pending.is_some()
            || self.catalog.expanding()
            || self.catalog.participants().len() > MAX
            || !r.active;
        let label = if added {
            "Added"
        } else if matches!(r.target, Target::Group(_)) {
            "Add all"
        } else {
            "Add"
        };
        h_flex()
            .id(("chat-row", i))
            .w_full()
            .h(px(66.))
            .rounded_lg()
            .gap_3()
            .px_3()
            .when(selected, |d| d.bg(cx.theme().sidebar_accent))
            .hover(|d| d.bg(cx.theme().accent))
            .cursor_pointer()
            .child(avatar)
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(r.label.clone()),
                            )
                            .when_some(role, |d, label| d.child(role_badge(label, cx))),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(details),
                    ),
            )
            .child(
                Button::new(("chat-add", i))
                    .small()
                    .label(label)
                    .accessibility_label(format!("{label} {}", r.label))
                    .disabled(disabled || added)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        cx.stop_propagation();
                        v.chat_select(&action, true, w, cx);
                    })),
            )
            .on_click(cx.listener(move |v, e: &gpui_kit::ClickEvent, w, cx| {
                v.chat_select(&target, e.click_count() > 1, w, cx);
            }))
    }

    fn list(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let count = self.rows.len();
        let key = self.search.entity_id();
        let fetch = self
            .catalog
            .people()
            .is_some_and(murmur_core::discover::Pages::more)
            && !self.catalog.loading()
            && self.catalog.failure().is_none()
            && self.timer.is_none()
            && self.pending.is_none();
        let empty = if self.catalog.loading() || self.timer.is_some() {
            "Looking for people and conversations…"
        } else if self.catalog.failure().is_some() {
            "Some results couldn’t load"
        } else if !self.catalog.participants().is_empty() {
            "No matching chats. Start one with the people above."
        } else if !self.catalog.everyone() && self.search.read(cx).value().is_empty() {
            "Search for a teammate or browse People to start a chat."
        } else {
            "No matches. Try another name."
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .p_3()
            .when(count == 0, |d| {
                d.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .text_color(cx.theme().muted_foreground)
                        .child(Icon::new(I::MessagesSquare).with_size(px(34.)))
                        .child(empty),
                )
            })
            .when(count != 0, |d| {
                d.child(
                    uniform_list(
                        "chat-directory",
                        count,
                        cx.processor(move |v, range: Range<usize>, _, cx| {
                            if v.chat_picker
                                .as_ref()
                                .is_none_or(|p| p.search.entity_id() != key)
                            {
                                return vec![];
                            }
                            v.chat_visible_profiles(range.clone());
                            if fetch && range.end.saturating_add(5) >= count {
                                v.chat_demand(true, cx);
                            }
                            range
                                .filter_map(|i| {
                                    let p = v.chat_picker.as_ref()?;
                                    Some(p.row(i, p.rows.get(i)?, v, cx))
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .size_full(),
                )
            })
    }
    fn footer(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let intent = self.intent();
        let submitting = self.pending.is_some();
        let enabled = matches!(intent, Intent::Open(_) | Intent::Create(_));
        let label = if submitting {
            "Opening…"
        } else if matches!(intent, Intent::Open(_)) {
            "Open chat"
        } else if compact {
            "New chat"
        } else {
            "New conversation"
        };
        let failure = self.catalog.failure();
        let note = if intent == Intent::TooMany {
            Some("Choose up to seven other people.")
        } else {
            self.issue.or(failure)
        };
        let status = if self.catalog.loading() || self.timer.is_some() {
            "Looking up people…".into()
        } else {
            format!("{} shown", self.rows.len())
        };
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .when_some(note, |d, s| {
                d.child(div().text_sm().text_color(cx.theme().danger).child(s))
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(status),
                            )
                            .when(failure.is_some(), |d| {
                                d.child(
                                    Button::new("retry-people")
                                        .small()
                                        .label("Retry")
                                        .tooltip("Retry failed reads (Ctrl+R)")
                                        .disabled(submitting)
                                        .on_click(cx.listener(|v, _, _, cx| v.chat_retry(cx))),
                                )
                            })
                            .when(failure.is_none() && self.catalog.more(), |d| {
                                d.child(
                                    Button::new("more-people")
                                        .small()
                                        .label("Load more")
                                        .disabled(self.catalog.loading() || submitting)
                                        .on_click(
                                            cx.listener(|v, _, _, cx| v.chat_demand(true, cx)),
                                        ),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .when(!compact, |d| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Ctrl+Enter"),
                                )
                            })
                            .child(
                                Button::new("open-chat")
                                    .icon(I::MessageCircle)
                                    .label(label)
                                    .primary()
                                    .disabled(!enabled)
                                    .tooltip("Open the conversation (Ctrl+Enter)")
                                    .on_click(cx.listener(|v, _, w, cx| v.chat_submit(w, cx))),
                            ),
                    ),
            )
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, gpui_kit::Styled::p_4)
            .child(
                v_flex()
                    .size_full()
                    .max_w(px(if self.inspected.is_some() { 540. } else { 760. }))
                    .max_h(px(770.))
                    .rounded_xl()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(self.header(app, compact, cx))
                    .map(|d| {
                        if let Some(user) = &self.inspected {
                            let id = user.clone();
                            d.child(
                                v_flex()
                                    .id("chat-person-card")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .p_4()
                                    .gap_3()
                                    .when_some(app.contacts.people.get(user), |d, p| {
                                        d.child(app.contact_info(p, cx))
                                    })
                                    .when(app.contacts.people.loading(user), |d| {
                                        d.child("Looking up profile…")
                                    })
                                    .when(!app.contacts.people.known(user), |d| {
                                        d.child("Profile unavailable").child(
                                            Button::new("chat-refresh-profile")
                                                .label("Retry")
                                                .on_click(cx.listener(move |v, _, _, _| {
                                                    v.load_profiles([id.clone()], true);
                                                })),
                                        )
                                    }),
                            )
                        } else {
                            d.child(self.chips(app, cx))
                                .child(self.list(cx))
                                .child(self.footer(compact, cx))
                        }
                    }),
            )
    }
}

impl Murmur {
    fn chat_visible_profiles(&mut self, range: Range<usize>) {
        let Some(p) = &mut self.chat_picker else {
            return;
        };
        let users = range
            .filter_map(|i| {
                let Target::Person(id) = &p.rows.get(i)?.target else {
                    return None;
                };
                p.touched.insert(id.clone()).then(|| id.clone())
            })
            .collect::<Vec<_>>();
        if !users.is_empty() {
            self.load_profiles(users, false);
        }
    }
}
