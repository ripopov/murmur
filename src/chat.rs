mod header;
use crate::{Murmur, theme::icon};
use gpui_kit::{
    Focusable, FontWeight, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{Collection, Command, Directory};

#[derive(PartialEq, Eq)]
pub enum Shelf {
    Transfers,
    None,
    Search,
    Details,
}

impl Murmur {
    pub fn bubbles(&self) -> bool {
        self.state.bubbles.unwrap_or(cfg!(target_os = "android"))
    }
    pub fn reload_conversation(&mut self) {
        if let Some(q) = self.tools.feed.query.clone() {
            self.collect(q);
        } else if self.channel.is_empty() {
            self.request(Command::Teams(self.access_revision));
        } else {
            self.refresh_history();
            self.load_bookmarks();
            self.inspect_thread();
        }
    }
    pub fn open_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.drafts.close();
        self.tools.feed.close();
        self.shelf = Shelf::Search;
        self.start_search(w, cx);
        self.inbox.open = false;
        self.navigation = false;
        self.contacts.close();
        self.search.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }
    pub fn hide_shelf(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.shelf = Shelf::None;
        self.tools.feed.close();
        if !cfg!(target_os = "android") {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }
    pub fn channel_name(&self) -> String {
        self.signals
            .group(&self.channel)
            .and_then(|group| group.title(&self.contacts.people, &self.me))
            .or_else(|| {
                self.channels
                    .iter()
                    .find(|r| r.id == self.channel)
                    .map(|r| self.room_title(r))
            })
            .unwrap_or_else(|| "Conversations".into())
    }

    fn channel_title(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let current = self.browser.members.get(&self.channel);
        let role = current
            .and_then(|m| self.contacts.people.get(&m.peer))
            .and_then(|u| u.role.label());
        let title = self.channel_name();
        let mark = match current.map(|m| m.kind.as_str()) {
            Some("P") => I::LockKeyhole,
            Some("G") => I::Users,
            _ => I::Hash,
        };
        let typing = self.typing_label();
        let details = current
            .map_or("", |m| {
                if m.header.is_empty() {
                    &m.purpose
                } else {
                    &m.header
                }
            })
            .to_owned();
        h_flex()
            .id("conversation-title")
            .min_w_0()
            .flex_1()
            .gap_2()
            .cursor_pointer()
            .when_some(current, |d, m| {
                if m.peer.is_empty() {
                    d.child(
                        Icon::new(mark)
                            .with_size(px(20.))
                            .text_color(cx.theme().muted_foreground),
                    )
                } else {
                    d.child(self.avatar(&m.peer, 34., cx))
                }
            })
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                div()
                                    .truncate()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .child(title),
                            )
                            .when_some(role, |d, label| {
                                d.child(crate::profiles::role_badge(label, cx))
                            })
                            .child(
                                Icon::new(I::ChevronDown)
                                    .small()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .when_some(typing.clone(), |d, label| {
                        d.child(
                            div()
                                .truncate()
                                .text_sm()
                                .text_color(cx.theme().primary)
                                .child(label),
                        )
                    })
                    .when(typing.is_none() && !details.is_empty(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .truncate()
                                .text_color(cx.theme().muted_foreground)
                                .child(details),
                        )
                    }),
            )
            .on_click(cx.listener(|v, _, _, cx| {
                v.shelf = if v.shelf == Shelf::Details {
                    Shelf::None
                } else {
                    Shelf::Details
                };
                cx.notify();
            }))
    }
    fn layout_switch(&self, cx: &Context<Self>) -> Button {
        let bubbles = self.bubbles();
        icon(
            "layout",
            if bubbles { I::List } else { I::MessagesSquare },
            if bubbles {
                "Classic layout"
            } else {
                "Bubble layout"
            },
        )
        .on_click(cx.listener(move |v, _, _, cx| {
            v.state.bubbles = Some(!bubbles);
            v.for_panes(|p| p.scroll.invalidate());
            v.persist();
            v.scroll.invalidate();
            cx.notify();
        }))
    }
    fn title_lead(&self, compact: bool, back: bool, cx: &Context<Self>) -> gpui_kit::Div {
        let member = self.browser.members.get(&self.channel);
        h_flex()
            .w_full()
            .h(px(64.))
            .flex_shrink_0()
            .px_4()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(back, |d| {
                d.px_2().child(
                    icon("back", I::ArrowLeft, "Conversations").on_click(cx.listener(
                        |v, _, _, cx| {
                            v.navigation = true;
                            cx.notify();
                        },
                    )),
                )
            })
            .child(self.channel_title(cx))
            .when(
                !self.frame.standard && !compact && member.is_some() && !self.state.tabs.visible(),
                |d| d.child(self.tab_tools(cx)),
            )
    }
    fn title_bar(&self, compact: bool, back: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let channel = self.channel.clone();
        let member = self.browser.members.get(&channel);

        self.title_lead(compact, back, cx)
            .when(self.transfers.visible(), |d| {
                d.child(self.transfer_button(cx))
            })
            .when(!compact && member.is_some(), |d| {
                d.child(self.members_button(cx))
            })
            .when_some(Some(self.schedule_count()).filter(|n| *n > 0), |d, n| {
                d.child(Self::scheduled_button(n, cx))
            })
            .when_some(member, |d, m| {
                let favorite = m.favorite;
                let direct = m.direct();
                d.when(!compact, |d| {
                    d.child(
                        icon(
                            "star",
                            I::Star,
                            if favorite {
                                "Remove favorite"
                            } else {
                                "Add favorite"
                            },
                        )
                        .when(favorite, ButtonVariants::primary)
                        .on_click(cx.listener(move |v, _, _, _| {
                            v.directory(Directory::Favorite(channel.clone(), !favorite, direct));
                        })),
                    )
                })
                .when(self.file_search_enabled() && !compact, |d| {
                    d.child(self.channel_files_button(cx))
                })
                .child(
                    icon("pins", I::Pin, "Pinned messages")
                        .when(
                            matches!(self.tools.feed.query, Some(Collection::Pinned(_))),
                            ButtonVariants::primary,
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.shelf = Shelf::None;
                            v.collect(Collection::Pinned(v.channel.clone()));
                            cx.notify();
                        })),
                )
            })
            .child(
                icon("search-messages", I::Search, "Search messages (Ctrl+F)")
                    .when(self.shelf == Shelf::Search, ButtonVariants::primary)
                    .on_click(cx.listener(|v, _, w, cx| {
                        if v.shelf == Shelf::Search {
                            v.hide_shelf(w, cx);
                        } else {
                            v.open_search(w, cx);
                        }
                    })),
            )
            .when(!compact, |d| {
                d.child(
                    icon("refresh", I::RefreshCw, "Refresh (F5)")
                        .on_click(cx.listener(|v, _, _, _| v.reload_conversation())),
                )
            })
            .child(self.layout_switch(cx))
            .when(!compact, |d| {
                d.child(div().h(px(22.)).w(px(1.)).bg(cx.theme().border).mx_1())
                    .child(
                        icon("details", I::Info, "Conversation details")
                            .when(self.shelf == Shelf::Details, ButtonVariants::primary)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.shelf = if v.shelf == Shelf::Details {
                                    Shelf::None
                                } else {
                                    Shelf::Details
                                };
                                cx.notify();
                            })),
                    )
            })
    }
    fn close_conversation_button(cx: &Context<Self>) -> Button {
        Button::new("hide-direct")
            .small()
            .label("Close conversation")
            .tooltip("Close conversation (Ctrl+Alt+H)")
            .on_click(cx.listener(|v, _, _, _| v.hide_direct(&v.channel.clone())))
    }
    fn details(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let channel = self.channel.clone();
        v_flex()
            .id("details-content")
            .gap_2()
            .mx_4()
            .p_3()
            .max_h(px(240.))
            .overflow_y_scroll()
            .rounded_lg()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Conversation details"),
                    )
                    .child(
                        icon("close-details", I::X, "Close details")
                            .on_click(cx.listener(|v, _, w, cx| v.hide_shelf(w, cx))),
                    ),
            )
            .when_some(self.browser.members.get(&channel), |d, m| {
                let mute = Directory::Mute(channel.clone(), !m.muted);
                let fav = Directory::Favorite(channel.clone(), !m.favorite, m.direct());
                let peer = m.peer.clone();
                let kind = match m.kind.as_str() {
                    "O" => "Public channel",
                    "P" => "Private channel",
                    "G" => "Group message",
                    _ => "Direct message",
                };
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(kind),
                )
                .when(!m.header.is_empty(), |d| d.child(m.header.clone()))
                .when(!m.purpose.is_empty(), |d| d.child(m.purpose.clone()))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .when(!peer.is_empty(), |d| {
                            d.child(Button::new("dm-profile").label("Profile").small().on_click(
                                cx.listener(move |v, _, _, cx| v.show_profile(peer.clone(), cx)),
                            ))
                        })
                        .child(
                            Button::new("manage-room")
                                .icon(I::Settings)
                                .label("Manage")
                                .small()
                                .on_click(cx.listener(|v, _, w, cx| {
                                    v.manage_channel(crate::manage::Tab::Details, w, cx);
                                })),
                        )
                        .child(
                            Button::new("favorite")
                                .label(if m.favorite {
                                    "Remove favorite"
                                } else {
                                    "Add favorite"
                                })
                                .small()
                                .on_click(cx.listener(move |v, _, _, _| v.directory(fav.clone()))),
                        )
                        .child(
                            Button::new("mute-channel")
                                .label(if m.muted { "Unmute" } else { "Mute" })
                                .small()
                                .on_click(cx.listener(move |v, _, _, _| v.directory(mute.clone()))),
                        )
                        .child(
                            Button::new("read-channel")
                                .label("Mark as read")
                                .small()
                                .on_click(cx.listener(move |v, _, _, _| {
                                    v.directory(Directory::Read(vec![channel.clone()]));
                                })),
                        )
                        .when(m.direct() && m.peer != self.me, |d| {
                            d.child(Self::close_conversation_button(cx))
                        })
                        .when(self.bookmarks_available(), |d| {
                            d.child(Self::bookmark_button(cx))
                        })
                        .child(
                            icon("reload-chat", I::RefreshCw, "Refresh")
                                .small()
                                .on_click(cx.listener(|v, _, _, _| v.reload_conversation())),
                        ),
                )
            })
    }
    fn feedback(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .mx_4()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(cx.theme().muted)
            .text_sm()
            .child(div().flex_1().child(self.notice))
            .child(
                icon("clear-notice", I::X, "Dismiss")
                    .small()
                    .on_click(self.listen(cx, |v, _, _, cx| {
                        v.notice = "";
                        cx.notify();
                    })),
            )
    }
    fn personal_intro(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .flex_1()
            .justify_center()
            .items_center()
            .p_4()
            .gap_3()
            .child(self.avatar(&self.me, 64., cx))
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .child("Notes to yourself"),
            )
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Keep ideas, links and files here for later."),
            )
    }
    fn drop_target(&self, cx: &Context<Self>) -> gpui_kit::Stateful<gpui_kit::Div> {
        v_flex().id("chat-drop").when(
            !self.channel.is_empty()
                && self.tools.feed.query.is_none()
                && self.tools.edit.is_none(),
            |d| {
                d.on_drag_move::<gpui_kit::ExternalPaths>(crate::files::native_drag)
                    .drag_over::<gpui_kit::ExternalPaths>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().accent)
                            .border_2()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(
                        self.listen(cx, |v, paths: &gpui_kit::ExternalPaths, w, cx| {
                            v.stage(
                                v.slot(),
                                murmur_core::Selection::Paths(paths.paths().to_vec()),
                                cx,
                            );
                            v.composer.read(cx).focus_handle(cx).focus(w, cx);
                        }),
                    )
            },
        )
    }
    pub fn chat(&self, compact: bool, back: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        self.drop_target(cx)
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_2()
            .when(
                !self.panes.scoped
                    && (self.tools.feed.query.is_none() || self.shelf == Shelf::Search),
                |d| {
                    if self.frame.standard {
                        d.child(self.channel_header(cx))
                    } else {
                        d.child(self.title_bar(compact, back, cx))
                    }
                },
            )
            .when(
                !self.frame.standard
                    && self.has_bookmarks()
                    && self.tools.feed.query.is_none()
                    && self.reply.is_empty(),
                |d| d.child(self.bookmark_bar(cx)),
            )
            .when(!self.panes.scoped && self.shelf == Shelf::Search, |d| {
                d.child(div().mx_4().child(self.search_panel(cx)))
            })
            .when(!self.panes.scoped && self.shelf == Shelf::Details, |d| {
                d.child(self.details(cx))
            })
            .when(!self.panes.scoped && self.shelf == Shelf::Transfers, |d| {
                d.child(self.transfer_view(cx))
            })
            .when_some(
                self.tools
                    .private
                    .iter()
                    .rev()
                    .find(|r| r.channel == self.channel && self.tools.feed.query.is_none()),
                |d, r| d.child(self.private_card(r, cx)),
            )
            .when(!self.notice.is_empty(), |d| d.child(self.feedback(cx)))
            .when(self.tools.feed.query.is_some(), |d| {
                d.child(self.results(compact, cx))
            })
            .when(self.tools.feed.query.is_none(), |d| {
                d.when(!self.reply.is_empty(), |d| {
                    d.child(
                        div()
                            .mx_4()
                            .when(self.panes.scoped, Styled::mx_2)
                            .when(self.frame.standard, Styled::mx_0)
                            .child(self.thread_header(cx)),
                    )
                })
                .when(self.timeline.can_prepend(), |d| {
                    d.child(self.load_older(cx))
                })
                .map(|d| {
                    if self.scroll.loaded()
                        && self.timeline.rows.is_empty()
                        && self.reply.is_empty()
                        && self
                            .browser
                            .members
                            .get(&self.channel)
                            .is_some_and(|m| m.peer == self.me)
                    {
                        d.child(self.personal_intro(cx))
                    } else {
                        d.child(self.history(cx))
                    }
                })
                .when(self.timeline.detached(), |d| {
                    d.child(self.forward_buttons(cx))
                })
                .when_some(self.state.conflict(&self.slot()), |d, other| {
                    d.child(
                        div()
                            .mx_4()
                            .child(self.draft_conflict(&self.slot(), other, cx)),
                    )
                })
                .when_some(self.tools.reminder.as_ref(), |d, f| d.child(f.render(cx)))
                .when_some(self.tools.edit.as_ref(), |d, e| {
                    d.child(div().mx_4().child(e.render(self, cx)))
                })
                .when(self.has_attachments(), |d| {
                    d.child(div().mx_4().child(self.queued_files(cx)))
                })
                .when(!self.channel.is_empty(), |d| {
                    d.child(self.composer_bar(compact, cx))
                        .when(self.frame.standard, |d| d.child(self.composer_status(cx)))
                })
                .when_some(self.picker.as_ref(), |d, p| {
                    d.child(p.render(compact, self, cx))
                })
            })
    }
}
