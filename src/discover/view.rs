use super::{Channel, Filter, Murmur, Picker, Setting};
use crate::theme::icon;
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        h_flex,
        input::Input,
        v_flex,
    },
    div,
    prelude::*,
    px, uniform_list,
};

impl Picker {
    fn controls(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.pending.is_some();
        let tabs = [
            (Filter::All, "All"),
            (Filter::Public, "Public"),
            (Filter::Private, "Private"),
            (Filter::Archived, "Archived"),
        ];
        v_flex()
            .flex_shrink_0()
            .gap_3()
            .px_4()
            .pt_3()
            .pb_2()
            .child(
                Input::new(&self.search)
                    .cleanable(true)
                    .disabled(busy)
                    .prefix(Icon::new(I::Search).small())
                    .aria_label("Search channels (Ctrl+F)"),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .flex_wrap()
                            .children(tabs.into_iter().enumerate().map(|(i, (key, label))| {
                                Button::new(("channel-filter", i))
                                    .small()
                                    .ghost()
                                    .label(label)
                                    .tooltip(format!("{label} channels (Alt+{})", i + 1))
                                    .disabled(busy)
                                    .when(key == self.filter, ButtonVariants::primary)
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        v.discover_filter(key, w, cx);
                                    }))
                            })),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .flex_wrap()
                            .child(
                                Checkbox::new("hide-joined")
                                    .checked(self.options.hide_joined)
                                    .label("Hide joined")
                                    .disabled(busy)
                                    .tab_stop(true)
                                    .on_change(cx.listener(|v, _, _, cx| {
                                        v.discover_setting(Setting::Joined, cx);
                                    })),
                            )
                            .when(self.filter != Filter::Archived, |d| {
                                d.child(
                                    Checkbox::new("inc-archive")
                                        .checked(self.options.include_archived)
                                        .label("Include archived")
                                        .disabled(busy)
                                        .tab_stop(true)
                                        .on_change(cx.listener(|v, _, _, cx| {
                                            v.discover_setting(Setting::Archived, cx);
                                        })),
                                )
                            }),
                    ),
            )
    }

    fn metadata(c: &Channel, joined: bool) -> String {
        let mut details = vec![format!("#{}", c.item.slug)];
        if c.archived {
            details.push("Archived".into());
        }
        if c.private {
            details.push("Private".into());
        }
        if joined {
            details.push("Joined".into());
        }
        if let Some(n) = c.members {
            details.push(if n == 1 {
                "1 member".into()
            } else {
                format!("{n} members")
            });
        }
        if !c.purpose.is_empty() {
            details.push(c.purpose.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        details.join("  ·  ")
    }
    fn row(
        &self,
        i: usize,
        c: &Channel,
        joined: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let (glyph, label) = if c.archived {
            (I::Archive, "Details")
        } else if joined {
            (if c.private { I::Lock } else { I::Hash }, "Open")
        } else if c.joinable() {
            (I::Hash, "Join")
        } else {
            (I::Lock, "Restricted")
        };
        let id = c.item.id.clone();
        let selected = self.cursor == i;
        let can_open = (joined || c.archived || c.joinable()) && self.pending.is_none();
        h_flex()
            .id(("channel-row", i))
            .w_full()
            .h(px(67.))
            .px_3()
            .gap_3()
            .rounded_lg()
            .when(selected, |d| d.bg(cx.theme().sidebar_accent))
            .hover(|d| d.bg(cx.theme().accent))
            .child(
                h_flex()
                    .items_center()
                    .justify_center()
                    .rounded_lg()
                    .flex_shrink_0()
                    .size(px(36.))
                    .bg(cx.theme().muted)
                    .child(Icon::new(glyph).text_color(if selected {
                        cx.theme().primary
                    } else {
                        cx.theme().muted_foreground
                    })),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(c.item.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(Self::metadata(c, joined)),
                    ),
            )
            .child(
                Button::new(("channel-action", i))
                    .small()
                    .label(label)
                    .accessibility_label(format!("{label} {}", c.item.name))
                    .disabled(!can_open)
                    .when(!joined && c.joinable(), ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        cx.stop_propagation();
                        v.discover_open(&id, w, cx);
                    })),
            )
            .when(can_open, |d| {
                let room = c.item.id.clone();
                d.cursor_pointer().on_click(cx.listener(
                    move |v, e: &gpui_kit::ClickEvent, w, cx| {
                        if e.click_count() > 1 {
                            v.discover_open(&room, w, cx);
                        } else if let Some(p) = &mut v.discovery
                            && let Some(n) = p.rows.iter().position(|r| r.item.id == room)
                        {
                            p.cursor = n;
                            p.issue = None;
                            p.focus(w, cx);
                            cx.notify();
                        }
                    },
                ))
            })
    }

    fn list(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let len = self.rows.len();
        let more = self.more();
        let busy = self.busy();
        let loading = more && !busy && self.failure().is_none() && self.interactive();
        let key = self.search.entity_id();
        v_flex()
            .flex_1()
            .min_h_0()
            .px_3()
            .pb_1()
            .when(len > 0, |d| {
                d.child(
                    uniform_list(
                        "channel-catalog",
                        len,
                        cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                            if loading
                                && range.end.saturating_add(5) >= len
                                && v.discovery
                                    .as_ref()
                                    .is_some_and(|p| p.search.entity_id() == key)
                            {
                                v.discover_more(cx);
                            }
                            range
                                .filter_map(|i| {
                                    let p = v.discovery.as_ref()?;
                                    let c = p.rows.get(i)?;
                                    Some(p.row(
                                        i,
                                        c,
                                        v.browser.members.contains_key(&c.item.id),
                                        cx,
                                    ))
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .size_full(),
                )
            })
            .when(len == 0, |d| {
                d.child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .text_color(cx.theme().muted_foreground)
                        .child(Icon::new(I::Search).with_size(px(32.)))
                        .child(if busy {
                            "Looking for channels…"
                        } else if self.failure().is_some() {
                            "The list couldn’t load"
                        } else if more {
                            "No matches on these pages"
                        } else {
                            "No channels match these filters"
                        }),
                )
            })
    }

    fn status(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let failure = self.failure();
        let more = self.more();
        let len = self.rows.len();
        let label = if self.busy() {
            format!("Loading…  ·  {len} shown")
        } else if more {
            format!("{len} shown  ·  More available")
        } else if len == 1 {
            "1 channel".into()
        } else {
            format!("{len} channels")
        };
        h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .justify_between()
            .px_4()
            .py_2()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().child(label))
            .when_some(failure, |d, e| {
                d.child(div().text_color(cx.theme().danger).child(e)).child(
                    Button::new("retry-page")
                        .small()
                        .label("Retry")
                        .tooltip("Retry failed pages (Ctrl+R)")
                        .on_click(cx.listener(|v, _, _, cx| v.discover_retry(cx))),
                )
            })
            .when(more && failure.is_none(), |d| {
                d.child(
                    Button::new("more-channels")
                        .small()
                        .label("Load more")
                        .disabled(self.busy() || self.pending.is_some())
                        .on_click(cx.listener(|v, _, _, cx| v.discover_more(cx))),
                )
            })
            .when(!more && len > 0, |d| {
                d.child("↑ ↓  Select     Enter  Confirm")
            })
    }

    fn directory_header(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let team = app
            .teams
            .iter()
            .find(|t| t.id == self.team)
            .map_or_else(String::new, |t| t.name.clone());
        let creating = self.editor.is_some();
        let title = if creating {
            "Create channel"
        } else {
            "Browse channels"
        };
        let busy = self.pending.is_some();
        h_flex()
            .gap_2()
            .flex_shrink_0()
            .p_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                icon("close-directory", I::ArrowLeft, "Go back (Esc)")
                    .disabled(busy)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if creating {
                            v.close_creation(w, cx);
                        } else {
                            v.close_discovery(w, cx);
                        }
                    })),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_lg()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(team),
                    ),
            )
            .when(!creating, |d| {
                d.child(
                    icon("reload-directory", I::RefreshCw, "Refresh (F5)")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, _, cx| v.discover_reload(cx))),
                )
                .child(
                    Button::new("create-channel")
                        .primary()
                        .small()
                        .disabled(busy)
                        .icon(I::Plus)
                        .label(if compact { "Create" } else { "Create channel" })
                        .tooltip("New channel (Ctrl+N)")
                        .on_click(cx.listener(|v, _, w, cx| v.edit_creation(w, cx))),
                )
            })
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let creating = self.editor.is_some();
        let busy = self.pending.is_some();
        let message = if busy {
            Some(if creating {
                "Creating…"
            } else {
                "Joining…"
            })
        } else {
            self.issue
        };
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, gpui_kit::Styled::p_4)
            .child(
                v_flex()
                    .size_full()
                    .max_w(px(if creating { 600. } else { 800. }))
                    .max_h(px(790.))
                    .rounded_xl()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(self.directory_header(app, compact, cx))
                    .map(|d| {
                        if let Some(form) = &self.editor {
                            d.child(form.render(self, cx))
                        } else {
                            d.child(self.controls(cx))
                                .child(self.list(cx))
                                .child(self.status(cx))
                        }
                    })
                    .when_some(message, |d, s| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .px_4()
                                .py_2()
                                .text_sm()
                                .text_color(if busy {
                                    cx.theme().primary
                                } else {
                                    cx.theme().danger
                                })
                                .child(s),
                        )
                    }),
            )
    }
}
