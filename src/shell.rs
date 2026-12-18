//! The desktop header spans the workspace. Keep search in a single input
//! entity so terms, focus, history and hints survive a resize.
use crate::{Murmur, chat::Shelf, sidebar::Popup, theme::Navigation::Header};
use gpui_kit::{
    FontWeight, Role,
    assets::IconName as I,
    component::{ActiveTheme, Icon, Sizable, h_flex, input::Input},
    div,
    prelude::*,
    px,
};
use murmur_core::{Collection, mentions::Filters};

#[derive(Default, Clone, Copy)]
pub struct Frame {
    pub standard: bool,
    pub pane: f32,
}

impl Murmur {
    fn global_search(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let searching = self.shelf == Shelf::Search
            && !self.contacts.open()
            && !self.inbox.open
            && !self.drafts.open;
        let ink = Header.foreground(cx, cx.theme().foreground);
        div().flex_1().min_w_0().max_w(px(528.)).map(|d| {
            if searching {
                d.child(
                    Input::new(&self.search)
                        .prefix(Icon::new(I::Search).small())
                        .aria_label("Search terms")
                        .cleanable(true),
                )
            } else {
                d.child(
                    h_flex()
                        .id("workspace-search")
                        .role(Role::Button)
                        .aria_label("Search messages")
                        .aria_description("Ctrl+F")
                        .h(px(30.))
                        .px_3()
                        .w_full()
                        .gap_2()
                        .rounded_md()
                        .bg(ink.opacity(0.09))
                        .text_color(ink.opacity(0.85))
                        .hover(|d| d.bg(ink.opacity(0.15)))
                        .cursor_pointer()
                        .child(Icon::new(I::Search).small())
                        .child(div().text_sm().child("Search"))
                        .child(div().flex_1())
                        .child(div().text_xs().child("Ctrl F"))
                        .on_click(cx.listener(|v, _, w, cx| v.open_search(w, cx))),
                )
            }
        })
    }

    pub fn workspace_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let ink = Header.foreground(cx, cx.theme().foreground);
        let left = h_flex()
            .flex_1()
            .min_w(px(212.))
            .gap_1()
            .child(
                Header
                    .icon(
                        cx,
                        "workspace-teams",
                        I::Grid2x2,
                        "Switch teams (Ctrl+Shift+J)",
                    )
                    .on_click(cx.listener(|v, _, w, cx| v.choose_team(w, cx))),
            )
            .child(
                h_flex()
                    .id("workspace-channels")
                    .role(Role::Button)
                    .aria_label("Channels")
                    .rounded_md()
                    .px_2()
                    .h(px(30.))
                    .gap_2()
                    .cursor_pointer()
                    .hover(|d| Header.hover(d, cx))
                    .child(Icon::new(I::MessagesSquare).small())
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Channels"))
                    .on_click(cx.listener(|v, _, w, cx| v.back_to_channels(w, cx))),
            )
            .when(!self.state.tabs.visible(), |d| d.child(self.tab_tools(cx)));
        h_flex()
            .id("workspace-bar")
            .role(Role::Toolbar)
            .aria_label("Workspace")
            .w_full()
            .flex_none()
            .h(px(46.))
            .px_3()
            .gap_3()
            .bg(Header.background(cx))
            .text_color(ink)
            .border_b_1()
            .border_color(ink.opacity(0.1))
            .child(left)
            .child(self.global_search(cx))
            .child(self.workspace_actions(cx))
    }

    fn workspace_actions(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_1()
            .min_w(px(212.))
            .justify_end()
            .gap_1()
            .child(
                Header
                    .icon(
                        cx,
                        "workspace-activity",
                        I::Activity,
                        "Activity (Ctrl+Shift+A)",
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(crate::AccountEvent::Activity))),
            )
            .child(
                Header
                    .icon(
                        cx,
                        "workspace-mentions",
                        I::AtSign,
                        "Mentions (Ctrl+Shift+M)",
                    )
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.open_results(Collection::Mentions(Filters::default()), w, cx);
                    })),
            )
            .child(
                Header
                    .icon(
                        cx,
                        "workspace-saved",
                        I::Bookmark,
                        "Saved messages (Ctrl+Shift+S)",
                    )
                    .on_click(cx.listener(|v, _, w, cx| v.open_results(Collection::Saved, w, cx))),
            )
            .child(self.account_popover(cx))
            .child(
                div()
                    .id("workspace-profile")
                    .role(Role::Button)
                    .aria_label("Your profile and status")
                    .ml_1()
                    .cursor_pointer()
                    .child(self.avatar(&self.me, 28., cx))
                    .on_click(cx.listener(|v, _, _, cx| v.show_profile(v.me.clone(), cx))),
            )
    }

    fn account_popover(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        gpui_kit::component::popover::Popover::new("workspace-account")
            .anchor(gpui_kit::Anchor::TopRight)
            .trigger(Header.icon(
                cx,
                "workspace-preferences",
                I::Settings,
                "Account and settings",
            ))
            .open(self.browser.popup == Popup::Account)
            .on_open_change(cx.listener(|v, open: &bool, _, cx| {
                if *open {
                    v.browser.popup = Popup::Account;
                } else if v.browser.popup == Popup::Account {
                    v.browser.popup = Popup::None;
                }
                cx.notify();
            }))
            .content(move |_, _, cx| {
                div()
                    .w(px(250.))
                    .children(owner.update(cx, |_, cx| Self::account_actions(cx)).ok())
            })
    }

    fn back_to_channels(&mut self, w: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        self.contacts.close();
        self.inbox.open = false;
        self.drafts.close();
        self.browser.panel = false;
        self.browser.popup = Popup::None;
        self.navigation = false;
        self.panes.focused = None;
        self.hide_shelf(w, cx);
    }

    pub fn toggle_workspace(&mut self, cx: &mut Context<Self>) {
        use murmur_core::appearance::WorkspaceLayout;
        self.state.appearance.workspace = if self.frame.standard {
            WorkspaceLayout::Compact
        } else {
            WorkspaceLayout::Standard
        };
        self.scroll.invalidate();
        self.for_panes(|v| v.scroll.invalidate());
        self.persist();
        cx.notify();
    }
}
