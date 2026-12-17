use super::{Murmur, Panel, Request, Tab};
use crate::{groups::identity, theme::icon};
use gpui_kit::{
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::manage::{Candidates, Right, Target};

impl Murmur {
    fn candidate_page(&mut self, group: &str, page: u32, cx: &mut Context<Self>) {
        let Some(f) = self
            .manage
            .as_ref()
            .filter(|f| f.tab == Tab::Invite && f.pending.is_none())
        else {
            return;
        };
        let Some(info) = f.info.as_deref().filter(|i| i.allows(Right::Add)) else {
            return;
        };
        self.manage_send(
            Request::Roster {
                group: group.into(),
                team: info.team_id.clone(),
                page,
            },
            cx,
        );
    }
    fn select_group(&mut self, group: &str, cx: &mut Context<Self>) {
        let Some(f) = self
            .manage
            .as_mut()
            .filter(|f| f.tab == Tab::Invite && f.pending.is_none())
        else {
            return;
        };
        if let Some(roster) = f
            .people
            .groups
            .iter()
            .find(|row| row.group.id == group)
            .and_then(|row| row.roster.as_ref())
        {
            f.selection.include(roster);
            f.message = "Review the selected people before sending invitations.".into();
            cx.notify();
        }
    }
}

impl Panel {
    fn choose_group(
        &self,
        id: String,
        i: usize,
        roster: &Candidates,
        cx: &Context<Murmur>,
    ) -> Button {
        let mut names: Vec<_> = roster
            .users
            .values()
            .map(|name| format!("@{name}"))
            .collect();
        names.sort();
        let count = roster
            .users
            .keys()
            .filter(|id| !self.selection.people().contains_key(*id))
            .count();
        let text = match count {
            0 if names.is_empty() => "None to add".to_owned(),
            0 => "Selected".to_owned(),
            1 => "Add 1 person".to_owned(),
            n => format!("Add {n} people"),
        };
        Button::new(("choose-group", i))
            .small()
            .label(text)
            .disabled(self.pending.is_some() || count == 0)
            .when(count != 0, ButtonVariants::primary)
            .when(!names.is_empty(), |b| b.tooltip(names.join(", ")))
            .on_click(cx.listener(move |v, _, _, cx| v.select_group(&id, cx)))
    }
    pub(super) fn invite_target(
        &self,
        i: usize,
        target: &Target,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let id = target.group.id.clone();
        let busy = self.pending.is_some();
        let button = target.roster.as_ref().map_or_else(
            || {
                let key = id.clone();
                Button::new(("review-group", i))
                    .small()
                    .label("Review members")
                    .disabled(busy)
                    .on_click(cx.listener(move |v, _, _, cx| v.candidate_page(&key, 0, cx)))
            },
            |r| self.choose_group(id.clone(), i, r, cx),
        );
        v_flex()
            .p_3()
            .gap_2()
            .rounded_lg()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .gap_2()
                    .child(identity(&target.group, cx))
                    .child(button),
            )
            .when_some(target.roster.as_ref(), |d, r| {
                let mut notes = vec![];
                if r.existing > 0 {
                    notes.push(format!("{} already here", r.existing));
                }
                if r.outside > 0 {
                    notes.push(format!("{} outside the team", r.outside));
                }
                let prev = id.clone();
                let page = r.page;
                d.when(!notes.is_empty(), |d| {
                    d.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(notes.join("  ·  ")),
                    )
                })
                .when(page != 0 || r.more, |d| {
                    d.child(
                        h_flex()
                            .gap_1()
                            .child(
                                icon(("prev-invite-group", i), I::ChevronLeft, "Previous members")
                                    .small()
                                    .disabled(busy || page == 0)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.candidate_page(&prev, page.saturating_sub(1), cx);
                                    })),
                            )
                            .child(div().text_sm().child(format!(
                                "Page {}  ·  Select each page to include more people",
                                page.saturating_add(1)
                            )))
                            .child(
                                icon(("next-invite-group", i), I::ChevronRight, "Next members")
                                    .small()
                                    .disabled(busy || !r.more)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.candidate_page(&id, page.saturating_add(1), cx);
                                    })),
                            ),
                    )
                })
            })
    }
}
