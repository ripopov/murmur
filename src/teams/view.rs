use super::{Murmur, Picker, Request, Tab, Team, teams};
use crate::theme::icon;
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        avatar::Avatar,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        v_flex,
    },
    div,
    prelude::*,
    px,
};

fn title(label: &'static str) -> impl IntoElement {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}
fn note<T: Into<String>>(s: T, cx: &Context<Murmur>) -> impl IntoElement + use<T> {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
}
impl Picker {
    fn team_row(
        i: usize,
        t: &Team,
        app: &Murmur,
        busy: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let team = t.item.clone();
        let member = app.teams.iter().any(|r| r.id == team.id);
        h_flex()
            .gap_3()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Avatar::new()
                    .name(team.name.clone())
                    .with_size(px(34.))
                    .when_some(app.team_image(&team.id, t.icon_version, cx), |d, pic| {
                        d.src(pic)
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(team.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(if t.description.is_empty() {
                                format!("/{}", team.slug)
                            } else {
                                t.description.clone()
                            }),
                    ),
            )
            .child(
                Button::new(("join-team", i))
                    .label(if member { "Open" } else { "Join" })
                    .disabled(busy)
                    .when(!member, ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if member {
                            v.close_picker(w, cx);
                            if team.id != v.team {
                                v.navigate(&team, true, w, cx);
                            }
                        } else {
                            v.enroll(Request::Join(team.id.clone()), cx);
                        }
                    })),
            )
    }
    fn matches(&self, app: &Murmur) -> Vec<Team> {
        let term = self.term.to_lowercase();
        let own = app
            .teams
            .iter()
            .filter(|t| {
                self.page == 0 && (t.name.to_lowercase().contains(&term) || t.slug.contains(&term))
            })
            .map(|t| Team {
                item: t.clone(),
                icon_version: app.team_icons.version(&t.id),
                description: format!("Your team  ·  /{}", t.slug),
            });
        let public = self
            .rows
            .iter()
            .filter(|t| !app.teams.iter().any(|r| r.id == t.item.id));
        own.chain(public.cloned()).collect()
    }
    fn directory(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let page = self.page;
        let busy = self.pending.is_some();
        let rows = self.matches(app);
        let dirty = self.filter.read(cx).value().trim() != self.term;
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Input::new(&self.filter)
                            .cleanable(true)
                            .disabled(self.writing)
                            .aria_label("Search teams")
                            .prefix(Icon::new(I::Search).small()),
                    )
                    .child(
                        Button::new("browse-teams")
                            .label("Search")
                            .disabled(self.writing)
                            .on_click(cx.listener(|v, _, _, cx| v.browse_teams(0, cx))),
                    ),
            )
            .when(dirty, |d| d.child(note("Press Enter to search.", cx)))
            .when(!dirty, |d| {
                d.children(
                    rows.iter()
                        .enumerate()
                        .map(|(i, t)| Self::team_row(i, t, app, busy, cx)),
                )
                .when(!busy && rows.is_empty() && self.issue.is_none(), |d| {
                    d.child(note(
                        "No open teams on this page. Try another search or use an invitation.",
                        cx,
                    ))
                })
                .when(self.more || page != 0, |d| {
                    d.child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("back-page")
                                    .small()
                                    .label("Previous")
                                    .disabled(busy || page == 0)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.browse_teams(page.saturating_sub(1), cx);
                                    })),
                            )
                            .child(note(format!("Page {}", page.saturating_add(1)), cx))
                            .child(
                                Button::new("next-page")
                                    .small()
                                    .label("Next")
                                    .disabled(busy || !self.more)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.browse_teams(page.saturating_add(1), cx);
                                    })),
                            ),
                    )
                })
            })
    }
    fn invitation(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex().gap_3()
            .child(title("Join with an invitation"))
            .child(note("Paste the link from a teammate or your invitation email. The link stays in this account.",cx))
            .child(Input::new(&self.invite).disabled(self.writing).cleanable(true)
                .aria_label("Invitation link or ID"))
            .when_some(self.offer.as_ref(),|d,offer|{
                d.child(v_flex().p_3().gap_2().rounded_lg().bg(cx.theme().muted).map(|d|{
                    if let Some(t)=&offer.team{
                        d.child(div().font_weight(FontWeight::SEMIBOLD).child(t.item.name.clone()))
                            .child(note(format!("/{}",t.item.slug),cx))
                            .when(!t.description.is_empty(),|d|d.child(t.description.clone()))
                    }else{
                        d.child(title("Email invitation"))
                            .child(note("This link does not provide a team preview. Check the original email and the account above before accepting.",cx))
                    }
                }))
            })
            .child(h_flex().child(Button::new("check-invite").primary()
                .label(if self.offer.is_some(){"Accept invitation"}else{"Review invitation"})
                .disabled(self.pending.is_some() || self.invite.read(cx).value().trim().is_empty())
                .on_click(cx.listener(|v,_,_,cx|v.team_action(cx)))))
    }
    fn create(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let slug = self.address(cx);
        let display = self.name.read(cx).value();
        let invalid = teams::validate(&display, &slug).err();
        v_flex()
            .gap_2()
            .child(title("Team name"))
            .child(
                Input::new(&self.name)
                    .disabled(self.writing)
                    .aria_label("Team name"),
            )
            .child(title("Team address"))
            .child(
                Input::new(&self.slug)
                    .disabled(self.writing)
                    .aria_label("Team address"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().link)
                    .child(format!("{}/{slug}", app.host)),
            )
            .when(!display.is_empty() || !slug.is_empty(), |d| {
                d.when_some(invalid, |d, e| d.child(note(e, cx)))
            })
            .child(
                h_flex().gap_2().mt_2().flex_wrap().children(
                    [(false, "Invite only"), (true, "Open to join")]
                        .into_iter()
                        .map(|(open, label)| {
                            Button::new(label)
                                .small()
                                .label(label)
                                .disabled(self.writing)
                                .when(self.open == open, ButtonVariants::primary)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if let Some(form) = &mut v.team_picker {
                                        form.open = open;
                                    }
                                    cx.notify();
                                }))
                        }),
                ),
            )
            .child(note(
                if self.open {
                    "Anyone with an account on this server can find and join this team."
                } else {
                    "Only people you invite can join this team."
                },
                cx,
            ))
            .child(
                h_flex().mt_3().child(
                    Button::new("create-team")
                        .primary()
                        .label("Create team")
                        .disabled(self.writing || invalid.is_some())
                        .tooltip("Create team (Ctrl+S)")
                        .on_click(cx.listener(|v, _, _, cx| v.team_action(cx))),
                ),
            )
    }
    fn heading(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let account = app.contacts.people.get(&app.me).map_or_else(
            || app.host.clone(),
            |p| format!("@{}  ·  {}", p.username, app.host),
        );
        let tabs = [
            (Tab::Browse, I::Search, "Find a team"),
            (Tab::Invite, I::Link, "Invitation"),
            (Tab::Create, I::Plus, "Create"),
        ];
        v_flex()
            .p_4()
            .gap_3()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_xl().font_weight(FontWeight::BOLD).child(
                                if app.teams.is_empty() {
                                    "Join your first team"
                                } else {
                                    "Teams"
                                },
                            ))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(account),
                            ),
                    )
                    .child(
                        icon("close-teams", I::X, "Close (Esc)")
                            .disabled(self.writing)
                            .on_click(cx.listener(|v, _, w, cx| v.close_picker(w, cx))),
                    ),
            )
            .child(h_flex().flex_wrap().gap_1().children(tabs.into_iter().map(
                |(tab, i, label)| {
                    Button::new(label)
                        .small()
                        .ghost()
                        .icon(i)
                        .label(label)
                        .disabled(self.writing)
                        .when(self.tab == tab, ButtonVariants::primary)
                        .on_click(cx.listener(move |v, _, w, cx| v.team_tab(tab, w, cx)))
                },
            )))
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
            .bg(cx.theme().sidebar)
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .max_w(px(680.))
                    .max_h_full()
                    .w_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(self.heading(app, cx))
                    .child(
                        v_flex()
                            .id("browse-team-list")
                            .overflow_y_scroll()
                            .min_h_0()
                            .p_4()
                            .gap_3()
                            .map(|d| match self.tab {
                                Tab::Browse => d.child(self.directory(app, cx)),
                                Tab::Invite => d.child(self.invitation(cx)),
                                Tab::Create => d.child(self.create(app, cx)),
                            })
                            .when_some(self.issue, |d, e| {
                                d.child(div().text_sm().text_color(cx.theme().primary).child(e))
                            })
                            .when(self.pending.is_some(), |d| {
                                d.child(note(
                                    if self.writing {
                                        "Saving…"
                                    } else {
                                        "Loading…"
                                    },
                                    cx,
                                ))
                            }),
                    ),
            )
    }
}
