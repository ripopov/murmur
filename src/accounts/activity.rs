//! Window-level Activity. Every action retains its source session, including
//! when two servers happen to use the same channel or post identifiers.
use super::{Accounts, Murmur};
use crate::theme::icon;
use gpui_kit::{
    App, Entity, Focusable, FontWeight, KeystrokeEvent, ScrollStrategy, UniformListScrollHandle,
    Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px, uniform_list,
};
use murmur_core::activity::{Entry, Key, Sources, Target};
use std::cmp::Reverse;

struct Row {
    tab: Entity<Murmur>,
    data: Entry,
    label: String,
    rank: u8,
}
impl Row {
    fn id(&self) -> (gpui_kit::EntityId, Key) {
        (self.tab.entity_id(), self.data.target.key.clone())
    }
    fn labels(&self) -> (String, String, String) {
        let row = &self.data;
        let title = if row.summary.is_empty() {
            row.name.clone()
        } else {
            row.summary.clone()
        };
        let mut label = if row.thread() {
            format!("{}  /  {}", row.name, self.label)
        } else {
            self.label.clone()
        };
        if row.muted {
            label.push_str("  ·  Muted");
        }
        let badge = if row.mentions > 0 {
            format!(
                "@ {}   ·   {} unread",
                row.mentions,
                row.unread.max(row.mentions)
            )
        } else {
            format!("{} unread", row.unread)
        };
        (title, label, badge)
    }
    const fn symbol(&self) -> I {
        if self.data.thread() {
            I::MessagesSquare
        } else if self.data.direct {
            I::AtSign
        } else {
            I::Hash
        }
    }
}
type Batch = Vec<(Entity<Murmur>, Vec<Target>)>;

