//! Search, mentions, and bookmarks use the same anchored list. They have no
//! reading observer. Only opening a post in its conversation can mark it read.
use crate::{Murmur, history::sync_rows, theme::icon, timestamp};
use gpui_kit::{
    FontWeight, ListAlignment, ListState, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div, list,
    prelude::*,
    px,
};
use murmur_core::{Action, Collection, Post};

pub struct Rows {
    state: ListState,
    keys: Vec<String>,
}
impl Default for Rows {
    fn default() -> Self {
        Self {
            state: ListState::new(0, ListAlignment::Top, px(300.)),
            keys: vec![],
        }
    }
}
impl Rows {
    pub fn sync(&mut self, rows: &[Post]) {
        sync_rows(&self.state, &mut self.keys, rows);
    }
}

impl Murmur {
    pub fn open_results(&mut self, query: Collection, w: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        w.blur(cx);
        self.contacts.close();
        self.navigation = false;
        self.filter.update(cx, |v, cx| v.set_value("", w, cx));
        self.notice = "";
        self.browser.panel = false;
        self.browser.popup = crate::sidebar::Popup::None;
        self.collect(query);
        cx.notify();
    }
    fn result_row(&self, p: &Post, index: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let channel = self
            .channels
            .iter()
            .find(|r| r.id == p.channel)
            .map_or_else(|| self.result_origin(&p.channel), |r| self.room_title(r));
        let user = self
            .contacts
            .people
            .get(&p.author)
            .map_or_else(|| "Member".to_owned(), murmur_core::Profile::display);
        let post = p.clone();
        let saved = self.tools.saved.contains(&p.id);
        let author = p.author.clone();
        let kind = if p.root.is_empty() {
            channel
        } else {
            format!("{channel}   /   Thread")
        };
        let title = if saved { "Unsave" } else { "Save" };
        v_flex()
            .id(("hit", index))
            .w_full()
            .px_4()
            .py_3()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .min_w_0()
                    .child(self.avatar(&p.author, 30., cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .id(("result-author", index))
                                    .cursor_pointer()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(user)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.show_profile(author.clone(), cx);
                                    })),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(kind),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(timestamp(p.time)),
                    ),
            )
            .child(self.body(p, cx))
            .children(p.files.iter().map(|f| {
                h_flex()
                    .gap_1()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(I::Paperclip).xsmall())
                    .child(div().truncate().child(f.name.clone()))
            }))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new(("open-result", index))
                            .small()
                            .ghost()
                            .icon(I::ArrowUpRight)
                            .label("Show in context")
                            .disabled(
                                self.mentions.loading()
                                    && !self.browser.members.contains_key(&p.channel),
                            )
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.save(cx);
                                v.reveal(&post, w, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Self::act(p, title, Action::Save(!saved), cx)
                            .ghost()
                            .icon(if saved { I::BookmarkMinus } else { I::Bookmark }),
                    ),
            )
    }
    fn results_title(
        &self,
        compact: bool,
        title: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let feed = &self.tools.feed;
        let count = feed.rows.len();
        h_flex()
            .px_4()
            .py_2()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                icon("close-results", I::ArrowLeft, "Return to conversation")
                    .on_click(cx.listener(|v, _, w, cx| v.hide_shelf(w, cx))),
            )
            .child(
                div()
                    .text_lg()
                    .truncate()
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .when(count != 0, |d| {
                d.child(
                    div()
                        .rounded_full()
                        .px_2()
                        .text_sm()
                        .bg(cx.theme().muted)
                        .child(count.to_string()),
                )
            })
            .child(div().flex_1())
            .when(matches!(feed.query, Some(Collection::Mentions(_))), |d| {
                d.child(self.mention_filter_button(cx))
            })
            .when(!compact, |d| {
                d.child(
                    icon("refresh-results", I::RefreshCw, "Refresh (F5)")
                        .small()
                        .disabled(feed.loading)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.reload_conversation();
                            cx.notify();
                        })),
                )
            })
    }
    pub fn results(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let feed = &self.tools.feed;
        let (title, empty, mark) = match &feed.query {
            Some(Collection::Saved) => ("Saved", "Save a message to keep it here.", I::Bookmark),
            Some(Collection::Mentions(_)) => {
                ("Recent mentions", "No personal mentions found.", I::AtSign)
            }
            Some(Collection::Pinned(_)) => {
                ("Pinned", "No pinned messages in this channel.", I::Pin)
            }
            Some(Collection::Thread(_)) => ("Thread", "No replies.", I::MessagesSquare),
            _ => (
                "Search results",
                "No matches. Try fewer words or another team.",
                I::Search,
            ),
        };
        let count = feed.rows.len();
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_1()
            .child(self.results_title(compact, title, cx))
            .when_some(self.mention_filters(cx), gpui_kit::ParentElement::child)
            .when(count == 0 && !feed.loading && feed.error.is_none(), |d| {
                d.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .text_color(cx.theme().muted_foreground)
                        .gap_2()
                        .child(Icon::new(mark).with_size(px(34.)))
                        .child(empty),
                )
            })
            .when(count > 0, |d| {
                d.child(
                    list(
                        self.tools.result_list.state.clone(),
                        cx.processor(|v, i: usize, _, cx| {
                            v.tools.feed.rows.get(i).map_or_else(
                                || div().into_any(),
                                |p| v.result_row(p, i, cx).into_any_element(),
                            )
                        }),
                    )
                    .flex_1()
                    .w_full(),
                )
            })
            .when(feed.loading || feed.more(), |d| {
                d.child(
                    h_flex()
                        .flex_wrap()
                        .p_2()
                        .gap_2()
                        .justify_center()
                        .text_sm()
                        .when_some(feed.error, gpui_kit::ParentElement::child)
                        .when(feed.loading, |d| d.child("Loading messages…"))
                        .when(feed.more(), |d| {
                            d.child(
                                Button::new("next-page")
                                    .small()
                                    .label(if feed.error.is_some() {
                                        "Try again"
                                    } else {
                                        "Load more"
                                    })
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        if let Some(cmd) = v.tools.feed.next_page() {
                                            v.request(cmd);
                                        }
                                        cx.notify();
                                    })),
                            )
                        }),
                )
            })
    }
}
