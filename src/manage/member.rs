//! Member details sit above the current page. Looking at a profile never
//! changes the team's invitation selection or a pending conversation draft.
use super::{Murmur, Panel, Tab};
use gpui_kit::{
    Focusable, FontWeight, SharedString, Window,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{Profile, Role, manage::Member};

impl Murmur {
    pub(super) fn peek_member(
        &mut self,
        person: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self
            .manage
            .as_mut()
            .filter(|p| p.tab.directory() && p.pending.is_none() && p.confirm.is_none())
        else {
            return;
        };
        let Some(row) = form
            .people
            .rows
            .iter()
            .find(|r| person.is_none_or(|id| id == r.profile.id))
        else {
            return;
        };
        let id = row.profile.id.clone();
        form.peek = Some(id.clone());
        w.blur(cx);
        self.load_profiles([id], true);
        cx.notify();
    }
    pub(super) fn back_to_members(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.manage {
            form.peek = None;
            form.filter.read(cx).focus_handle(cx).focus(w, cx);
            cx.notify();
        }
    }
}

impl Panel {
    pub(super) fn member_name(
        &self,
        row: &Member,
        user: &Profile,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let invite = self.tab == Tab::Invite;
        let id = user.id.clone();
        let badge = if row.guest || user.role == Role::Guest {
            Some("Guest")
        } else if user.system_admin {
            Some("System admin")
        } else {
            user.role.label()
        };
        let mut labels = vec![format!("@{}", user.username)];
        if user.id == app.me {
            labels.push("You".into());
        }
        if invite {
            labels.push(
                match (row.joined, self.scope.team()) {
                    (true, true) => "Already on team",
                    (true, false) => "Already in channel",
                    (false, true) => "Not on team",
                    (false, false) => "Not in channel",
                }
                .into(),
            );
        } else if row.admin {
            labels.push(
                if self.scope.team() {
                    "Team admin"
                } else {
                    "Channel admin"
                }
                .into(),
            );
        }
        let status = user
            .status
            .active()
            .then(|| crate::status::status_label(&user.status));
        let name = user.display();
        let text = if user.active {
            badge
        } else {
            Some("Deactivated")
        };
        h_flex()
            .flex_1()
            .min_w(px(147.))
            .gap_2()
            .child(
                Button::new(SharedString::from(format!("member-photo-{id}")))
                    .ghost()
                    .with_size(px(36.))
                    .p_0()
                    .accessibility_label(format!("Open profile for @{0}", user.username))
                    .tooltip(format!("View {name}’s profile"))
                    .disabled(self.pending.is_some())
                    .child(app.avatar(&id, 34., cx))
                    .on_click(cx.listener(move |v, _, w, cx| v.peek_member(Some(&id), w, cx))),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .when_some(status, |d, s| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(s),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .flex_wrap()
                            .child(super::view::note(labels.join(" · "), cx))
                            .when_some(text, |d, role| {
                                d.child(crate::profiles::role_badge(role, cx))
                            }),
                    ),
            )
    }

    pub(super) fn peek_card(
        &self,
        id: &str,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let profile = self
            .people
            .rows
            .iter()
            .find(|r| r.profile.id == id)
            .map(|r| app.contacts.people.get(id).unwrap_or(&r.profile));
        v_flex()
            .absolute()
            .inset_0()
            .occlude()
            .bg(cx.theme().sidebar.opacity(0.9))
            .p_4()
            .items_center()
            .justify_center()
            .child(
                v_flex()
                    .id("member-card")
                    .w_full()
                    .max_w(px(544.))
                    .min_h_0()
                    .rounded_xl()
                    .bg(cx.theme().background)
                    .gap_3()
                    .p_3()
                    .overflow_y_scroll()
                    .child(
                        h_flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Profile"),
                            )
                            .child(
                                Button::new("return-members")
                                    .label("Back to list")
                                    .tooltip("Return to the list (Esc)")
                                    .on_click(cx.listener(|v, _, w, cx| v.back_to_members(w, cx))),
                            ),
                    )
                    .when_some(profile, |d, p| d.child(app.contact_info(p, cx)))
                    .when(profile.is_none(), |d| {
                        d.child("This person is no longer in the list.")
                    }),
            )
    }
}
