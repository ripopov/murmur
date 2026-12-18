use super::{Confirm, Info, Panel, Request, Scope, Tab};
use crate::{Murmur, theme::icon};
use gpui_kit::{
    ElementId, FontWeight,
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
use murmur_core::manage::{Access, Member, Right};

impl Murmur {
    pub fn members_button(&self, cx: &Context<Self>) -> Button {
        icon("channel-members", I::Users, "Channel members")
            .small()
            .when_some(self.signals.members, |b, n| b.label(n.to_string()))
            .on_click(cx.listener(|v, _, w, cx| v.manage_channel(Tab::Members, w, cx)))
    }
}
pub(super) fn section(name: &'static str) -> impl IntoElement {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(name)
}
pub(super) fn note<T: Into<String>>(message: T, cx: &Context<Murmur>) -> impl IntoElement + use<T> {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(message.into())
}
fn confirm_button(id: impl Into<ElementId>, action: Confirm, cx: &Context<Murmur>) -> Button {
    Button::new(id)
        .small()
        .label(action.label)
        .on_click(cx.listener(move |v, _, w, cx| {
            if let Some(panel) = &mut v.manage {
                panel.confirm = Some(action.clone());
                w.blur(cx);
                cx.notify();
            }
        }))
}
impl Panel {
    fn title(&self) -> String {
        self.info.as_ref().map_or_else(
            || {
                if self.scope.team() {
                    "Team settings".into()
                } else {
                    "Conversation details".into()
                }
            },
            |info| {
                if info.fields.display.is_empty() {
                    match info.kind.as_str() {
                        "G" => "Group message".into(),
                        "D" => "Direct message".into(),
                        _ => info.fields.slug.clone(),
                    }
                } else {
                    info.fields.display.clone()
                }
            },
        )
    }
    fn tabs(&self, info: &Info, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let team = self.scope.team();
        let invite = info.allows(Right::Add);
        let members = info
            .count
            .map_or_else(|| "Members".into(), |n| format!("Members · {n}"));
        let tabs = [
            (Tab::Details, "Details".into(), true),
            (Tab::Members, members, info.access != Access::Outside),
            (Tab::Invite, "Add people".into(), invite),
            (Tab::Archives, "Archived channels".into(), team),
            (
                Tab::Email,
                "Email invitations".into(),
                Self::mail_visible(info, app),
            ),
        ];
        h_flex().flex_wrap().gap_1().children(
            tabs.into_iter()
                .enumerate()
                .filter(|(_, (_, _, show))| *show)
                .map(|(i, (tab, label, _))| {
                    Button::new(("tab", i))
                        .small()
                        .ghost()
                        .label(label)
                        .when(self.tab == tab, ButtonVariants::primary)
                        .disabled(self.writing())
                        .on_click(cx.listener(move |v, _, w, cx| v.manage_tab(tab, w, cx)))
                }),
        )
    }
    fn editor(&self, info: &Info, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let team = self.scope.team();
        let busy = self.pending.is_some();
        let group = info.kind == "G";
        v_flex().gap_2()
            .when(group,|d|d.child(section("Convert this group to a private channel"))
                .child(note("Existing messages and members will move into the selected team.",cx)))
            .child(section("Display name"))
            .child(Input::new(&self.name).disabled(busy).aria_label("Display name"))
            .when(!team,|d|d.child(section("Channel address"))
                .child(Input::new(&self.slug).disabled(busy).aria_label("Channel address")))
            .when(!team && !group,|d|d.child(h_flex().justify_between()
                .child(section("Header"))
                .child(Button::new("preview").small().ghost()
                    .label(if self.preview{"Edit header"}else{"Preview Markdown"})
                    .on_click(cx.listener(|v,_,_,cx|{
                        if let Some(f)=&mut v.manage{f.preview= !f.preview;}
                        cx.notify();
                    }))))
                .when(self.preview,|d|d.child(div().p_3().rounded_lg().bg(cx.theme().muted)
                    .child(app.markdown("preview-header",&self.header.read(cx).value(),cx))))
                .when(!self.preview,|d|d.child(Textarea::new(&self.header).disabled(busy).aria_label("Header"))))
            .when(!group,|d|d.child(section(if team{"Description"}else{"Purpose"}))
                .child(Textarea::new(&self.purpose).disabled(busy).aria_label("Description")))
            .when(team,|d|d.child(h_flex().flex_wrap().gap_2()
                .child(Button::new("visibility").small().disabled(busy)
                    .when(self.discoverable,ButtonVariants::primary)
                    .label(if self.discoverable{"Open to join"}else{"Invite only"})
                    .on_click(cx.listener(|v,_,_,cx|{
                        if let Some(f)=&mut v.manage{f.discoverable= !f.discoverable;}
                        cx.notify();
                    })))
                .child(note("Control whether other users can find and join this team.",cx))))
            .child(h_flex().gap_2().mt_2()
                .when(!group,|d|d.child(Button::new("save").primary()
                    .disabled(busy).label("Save changes").tooltip("Save changes (Ctrl+S)")
                    .on_click(cx.listener(|v,_,_,cx|v.manage_save(cx)))))
                .when(group,|d|{
                    let fields=self.fields(cx);
                    let title=app.teams.iter().find(|t|t.id==app.team).map_or("the current team",|t|&t.name);
                    d.child(confirm_button("convert",Confirm{
                        title:format!("Move into {title}?"),
                        message:format!("Everyone in the group will become a member of {}. This cannot be undone.",fields.display),
                        label:"Convert to private channel",
                        request:Request::Convert{team:app.team.clone(),display:fields.display,slug:fields.slug}
                    },cx).primary().disabled(busy))
                })
                .child(Button::new("reload").ghost().disabled(busy).label("Reload").tooltip("Discard edits and reload (F5)")
                    .on_click(cx.listener(|v,_,_,cx|v.manage_send(Request::Inspect,cx)))))
    }
    fn details(&self, info: &Info, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let editable = info.allows(Right::Edit)
            || info.kind == "G"
                && !info.archived
                && matches!(info.access, Access::Member | Access::Admin);
        let kind = match info.kind.as_str() {
            "O" => "Public channel",
            "P" => "Private channel",
            "G" => "Group message",
            "D" => "Direct message",
            _ => "Team",
        };
        let about = if info.archived {
            format!("{kind} · Archived")
        } else if self.scope.team() {
            format!("{kind} · /{}", info.fields.slug)
        } else {
            kind.to_owned()
        };
        v_flex()
            .gap_3()
            .child(note(about, cx))
            .when(info.archived && info.channel(), |d| {
                let id = self.scope.id().to_owned();
                d.child(
                    Button::new("archive-history")
                        .icon(I::Archive)
                        .primary()
                        .label("Read history")
                        .tooltip("Read archived history (Ctrl+H)")
                        .disabled(self.pending.is_some())
                        .on_click(cx.listener(move |v, _, w, cx| v.read_archive(&id, w, cx))),
                )
            })
            .when(!info.permissions_loaded(), |d| {
                d.child(note(
                    "Permissions unavailable. Reload to check your access.",
                    cx,
                ))
            })
            .when(editable, |d| d.child(self.editor(info, app, cx)))
            .when(!editable, |d| {
                d.when(!info.fields.header.is_empty(), |d| {
                    d.child(section("Header")).child(app.markdown(
                        "header",
                        &info.fields.header,
                        cx,
                    ))
                })
                .when(!info.fields.purpose.is_empty(), |d| {
                    d.child(section("About")).child(info.fields.purpose.clone())
                })
            })
            .when(self.scope.team(), |d| {
                d.child(self.icon_section(info, app, cx))
            })
            .when(info.allows(Right::Share), |d| {
                d.child(self.share(info, app, cx))
            })
            .when(info.grouped, |d| {
                d.child(note("Membership is managed by your organization.", cx))
            })
            .when(self.scope.team() || info.channel(), |d| {
                d.child(self.actions(info, cx))
            })
    }
    fn share(&self, info: &Info, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let url = murmur_core::teams::invite_link(&app.host, &info.invite);
        let busy = self.pending.is_some();
        h_flex().flex_wrap().gap_2().when_some(url, |d, link| {
            d.child(
                Button::new("share-link")
                    .small()
                    .icon(I::Link)
                    .label("Copy invite link")
                    .disabled(busy)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(link.clone()));
                        if let Some(f) = &mut v.manage {
                            f.message = "Team invitation link copied".into();
                        }
                        cx.notify();
                    })),
            )
            .when(info.allows(Right::ResetInvite), |d| {
                d.child(
                    confirm_button(
                        "replace-link",
                        Confirm {
                            title: format!("Replace the link for {}?", self.title()),
                            message:
                                "Anyone with the current link will need a new invitation to join."
                                    .into(),
                            label: "Replace invite link",
                            request: Request::ResetInvite,
                        },
                        cx,
                    )
                    .disabled(busy),
                )
            })
        })
    }
    pub(super) fn archive_change(&self) -> Option<Confirm> {
        let change = self.info.as_ref()?.archive_membership.as_ref()?;
        let title = self.title();
        let (heading, explain, label) = if change.joining() {
            (
                format!("Join {title}?"),
                "You will become a member of this archived channel. Messages will stay read-only.",
                "Join channel",
            )
        } else {
            (
                format!("Leave {title}?"),
                if change.private() {
                    "You will lose access to this private archive. You will need an invitation to return."
                } else {
                    "You can still read this public archive while you have access to the team."
                },
                "Leave channel",
            )
        };
        Some(Confirm {
            title: heading,
            message: explain.into(),
            label,
            request: Request::ArchiveMembership(change.clone()),
        })
    }
    fn actions(&self, info: &Info, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let team = self.scope.team();
        let busy = self.pending.is_some();
        let title = self.title();
        let public = info.kind == "O";
        h_flex().gap_2().flex_wrap().pt_3().border_t_1().border_color(cx.theme().border)
            .when_some(self.archive_change(),|d,change|{
                let tip=if info.access==Access::Outside{"Join archived channel (Ctrl+J)"}else{"Leave archived channel (Ctrl+L)"};
                d.child(confirm_button("archive-membership",change,cx).tooltip(tip).disabled(busy))
            })
            .when(!info.archived && !info.grouped && info.access!=Access::Outside,|d|d.child(
                confirm_button("leave",Confirm{
                    title:format!("Leave {title}?"),
                    message: if team{"Access to the team’s channels will be removed. You may need a new invitation."}
                    else if public{"You can rejoin this channel later."}
                    else{"You will need an invitation to return to this private channel."}.into(),
                    label:if team{"Leave team"}else{"Leave channel"},request:Request::Leave,
                },cx).disabled(busy)))
            .when(info.allows(Right::Privacy), |d|d.child(confirm_button("privacy",Confirm{
                    title:format!("Change access to {title}?"),
                    message:if public{"Only invited members will be able to access the channel."}
                        else{"Everyone on this team will be able to read past and future messages."}.into(),
                    label:if public{"Make private"}else{"Make public"},request:Request::Privacy(public),
                },cx).disabled(busy)))
            .when(info.allows(Right::Archive), |d|d.child(confirm_button("archive",Confirm{
                    title:format!("Archive {title}?"),
                    message:"This closes the channel for all members. Past messages will remain on the server.".into(),
                    label:"Archive channel",request:Request::Archive,
                },cx).disabled(busy)))
            .when(info.allows(Right::Restore),|d|d.child(confirm_button("restore",Confirm{
                title:format!("Restore {title}?"),
                message:"This channel and its history will be available to its members again.".into(),
                label:"Restore channel",request:Request::Restore,
            },cx).disabled(busy)))
    }
}

