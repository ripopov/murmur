use super::{Move, Murmur, Panel};
use crate::{message::reactions, theme::icon, timestamp};
use gpui_kit::{
    ClipboardItem, FontWeight,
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
use murmur_core::{Post, Profile};

impl Panel {
    fn heading(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let topic = self.reader.topic();
        let name = topic.map_or_else(|| "Archived history".into(), |t| t.item.name.clone());
        let subtitle = topic.map_or_else(
            || {
                if self.reader.loading() {
                    "Checking channel access".into()
                } else {
                    "History unavailable".into()
                }
            },
            |t| {
                format!(
                    "{}  ·  #{}",
                    if t.private {
                        "Private channel"
                    } else {
                        "Public channel"
                    },
                    t.item.slug
                )
            },
        );
        let busy = self.reader.loading();
        h_flex()
            .flex_shrink_0()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                icon("close-archive", I::ArrowLeft, "Go back (Esc)")
                    .on_click(cx.listener(|v, _, w, cx| v.archive_back(w, cx))),
            )
            .child(Icon::new(I::Archive).text_color(cx.theme().primary))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_lg()
                            .child(name),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(subtitle),
                    ),
            )
            .child(
                icon("reload-archive", I::RefreshCw, "Refresh history (F5)")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, _, cx| v.archive_move(Move::Reload, cx))),
            )
            .child(
                icon("archive-details", I::Info, "Channel details (Ctrl+I)")
                    .disabled(topic.is_none())
                    .on_click(cx.listener(|v, _, w, cx| v.archive_details(w, cx))),
            )
    }
    fn info(
        &self,
        p: &Post,
        i: usize,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let profile = app.contacts.people.get(&p.author);
        let hook = p.presentation.as_ref().filter(|a| a.webhook);
        let user = hook
            .and_then(|h| h.username(&app.config))
            .map(str::to_owned)
            .or_else(|| profile.map(Profile::display))
            .unwrap_or_else(|| "Member".into());
        let role = hook
            .map(|_| "Webhook")
            .or_else(|| profile.and_then(|u| u.role.label()));
        let link = self
            .reader
            .team()
            .and_then(|id| app.teams.iter().find(|t| t.id == id))
            .and_then(|t| {
                murmur_core::forward::permalink(&app.config.site_url, &t.slug, &p.id)
                    .or_else(|| p.permalink(&app.host, &t.slug))
            });
        h_flex()
            .min_w_0()
            .gap_2()
            .flex_wrap()
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(user),
            )
            .when_some(role, |d, s| d.child(crate::profiles::role_badge(s, cx)))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(timestamp(p.time)),
            )
            .when(p.edited > 0, |d| d.child(div().text_xs().child("Edited")))
            .when(p.pinned, |d| d.child(Icon::new(I::Pin).small()))
            .when(!p.root.is_empty(), |d| {
                let id = p.root.clone();
                d.child(
                    Button::new(("archive-reply", i))
                        .small()
                        .ghost()
                        .label("View parent")
                        .on_click(cx.listener(move |v, _, _, cx| v.archive_jump(&id, cx))),
                )
            })
            .when_some(link.filter(|_| !p.protected()), |d, url| {
                d.child(
                    icon(("archive-copy", i), I::Link, "Copy message link")
                        .small()
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                        })),
                )
            })
    }
    fn row(
        &self,
        p: &Post,
        i: usize,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let focus = p.id == self.reader.focus();
        let system = p.kind.starts_with("system_") && p.files.is_empty() && !p.body.is_empty();
        v_flex()
            .w_full()
            .px_5()
            .py_2()
            .when(focus, |d| d.bg(cx.theme().sidebar_accent))
            .when(system, |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(Icon::new(I::Info).small())
                        .child(div().min_w_0().flex_1().child(app.body(p, cx))),
                )
            })
            .when(!system, |d| {
                d.child(
                    h_flex()
                        .gap_3()
                        .items_start()
                        .child(app.post_avatar(p, 36., cx))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(self.info(p, i, app, cx))
                                .child(app.rich_post(p, true, cx))
                                .when(!p.reactions.is_empty(), |d| {
                                    d.child(h_flex().gap_1().flex_wrap().children(
                                        reactions(p).into_iter().map(|(name, users)| {
                                            h_flex()
                                                .gap_1()
                                                .rounded_md()
                                                .bg(cx.theme().muted)
                                                .px_2()
                                                .py_1()
                                                .text_sm()
                                                .child(app.glyph(name, 16.))
                                                .child(users.len().to_string())
                                        }),
                                    ))
                                }),
                        ),
                )
            })
    }
    fn feed(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.reader.loading();
        if self.rows().is_empty() {
            return v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .gap_3()
                .p_4()
                .child(Icon::new(I::Archive).with_size(px(32.)))
                .child(self.reader.failure().unwrap_or(if busy {
                    "Loading history…"
                } else {
                    "This archive has no messages."
                }))
                .when(self.reader.failure().is_some(), |d| {
                    d.child(
                        Button::new("retry-archive")
                            .label("Retry")
                            .primary()
                            .small()
                            .on_click(cx.listener(|v, _, _, cx| v.archive_move(Move::Reload, cx))),
                    )
                })
                .into_any_element();
        }
        list(
            self.state.clone(),
            cx.processor(|v, i, _, cx| {
                let Some(panel) = &v.archive else {
                    return div().into_any_element();
                };
                let Some(p) = panel.rows().get(i) else {
                    return div().into_any_element();
                };
                panel.row(p, i, v, cx).into_any_element()
            }),
        )
        .flex_1()
        .w_full()
        .into_any_element()
    }
    fn footer(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.reader.loading();
        let controls = [
            (
                Move::Older,
                self.reader.older(),
                "Older",
                "Load earlier messages (Ctrl+Page Up)",
            ),
            (
                Move::Newer,
                self.reader.newer(),
                "Newer",
                "Load newer messages (Ctrl+Page Down)",
            ),
            (
                Move::Latest,
                self.reader.newer() || !self.reader.focus().is_empty(),
                "Latest",
                "Latest messages (Ctrl+End)",
            ),
        ];
        h_flex()
            .flex_wrap()
            .flex_shrink_0()
            .px_4()
            .py_3()
            .gap_3()
            .justify_between()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(Icon::new(I::Lock).small())
                    .child(if busy {
                        "Loading…"
                    } else if compact {
                        "Archived · Read only"
                    } else {
                        "This channel is archived. Messages are read-only."
                    }),
            )
            .child(h_flex().gap_2().children(
                controls.into_iter().enumerate().filter(|(_, c)| c.1).map(
                    |(i, (motion, _, text, tip))| {
                        Button::new(("archive-move", i))
                            .small()
                            .label(text)
                            .tooltip(tip)
                            .disabled(busy)
                            .on_click(cx.listener(move |v, _, _, cx| v.archive_move(motion, cx)))
                    },
                ),
            ))
    }
    pub fn render(
        &self,
        _app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, gpui_kit::Styled::p_4)
            .child(
                v_flex()
                    .size_full()
                    .max_w(px(980.))
                    .rounded_xl()
                    .overflow_hidden()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(self.heading(cx))
                    .child(self.feed(cx))
                    .child(self.footer(compact, cx)),
            )
    }
}
