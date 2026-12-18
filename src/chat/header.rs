use super::{Murmur, Shelf};
use crate::theme::icon;
use gpui_kit::{
    FontWeight, Role,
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
use murmur_core::{Collection, Directory};

impl Murmur {
    fn topic(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let topic = self.browser.members.get(&self.channel).map_or("", |m| {
            if m.header.is_empty() {
                &m.purpose
            } else {
                &m.header
            }
        });
        div()
            .id("channel-topic")
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .when(!topic.is_empty(), |d| {
                d.role(Role::Button)
                    .aria_label(topic.to_owned())
                    .cursor_pointer()
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .px_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .hover(|d| d.text_color(cx.theme().foreground))
                    .truncate()
                    .child(topic.replace(['\r', '\n'], " "))
                    .on_click(cx.listener(|v, _, _, cx| v.toggle_details(cx)))
            })
    }

    fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.shelf = if self.shelf == Shelf::Details {
            Shelf::None
        } else {
            Shelf::Details
        };
        cx.notify();
    }

    fn heading_buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let member = self.browser.members.get(&self.channel);
        let width = self.frame.pane;
        h_flex()
            .flex_none()
            .gap_1()
            .when(member.is_some() && width > 440., |d| {
                d.child(self.members_button(cx))
            })
            .when(member.is_some(), |d| {
                d.child(
                    icon("pins", I::Pin, "Pinned messages")
                        .small()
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
            .when(
                member.is_some() && self.file_search_enabled() && width > 510.,
                |d| d.child(self.channel_files_button(cx)),
            )
    }

    fn channel_heading(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let current = self.browser.members.get(&self.channel);
        let name = self.channel_name();
        let width = self.frame.pane;
        let channel = self.channel.clone();
        h_flex()
            .px_4()
            .gap_1()
            .h(px(54.))
            .flex_none()
            .border_b_1()
            .border_color(cx.theme().border)
            .when_some(current, |d, m| {
                let favorite = m.favorite;
                let direct = m.direct();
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
                    .small()
                    .when(favorite, ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, _, _| {
                        v.directory(Directory::Favorite(channel.clone(), !favorite, direct));
                    })),
                )
            })
            .child(
                h_flex()
                    .id("conversation-title")
                    .role(Role::Button)
                    .aria_label(format!("{name}, conversation details"))
                    .min_w_0()
                    .max_w(px((width * 0.52).min(510.)))
                    .gap_1()
                    .cursor_pointer()
                    .when_some(current, |d, m| {
                        if m.peer.is_empty() {
                            d.when(m.kind == "P", |d| {
                                d.child(Icon::new(I::LockKeyhole).small())
                            })
                        } else {
                            d.child(self.avatar(&m.peer, 28., cx))
                        }
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(Icon::new(I::ChevronDown).small())
                    .on_click(cx.listener(|v, _, _, cx| v.toggle_details(cx))),
            )
            .child(self.heading_buttons(cx))
            .child(self.topic(cx))
            .when(self.transfers.visible(), |d| {
                d.child(self.transfer_button(cx))
            })
            .when_some(Some(self.schedule_count()).filter(|n| *n > 0), |d, n| {
                d.child(Self::scheduled_button(n, cx))
            })
            .when(width >= 600., |d| d.child(self.layout_switch(cx).small()))
            .child(
                icon("details", I::Info, "Conversation details")
                    .small()
                    .when(self.shelf == Shelf::Details, ButtonVariants::primary)
                    .on_click(cx.listener(|v, _, _, cx| v.toggle_details(cx))),
            )
    }

    pub(super) fn channel_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .w_full()
            .flex_none()
            .child(self.channel_heading(cx))
            .when(
                self.reply.is_empty()
                    && self.tools.feed.query.is_none()
                    && self.bookmarks_available(),
                |d| {
                    d.child(
                        v_flex()
                            .w_full()
                            .h(px(36.))
                            .justify_center()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .map(|d| {
                                if self.has_bookmarks() {
                                    d.child(self.bookmark_bar(cx))
                                } else {
                                    d.child(
                                        h_flex().px_3().child(
                                            Button::new("add-bookmark")
                                                .small()
                                                .ghost()
                                                .icon(I::Plus)
                                                .label("Add a bookmark")
                                                .on_click(cx.listener(|v, _, w, cx| {
                                                    v.show_bookmarks(0, w, cx);
                                                })),
                                        ),
                                    )
                                }
                            }),
                    )
                },
            )
    }
}