pub(super) struct Panel {
    accounts: Vec<Entity<Murmur>>,
    input: Entity<InputState>,
    sources: Sources,
    read_threads: bool,
    mentions: bool,
    cursor: Option<(gpui_kit::EntityId, Key)>,
    scroll: UniformListScrollHandle,
    confirmation: Option<Batch>,
}
impl Panel {
    fn reset(&mut self) {
        self.cursor = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
    fn matches(&self, row: &Entry, query: &str, label: &str) -> bool {
        (!self.mentions || row.mentions > 0)
            && (self.read_threads || row.unread())
            && (query.is_empty()
                || row.name.to_lowercase().contains(query)
                || row.summary.to_lowercase().contains(query)
                || label.to_lowercase().contains(query))
    }
    fn rows(&self, cx: &App) -> Vec<Row> {
        let query = self.input.read(cx).value().trim().to_lowercase();
        let mut rows = vec![];
        for tab in &self.accounts {
            let v = tab.read(cx);
            let name = v.contacts.people.username(&v.me);
            for row in v.overview.snapshot.rows.values() {
                let manual = v.state.rewound.contains(&row.target.key.channel);
                let Some(rank) = row.rank(self.sources, manual) else {
                    continue;
                };
                let team = v
                    .teams
                    .iter()
                    .find(|t| t.id == row.target.team)
                    .map_or("Direct messages", |t| t.name.as_str());
                let label = format!("{team}  ·  @{name}  ·  {}", v.host);
                if self.matches(row, &query, &label) {
                    rows.push(Row {
                        tab: tab.clone(),
                        data: row.clone(),
                        label,
                        rank,
                    });
                }
            }
        }
        // Stable ties retain the account order and the source's ordered keys.
        rows.sort_by_key(|r| (r.rank, Reverse(r.data.target.time.max(0))));
        rows
    }
    fn select(&mut self, rows: &[Row], up: bool) {
        if rows.is_empty() {
            return;
        }
        let current = self
            .cursor
            .as_ref()
            .and_then(|id| rows.iter().position(|r| &r.id() == id));
        let end = rows.len() - 1;
        let next = if up {
            current.map_or(end, |i| i.saturating_sub(1))
        } else {
            current.map_or(0, |i| (i + 1).min(end))
        };
        self.cursor = Some(rows[next].id());
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
    }
}

impl Accounts {
    pub(super) fn open_activity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(active) = self.tabs.get(self.active) else {
            return;
        };
        let sources = active.read(cx).state.sources;
        w.blur(cx);
        let input = cx.new(|cx| {
            InputState::new(w, cx).placeholder("Filter by team, conversation or account")
        });
        cx.subscribe(&input, |this, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change)
                && let Some(p) = &mut this.activity
            {
                p.reset();
                cx.notify();
            }
        })
        .detach();
        let visible = self.visible(cx);
        self.activity = Some(Panel {
            accounts: visible.iter().map(|&i| self.tabs[i].clone()).collect(),
            input,
            sources,
            mentions: false,
            read_threads: false,
            cursor: None,
            scroll: UniformListScrollHandle::new(),
            confirmation: None,
        });
        for i in visible {
            self.tabs[i].update(cx, |v, cx| {
                v.foreground.set(false);
                v.cover_private();
                v.cancel_recording();
                v.stop_playback();
                if !v.me.is_empty() {
                    v.save(cx);
                    v.start_overview();
                }
            });
        }
        cx.notify();
    }
    pub(super) fn close_activity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.activity.take().is_none() {
            return;
        }
        w.blur(cx);
        for (i, tab) in self.tabs.iter().enumerate() {
            tab.update(cx, |v, cx| {
                v.overview.open = false;
                v.foreground.set(i == self.active);
                if i == self.active && !v.channel.is_empty() {
                    v.composer.read(cx).focus_handle(cx).focus(w, cx);
                }
            });
        }
        cx.notify();
    }
    fn reload_activity(&self, more: bool, cx: &mut Context<Self>) {
        for tab in self.activity.iter().flat_map(|p| &p.accounts) {
            tab.update(cx, |v, _| v.reload_overview(more));
        }
        cx.notify();
    }
    fn visit(
        &mut self,
        tab: &Entity<Murmur>,
        target: &Target,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(i) = self.tabs.iter().position(|t| t == tab) else {
            return;
        };
        self.select(i, w, cx);
        tab.update(cx, |v, cx| v.visit_activity(target, w, cx));
    }
    fn ask_read(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.activity.as_mut() else {
            return;
        };
        let mut batch = Batch::new();
        for row in p.rows(cx).into_iter().filter(|r| r.data.unread()) {
            if let Some((_, targets)) = batch.iter_mut().find(|(t, _)| *t == row.tab) {
                targets.push(row.data.target);
            } else {
                batch.push((row.tab, vec![row.data.target]));
            }
        }
        if !batch.is_empty() {
            w.blur(cx);
            p.confirmation = Some(batch);
            cx.notify();
        }
    }
    fn confirm_read(&mut self, accept: bool, cx: &mut Context<Self>) {
        if let Some(batch) = self.activity.as_mut().and_then(|p| p.confirmation.take())
            && accept
        {
            for (tab, targets) in batch {
                if self.tabs.contains(&tab) {
                    tab.update(cx, |v, _| v.read_overview(targets));
                }
            }
        }
        cx.notify();
    }
    pub(super) fn activity_shortcut(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = &mut self.activity else {
            return;
        };
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        match key {
            "escape" if p.confirmation.is_some() => self.confirm_read(false, cx),
            "escape" => self.close_activity(w, cx),
            "a" if m.control && m.shift => self.close_activity(w, cx),
            _ if p.confirmation.is_some() => return,
            "f5" => self.reload_activity(false, cx),
            "f" if m.control => p.input.read(cx).focus_handle(cx).focus(w, cx),
            "up" | "down" => {
                let rows = p.rows(cx);
                p.select(&rows, key == "up");
            }
            "enter" | "return" => {
                let rows = p.rows(cx);
                let picked = p
                    .cursor
                    .as_ref()
                    .map_or_else(|| rows.first(), |id| rows.iter().find(|r| &r.id() == id));
                if let Some(row) = picked {
                    self.visit(&row.tab, &row.data.target, w, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }

    fn toggle_activity(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(p) = &mut self.activity else {
            return;
        };
        let flag = match index {
            0 => &mut p.sources.following,
            1 => &mut p.sources.channels,
            2 => &mut p.sources.muted,
            3 => &mut p.read_threads,
            _ => &mut p.mentions,
        };
        *flag = !*flag;
        p.reset();
        if let Some(active) = self.tabs.get(self.active) {
            active.update(cx, |v, _| {
                v.state.sources = p.sources;
                v.persist();
            });
        }
        cx.notify();
    }

    fn activity_row(
        r: &Row,
        i: usize,
        picked: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let tab = r.tab.clone();
        let target = r.data.target.clone();
        let source = tab.clone();
        let mark = target.clone();
        let row = &r.data;
        let (title, label, badge) = r.labels();
        let tint = if row.unread() {
            cx.theme().primary
        } else {
            cx.theme().muted_foreground
        };
        h_flex()
            .h(px(72.))
            .w_full()
            .px_3()
            .gap_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(picked, |b| b.bg(cx.theme().sidebar_accent))
            .child(
                h_flex()
                    .id(("activity-row", i))
                    .min_w_0()
                    .flex_1()
                    .gap_3()
                    .cursor_pointer()
                    .py_2()
                    .px_2()
                    .rounded_md()
                    .hover(|b| b.bg(cx.theme().accent))
                    .child(
                        h_flex()
                            .size(px(38.))
                            .rounded_lg()
                            .flex_shrink_0()
                            .bg(cx.theme().muted)
                            .justify_center()
                            .text_color(tint)
                            .child(Icon::new(r.symbol()).with_size(px(19.))),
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
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(label),
                            ),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .gap_1()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .when(target.time > 0, |v| v.child(crate::timestamp(target.time)))
                            .when(row.unread(), |v| {
                                v.child(div().text_color(tint).child(badge))
                            }),
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.visit(&tab, &target, w, cx))),
            )
            .child(div().w(px(32.)).when(row.unread(), |b| {
                b.child(
                    icon(("activity-read", i), I::Check, "Mark read")
                        .small()
                        .disabled(source.read(cx).overview.busy())
                        .on_click(cx.listener(move |_, _, _, cx| {
                            source.update(cx, |v, _| v.read_overview(vec![mark.clone()]));
                            cx.notify();
                        })),
                )
            }))
    }

    fn activity_confirm(batch: &Batch, cx: &Context<Self>) -> impl IntoElement + use<> {
        let count: usize = batch.iter().map(|(_, t)| t.len()).sum();
        v_flex()
            .size_full()
            .justify_center()
            .items_center()
            .p_5()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(480.))
                    .gap_4()
                    .rounded_lg()
                    .bg(cx.theme().muted)
                    .p_5()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .child("Mark selected activity read?"),
                    )
                    .child(format!(
                        "Apply this change to {count} unread {} across {} {}.",
                        if count == 1 { "item" } else { "items" },
                        batch.len(),
                        if batch.len() == 1 {
                            "account"
                        } else {
                            "accounts"
                        }
                    ))
                    .children(batch.iter().map(|(tab, items)| {
                        let v = tab.read(cx);
                        div()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{}  ·  @{}  ·  {}",
                                items.len(),
                                v.contacts.people.username(&v.me),
                                v.host
                            ))
                    }))
                    .child(
                        h_flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("activity-no")
                                    .label("Cancel")
                                    .on_click(cx.listener(|v, _, _, cx| v.confirm_read(false, cx))),
                            )
                            .child(
                                Button::new("activity-yes")
                                    .primary()
                                    .label(format!("Mark {count} read"))
                                    .on_click(cx.listener(|v, _, _, cx| v.confirm_read(true, cx))),
                            ),
                    ),
            )
    }

    fn activity_filters(p: &Panel, cx: &Context<Self>) -> impl IntoElement + use<> {
        let flags = [
            ("Following", p.sources.following),
            ("Channels", p.sources.channels),
            ("Muted", p.sources.muted),
            ("Read threads", p.read_threads),
            ("Mentions only", p.mentions),
        ];
        h_flex()
            .flex_wrap()
            .gap_2()
            .children(flags.into_iter().enumerate().map(|(i, (label, flag))| {
                Button::new(("activity-filter", i))
                    .small()
                    .label(label)
                    .when(flag, |b| b.primary().icon(I::Check))
                    .disabled(i == 3 && !p.sources.following)
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_activity(i, cx)))
            }))
    }
    fn activity_header(
        p: &Panel,
        count: usize,
        busy: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .gap_3()
            .p_4()
            .bg(crate::theme::panel(cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Icon::new(I::Activity)
                            .text_color(cx.theme().primary)
                            .with_size(px(22.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .child("Activity"),
                    )
                    .child(
                        Button::new("activity-all")
                            .small()
                            .label(format!("Mark shown read ({count})"))
                            .icon(I::CheckCheck)
                            .disabled(busy || count == 0)
                            .on_click(cx.listener(|v, _, w, cx| v.ask_read(w, cx))),
                    )
                    .child(
                        icon("activity-refresh", I::RefreshCw, "Refresh (F5)")
                            .disabled(busy)
                            .on_click(cx.listener(|v, _, _, cx| v.reload_activity(false, cx))),
                    )
                    .child(
                        icon("activity-close", I::X, "Close (Esc)")
                            .on_click(cx.listener(|v, _, w, cx| v.close_activity(w, cx))),
                    ),
            )
            .child(Input::new(&p.input).cleanable(true))
            .child(Self::activity_filters(p, cx))
    }

    pub(super) fn activity_view(p: &Panel, cx: &Context<Self>) -> impl IntoElement + use<> {
        if let Some(batch) = &p.confirmation {
            return Self::activity_confirm(batch, cx).into_any_element();
        }
        let busy = p.accounts.iter().any(|t| t.read(cx).overview.busy());
        let more = p.accounts.iter().any(|t| t.read(cx).overview.snapshot.more);
        let rows = p.rows(cx);
        let count = rows.iter().filter(|r| r.data.unread()).count();
        let cursor = p.cursor.clone();
        let accounts = p
            .accounts
            .iter()
            .filter(|t| !t.read(cx).me.is_empty())
            .count();
        let total = rows.len();
        let status = if busy {
            "Updating…".to_owned()
        } else {
            format!(
                "{total} results  ·  {accounts} account{}",
                if accounts == 1 { "" } else { "s" }
            )
        };
        v_flex()
            .size_full()
            .child(Self::activity_header(p, count, busy, cx))
            .children(p.accounts.iter().filter_map(|tab| {
                let v = tab.read(cx);
                let message = v.overview.issue.unwrap_or(&v.overview.message);
                (!message.is_empty()).then(|| {
                    div().px_4().py_2().text_sm().child(format!(
                        "@{}  ·  {message}",
                        v.contacts.people.username(&v.me)
                    ))
                })
            }))
            .when(total == 0, |d| {
                d.child(
                    v_flex()
                        .items_center()
                        .justify_center()
                        .flex_1()
                        .gap_3()
                        .text_color(cx.theme().muted_foreground)
                        .child(Icon::new(I::Inbox).with_size(px(36.)))
                        .child(if busy {
                            "Checking your accounts…"
                        } else {
                            "No activity matches these filters"
                        }),
                )
            })
            .when(total != 0, |d| {
                d.child(
                    uniform_list(
                        "activity-items",
                        total,
                        cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                            range
                                .filter_map(|i| {
                                    rows.get(i).map(|row| {
                                        let selected =
                                            cursor.as_ref().is_some_and(|id| *id == row.id());
                                        Self::activity_row(row, i, selected, cx)
                                    })
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&p.scroll)
                    .size_full()
                    .min_h_0()
                    .flex_1(),
                )
            })
            .child(
                h_flex()
                    .h(px(44.))
                    .flex_shrink_0()
                    .px_4()
                    .gap_2()
                    .bg(crate::theme::panel(cx))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(div().flex_1().child(status))
                    .when(more, |d| {
                        d.child(
                            Button::new("activity-more")
                                .label("Load more threads")
                                .small()
                                .disabled(busy)
                                .on_click(cx.listener(|v, _, _, cx| v.reload_activity(true, cx))),
                        )
                    })
                    .child("Ctrl+F  Filter    ↑↓  Select    Enter  Open"),
            )
            .into_any_element()
    }
}
