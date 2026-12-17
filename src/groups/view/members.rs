use super::{
    Button, ButtonVariants, Change, ClipboardItem, Confirm, Details, Disableable, I, Mode, Murmur,
    Panel, Request, Sizable, h_flex, hint, icon, identity, label, v_flex,
};
use gpui_kit::{component::ActiveTheme, div, prelude::*};

impl Panel {
    pub(super) fn details_view(
        &self,
        info: &Details,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let g = &info.group;
        let mention = format!("@{}", g.name);
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(identity(g, cx))
                    .when(g.references, |d| {
                        d.child(icon("copy-group", I::Copy, "Copy group mention").on_click(
                            cx.listener(move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(mention.clone()));
                                if let Some(f) = v.groups.as_mut() {
                                    f.note = Some("Mention copied");
                                }
                                cx.notify();
                            }),
                        ))
                    }),
            )
            .when(!g.description.is_empty(), |d| {
                d.child(div().text_sm().child(g.description.clone()))
            })
            .when(!g.custom(), |d| {
                d.child(hint(
                    "Membership is managed by your organization’s directory.",
                    cx,
                ))
            })
            .when(g.archived, |d| {
                d.child(hint(
                    "This group is archived. Restore it to resume mentions and manage members.",
                    cx,
                ))
            })
            .child(self.controls(info, app, cx))
            .when(!g.archived, |d| {
                d.child(label("Members"))
                    .child(self.search_field())
                    .child(self.people_list(app, cx))
            })
    }
    fn controls(
        &self,
        info: &Details,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let g = &info.group;
        let allowed = |change| info.rights.allowed(g, change);
        let busy = self.writing();
        let id = g.id.clone();
        let me = app.me.clone();
        h_flex()
            .flex_wrap()
            .gap_2()
            .when(allowed(Change::Members), |d| {
                d.child(
                    Button::new("add-group-members")
                        .small()
                        .primary()
                        .icon(I::UserPlus)
                        .label("Add members")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, w, cx| v.group_editor(Mode::Add, w, cx))),
                )
                .when_some(info.joined, |d, joined| {
                    if joined {
                        d.child(
                            Button::new("leave-group")
                                .small()
                                .label("Leave")
                                .disabled(busy)
                                .on_click(cx.listener(|v, _, w, cx| {
                                    v.group_ask(Confirm::Leave, w, cx);
                                })),
                        )
                    } else {
                        d.child(
                            Button::new("join-group")
                                .small()
                                .label("Join")
                                .disabled(busy)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.group_send(Request::Add(id.clone(), vec![me.clone()]), cx);
                                })),
                        )
                    }
                })
            })
            .when(allowed(Change::Edit), |d| {
                d.child(
                    Button::new("edit-group")
                        .small()
                        .label("Edit")
                        .icon(I::Pencil)
                        .disabled(busy)
                        .tooltip("Edit group (Ctrl+E)")
                        .on_click(cx.listener(|v, _, w, cx| v.group_editor(Mode::Edit, w, cx))),
                )
            })
            .when(allowed(Change::Archive), |d| {
                d.child(
                    Button::new("archive-group")
                        .ghost()
                        .small()
                        .label("Archive")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, w, cx| v.group_ask(Confirm::Archive, w, cx))),
                )
            })
            .when(allowed(Change::Restore), |d| {
                d.child(
                    Button::new("restore-group")
                        .primary()
                        .small()
                        .label("Restore")
                        .icon(I::RotateCcw)
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, w, cx| v.group_ask(Confirm::Restore, w, cx))),
                )
            })
    }
    pub(super) fn people_list(
        &self,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let browse = self.mode == Mode::View;
        let manage = self
            .details
            .as_ref()
            .is_some_and(|d| d.rights.allowed(&d.group, Change::Members));
        let busy = self.writing();
        let empty = self.search.read(cx).value().trim().is_empty();
        v_flex()
            .gap_2()
            .when(
                self.people.rows.is_empty()
                    && (browse || !empty)
                    && self.pending.is_none()
                    && self.issue.is_none(),
                |d| {
                    d.child(hint(
                        if empty {
                            "No active members"
                        } else {
                            "No people match this search."
                        },
                        cx,
                    ))
                },
            )
            .children(self.people.rows.iter().enumerate().map(|(i, p)| {
                let me = p.id == app.me;
                let id = p.id.clone();
                let name = p.username.clone();
                let selected = self.selected.contains_key(&id);
                h_flex()
                    .py_2()
                    .gap_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(app.avatar(&id, 32., cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(label(p.display())))
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("@{name}{}", if me { "  ·  You" } else { "" })),
                            ),
                    )
                    .map(|d| {
                        if !browse {
                            d.child(
                                Button::new(("group-select", i))
                                    .small()
                                    .label(if selected { "Selected" } else { "Select" })
                                    .when(selected, |b| b.icon(I::Check).primary())
                                    .disabled(busy)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.group_pick(id.clone(), name.clone(), cx);
                                    })),
                            )
                        } else if manage
                            && (!me || self.details.as_ref().is_some_and(|d| d.joined.is_none()))
                        {
                            let confirm = if me {
                                Confirm::Leave
                            } else {
                                Confirm::Remove(id, name)
                            };
                            d.child(
                                Button::new(("group-remove", i))
                                    .small()
                                    .ghost()
                                    .label(if me { "Leave" } else { "Remove" })
                                    .disabled(busy)
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        v.group_ask(confirm.clone(), w, cx);
                                    })),
                            )
                        } else {
                            d
                        }
                    })
            }))
            .when(self.people.truncated, |d| {
                d.child(hint(
                    "Only the first 100 matches are shown. Narrow your search for more.",
                    cx,
                ))
            })
            .when(self.page != 0 || self.people.more, |d| {
                d.child(self.pages(self.people.more, cx))
            })
    }
}
