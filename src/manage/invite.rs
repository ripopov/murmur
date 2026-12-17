use super::{Murmur, Panel, Request, Tab};
use gpui_kit::{
    SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    prelude::*,
    px,
};
use murmur_core::{
    Command, Profile,
    manage::{Invitations, Right, SELECTION_LIMIT},
};
use std::fmt::Write as _;

pub(super) struct Pick {
    username: String,
    issue: Option<&'static str>,
}

impl Panel {
    pub(super) fn add_controls(
        &self,
        user: &Profile,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let selected = self.selection.contains_key(&user.id);
        let busy = self.pending.is_some();
        let id = user.id.clone();
        let other = id.clone();
        let name = user.username.clone();
        let single = name.clone();
        h_flex()
            .gap_2()
            .child(
                Button::new(SharedString::from(format!("choose-{id}")))
                    .small()
                    .label(if selected { "Selected" } else { "Select" })
                    .disabled(busy || (!selected && self.selection.len() >= SELECTION_LIMIT))
                    .when(selected, ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, _, cx| v.pick_person(&id, &name, cx))),
            )
            .child(
                Button::new(SharedString::from(format!("invite-{other}")))
                    .small()
                    .primary()
                    .disabled(busy || !self.selection.is_empty())
                    .label("Add")
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.pick_person(&other, &single, cx);
                        v.invite_selected(cx);
                    })),
            )
    }
    pub(super) fn review_selection(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.pending.is_some();
        let label = if self.selection.values().any(|r| r.issue.is_some()) {
            "Retry"
        } else {
            "Add"
        };
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .id("selected-people")
                    .max_h(px(100.))
                    .flex_wrap()
                    .overflow_y_scroll()
                    .gap_1()
                    .children(self.selection.iter().enumerate().map(|(i, (key, pick))| {
                        let id = key.clone();
                        Button::new(("unselect", i))
                            .small()
                            .icon(I::X)
                            .disabled(busy)
                            .label(format!("@{}", pick.username))
                            .tooltip(pick.issue.unwrap_or("Remove from selection"))
                            .on_click(cx.listener(move |v, _, _, cx| v.pick_person(&id, "", cx)))
                    })),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("clear-selection")
                            .small()
                            .ghost()
                            .label("Clear")
                            .disabled(busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                if let Some(f) = &mut v.manage {
                                    f.selection.clear();
                                    f.message.clear();
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("invite-selected")
                            .primary()
                            .label(format!("{label} selected ({})", self.selection.len()))
                            .disabled(busy)
                            .tooltip("Submit selected invitations (Ctrl+Enter)")
                            .on_click(cx.listener(|v, _, _, cx| v.invite_selected(cx))),
                    ),
            )
    }
}

impl Murmur {
    fn pick_person(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_mut() else {
            return;
        };
        if form.tab != Tab::Invite || form.pending.is_some() {
            return;
        }
        if form.selection.remove(id).is_none()
            && !name.is_empty()
            && form.selection.len() < SELECTION_LIMIT
        {
            form.selection.insert(
                id.to_owned(),
                Pick {
                    username: name.to_owned(),
                    issue: None,
                },
            );
        }
        form.message.clear();
        cx.notify();
    }
    pub(super) fn invite_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = self.manage.as_ref()
            && form.tab == Tab::Invite
            && form.pending.is_none()
            && !form.selection.is_empty()
            && form.info.as_deref().is_some_and(|i| i.allows(Right::Add))
        {
            self.manage_send(Request::Add(form.selection.keys().cloned().collect()), cx);
        }
    }
    pub(super) fn invited(&mut self, outcome: &Invitations, cx: &mut Context<Self>) {
        let Some(f) = &mut self.manage else {
            return;
        };
        f.selection.retain(|id, pick| {
            pick.issue = outcome.failed.get(id).copied();
            pick.issue.is_some()
        });
        if let Some(count) = f.info.as_deref_mut().and_then(|i| i.count.as_mut()) {
            *count = count.saturating_add(outcome.added);
        }
        if !f.scope.team() && !self.channel.is_empty() {
            self.request(Command::MemberCount(self.channel.clone()));
        }
        self.manage_page(0, cx);
        if let Some(f) = &mut self.manage {
            f.message = format!(
                "{} added  ·  {} already members",
                outcome.added, outcome.existing
            );
            if let Some(reason) = outcome.failed.values().next() {
                let _ = write!(f.message, "  ·  {} pending. {reason}", outcome.failed.len());
            }
        }
        cx.notify();
    }
}