impl Panel {
    fn person(
        &self,
        row: &Member,
        info: &Info,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let user = app
            .contacts
            .people
            .get(&row.profile.id)
            .unwrap_or(&row.profile);
        let invite = self.tab == Tab::Invite;
        let controls = !invite && user.id != app.me;
        let busy = self.pending.is_some();
        let guest = row.guest || user.role == murmur_core::Role::Guest;
        let role = if row.admin {
            "Make member"
        } else {
            "Make admin"
        };
        h_flex()
            .flex_wrap()
            .gap_2()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.member_name(row, user, app, cx))
            .when(invite && !row.joined && user.active, |d| {
                d.child(self.add_controls(user, cx))
            })
            .when(
                controls && user.active && !guest && info.allows(Right::Roles),
                |d| {
                    d.child(
                        confirm_button(
                            gpui_kit::SharedString::from(format!("role-{}", user.id)),
                            Confirm {
                                title: format!("Change the role of @{}?", user.username),
                                message: format!(
                                    "This changes their administrative permissions in {}.",
                                    self.title()
                                ),
                                label: role,
                                request: Request::Admin(user.id.clone(), !row.admin),
                            },
                            cx,
                        )
                        .disabled(busy),
                    )
                },
            )
            .when(controls && info.allows(Right::Remove), |d| {
                d.child(
                    confirm_button(
                        gpui_kit::SharedString::from(format!("remove-{}", user.id)),
                        Confirm {
                            title: format!("Remove @{}?", user.username),
                            message: format!("They will lose access to {}.", self.title()),
                            label: "Remove",
                            request: Request::Remove(user.id.clone()),
                        },
                        cx,
                    )
                    .disabled(busy),
                )
            })
    }
    fn people_search(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.pending.is_some();
        h_flex()
            .gap_2()
            .child(
                Input::new(&self.filter)
                    .disabled(self.writing())
                    .aria_label("Find people")
                    .cleanable(true),
            )
            .child(
                Button::new("search")
                    .label("Search")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, _, cx| v.manage_page(0, cx))),
            )
    }
    fn directory(
        &self,
        info: &Info,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let page = self.page;
        let busy = self.pending.is_some();
        let empty = if self.tab == Tab::Archives {
            self.archives.is_empty()
        } else {
            self.people.rows.is_empty() && self.people.groups.is_empty()
        };
        v_flex()
            .gap_2()
            .when(self.tab.directory(), |d| {
                d.child(self.people_search(cx))
                    .when_some(self.people.warning, |d, s| d.child(note(s, cx)))
                    .children(
                        self.people
                            .groups
                            .iter()
                            .enumerate()
                            .map(|(i, g)| self.invite_target(i, g, cx)),
                    )
                    .when(self.people.truncated, |d| {
                        d.child(note(
                            "Showing the first 100 matches. Refine your search to see others.",
                            cx,
                        ))
                    })
                    .children(
                        self.people
                            .rows
                            .iter()
                            .map(|r| self.person(r, info, app, cx)),
                    )
            })
            .when(self.tab == Tab::Archives, |d| {
                d.children(self.archives.iter().enumerate().map(|(i, r)| {
                    let id = r.id.clone();
                    h_flex()
                        .py_2()
                        .gap_2()
                        .child(Icon::new(I::Hash).small())
                        .child(div().flex_1().truncate().child(r.name.clone()))
                        .child(
                            Button::new(("archive", i))
                                .small()
                                .label("Details")
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    v.manage_open(Scope::Channel(id.clone()), Tab::Details, w, cx);
                                })),
                        )
                }))
            })
            .when(!busy && empty && self.message.is_empty(), |d| {
                d.child(note(
                    if self.tab == Tab::Archives {
                        "No archived channels"
                    } else {
                        "No matching people"
                    },
                    cx,
                ))
            })
            .when(page > 0 || self.people.more, |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .mt_2()
                        .child(
                            Button::new("previous")
                                .small()
                                .label("Previous")
                                .disabled(busy || page == 0)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.manage_page(page.saturating_sub(1), cx);
                                })),
                        )
                        .child(note(format!("Page {}", page.saturating_add(1)), cx))
                        .child(
                            Button::new("next-page")
                                .small()
                                .label("Next")
                                .disabled(busy || !self.people.more)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.manage_page(page.saturating_add(1), cx);
                                })),
                        ),
                )
            })
    }
    fn dialog(confirm: &Confirm, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .max_w(px(480.))
            .w_full()
            .rounded_lg()
            .bg(cx.theme().background)
            .gap_4()
            .p_5()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(confirm.title.clone()),
            )
            .child(note(confirm.message.clone(), cx))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .flex_wrap()
                    .child(
                        Button::new("cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, _, cx| v.manage_confirm(false, cx))),
                    )
                    .child(
                        Button::new("accept")
                            .primary()
                            .label(confirm.label)
                            .on_click(cx.listener(|v, _, _, cx| v.manage_confirm(true, cx))),
                    ),
            )
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let label = if self.writing() {
            "Saving…"
        } else if self.pending.is_some() {
            "Loading…"
        } else {
            &self.message
        };
        let main = v_flex()
            .size_full()
            .max_w(px(800.))
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                icon("close-manage", I::ArrowLeft, "Return to conversation (Esc)")
                                    .disabled(self.writing())
                                    .on_click(cx.listener(|v, _, w, cx| v.manage_close(w, cx))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.title()),
                            )
                            .child(
                                icon("refresh-manage", I::RefreshCw, "Reload (F5)")
                                    .disabled(self.pending.is_some())
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        if v.manage.as_ref().is_some_and(|f| {
                                            f.info.is_none() || f.tab == Tab::Details
                                        }) {
                                            v.manage_send(Request::Inspect, cx);
                                        } else {
                                            v.manage_page(0, cx);
                                        }
                                    })),
                            ),
                    )
                    .when_some(self.info.as_deref(), |d, i| d.child(self.tabs(i, app, cx))),
            )
            .child(
                v_flex()
                    .id(("manage-content", self.content_page()))
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .overflow_y_scroll()
                    .when_some(self.info.as_deref(), |d, i| match self.tab {
                        Tab::Details => d.child(self.details(i, app, cx)),
                        Tab::Email => d.child(self.mail_panel(cx)),
                        _ => d.child(self.directory(i, app, cx)),
                    }),
            )
            .when(
                self.tab == Tab::Invite && !self.selection.people().is_empty(),
                |d| d.child(self.review_selection(cx)),
            )
            .when(!label.is_empty(), |d| {
                d.child(
                    div()
                        .py_2()
                        .px_4()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .text_sm()
                        .text_color(cx.theme().primary)
                        .child(label.to_owned()),
                )
            });
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, gpui_kit::Styled::p_4)
            .map(|d| {
                if let Some(action) = &self.confirm {
                    d.child(Self::dialog(action, cx))
                } else {
                    d.child(main)
                }
            })
            .when_some(self.peek.as_deref(), |d, id| {
                d.child(self.peek_card(id, app, cx))
            })
    }
}
