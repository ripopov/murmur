use crate::Murmur;
use gpui_kit::{FollowMode, ListAlignment, ListOffset, ListState, div, list, prelude::*, px};
use gpui_kit::{
    Window,
    component::{Sizable, button::Button, h_flex},
};
use murmur_core::{Command, Direction, HistoryQuery, Page, Post};

/// Store the identities represented by GPUI's height cache. REST pages and
/// optimistic confirmations can insert rows on either side of the viewport.
pub struct History {
    state: ListState,
    pub reading: murmur_core::Reading,
    painted: std::rc::Rc<std::cell::RefCell<Vec<usize>>>,
    timer: Option<gpui_kit::Task<()>>,
    ready: bool,
    keys: Vec<String>,
    target: String,
    restore: Option<(String, f32)>,
}

impl Default for History {
    fn default() -> Self {
        let state = ListState::new(0, ListAlignment::Bottom, px(350.));
        state.set_follow_mode(FollowMode::Tail);
        Self {
            state,
            reading: murmur_core::Reading::default(),
            painted: std::rc::Rc::default(),
            timer: None,
            ready: false,
            keys: vec![],
            target: String::new(),
            restore: None,
        }
    }
}

impl History {
    pub fn new(cx: &Context<Murmur>, id: gpui_kit::EntityId) -> Self {
        let history = Self::default();
        let view = cx.weak_entity();
        history.state.set_scroll_handler(move |_, _, cx| {
            let weak = view.clone();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |v, cx| {
                    v.in_chat(id, Murmur::remember_position);
                    cx.notify();
                });
            });
        });
        history
    }
    pub const fn loaded(&self) -> bool {
        self.ready
    }
    pub fn target_post(&mut self, id: &str) {
        id.clone_into(&mut self.target);
    }
    pub fn is_target(&self, id: &str) -> bool {
        !id.is_empty() && self.target == id
    }
    pub fn sync(&mut self, rows: &[Post]) {
        self.painted.borrow_mut().clear();
        sync_rows(&self.state, &mut self.keys, rows);
        if let Some((id, offset)) = self.restore.take()
            && let Some(item_ix) = self.keys.iter().position(|k| k == &id)
        {
            self.pause();
            self.state.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(offset),
            });
        }
    }
    pub fn pause(&self) {
        self.state.pause_following_tail();
    }
    pub fn finish(&self) {
        self.state.set_follow_mode(FollowMode::Tail);
    }
    pub fn invalidate(&self) {
        self.state.remeasure();
    }
}
impl Murmur {
    pub fn history(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = self.composer.entity_id();
        let scheme = crate::theme::active(cx);
        // GPUI borrows the list exclusively while rendering its rows.
        // Capture the most recent pane width before entering that callback.
        let viewport = f32::from(self.scroll.state.viewport_bounds().size.width);
        let rows = list(
            self.scroll.state.clone(),
            cx.processor(move |this, index: usize, _, cx| {
                this.in_chat(id, |this| {
                    let Some(post) = this.timeline.rows.get(index) else {
                        return div().into_any();
                    };
                    let painted = this.scroll.painted.clone();
                    div()
                        .relative()
                        .w_full()
                        .when_some(this.day_change(post, index), |d, date| {
                            d.child(Self::date_line(date, cx))
                        })
                        .when(
                            !post.id.is_empty() && post.id == this.scroll.reading.boundary,
                            |d| d.child(Self::unread_line(cx)),
                        )
                        .child(this.post(post, index, viewport, cx))
                        .child(
                            gpui_kit::canvas(
                                |_, _, _| (),
                                move |bounds, (), w, _| {
                                    let viewport = w.content_mask().bounds;
                                    if lower_edge(
                                        bounds.bottom(),
                                        viewport.top(),
                                        viewport.bottom(),
                                    ) {
                                        painted.borrow_mut().push(index);
                                    }
                                },
                            )
                            .absolute()
                            .left_0()
                            .bottom_0()
                            .w_1()
                            .h(px(1.)),
                        )
                        .into_any()
                })
                .unwrap_or_else(|| div().into_any())
            }),
        )
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(crate::theme::color(scheme.chat.background))
            .text_color(crate::theme::color(
                scheme.colors.text.readable_on(scheme.chat.background),
            ))
            .when(self.bubbles() && scheme.chat.pattern_opacity > 0., |d| {
                d.child(crate::theme::wallpaper(scheme, false))
            })
            .child(rows)
    }
}

impl Murmur {
    pub fn connected(&mut self, reconnect: Option<bool>) {
        self.network.connected();
        if self.notice.starts_with("Disconnected") {
            self.notice = "";
        }
        if let Some(gap) = reconnect {
            if gap {
                self.request(Command::Teams(self.access_revision));
            }
            self.sync_preferences();
            self.request(Command::RefreshConfig);
            self.refresh_people();
            self.refresh_threads();
            self.refresh_scheduled();
            self.load_bookmarks();
            self.inspect_thread();
            if gap && !self.team.is_empty() {
                self.request(Command::Channels(self.access_revision, self.team.clone()));
            }
            if let Some(query) = self.tools.feed.query.clone() {
                self.collect(query);
            }
        }
        if !self.channel.is_empty() {
            self.refresh_history();
        }
    }
    pub fn load_history(&mut self, dir: Direction) {
        let command = self.timeline.request_in(&self.channel, &self.reply, dir);
        self.request(command);
    }
    pub fn refresh_history(&mut self) {
        let fallback = self
            .member()
            .filter(|m| m.unread > 0 && !self.scroll.ready)
            .map_or(Direction::Latest, |m| {
                Direction::Unread(if self.reply.is_empty() {
                    m.last_post
                } else {
                    m.last_viewed
                })
            });
        let direction = self
            .state
            .anchors
            .get(&self.slot())
            .map_or(fallback, |(post, _)| Direction::Around(post.clone()));
        self.load_history(direction);
    }
    pub fn history_received(&mut self, q: &HistoryQuery, page: Result<Page, &'static str>) {
        if !self.timeline.current(q) {
            return;
        }
        if let Ok(data) = &page {
            self.authors(&data.posts);
            if let Some(parent) = &data.parent {
                self.load_profiles([parent.author.clone()], false);
            }
            for p in &data.posts {
                self.state.reconcile(p);
            }
        }
        match self.timeline.apply(q, page) {
            Err(e) => {
                self.notice = e;
                if matches!(q.direction, Direction::Around(_) | Direction::Unread(_)) {
                    self.state.anchors.remove(&self.slot());
                    self.scroll.finish();
                    self.load_history(Direction::Latest);
                }
            }
            Ok(true) => {
                self.scroll.ready = true;
                if let Some(member) = self.member().cloned() {
                    self.scroll.reading.enter(&self.timeline.rows, &member);
                    if matches!(q.direction, Direction::Unread(_))
                        && !self.scroll.reading.boundary.is_empty()
                    {
                        self.scroll.restore = Some((self.scroll.reading.boundary.clone(), 0.));
                    }
                }
                if let Direction::Around(id) = &q.direction {
                    let offset = self.state.anchors.get(&self.slot()).map_or(0., |(_, y)| *y);
                    self.scroll.restore = Some((id.clone(), offset));
                }
                if !self.timeline.detached() {
                    self.state.cache(&self.slot(), &self.timeline.rows);
                }
                self.persist();
            }
            Ok(false) => {}
        }
    }
    pub fn reveal(&mut self, post: &Post, w: &mut Window, cx: &mut Context<Self>) {
        if self.resolve_archive_post(post, &post.root, w, cx) {
            return;
        }
        self.show_target(&post.channel, &post.root, &post.id, w, cx);
    }
    pub fn show_target(
        &mut self,
        channel: &str,
        root: &str,
        post: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.anchors.insert(
            murmur_core::Workspace::slot(channel, root),
            (post.to_owned(), 0.),
        );
        self.open_conversation(channel.into(), root.into(), w, cx);
        self.scroll.target = post.into();
        self.navigation = false;
    }
    fn remember_position(&mut self) {
        if self.channel.is_empty() {
            return;
        }
        let anchor = self.scroll.state.logical_scroll_top();
        let row = self.timeline.rows.get(anchor.item_ix);
        if self.scroll.state.is_following_tail() && !self.timeline.detached() {
            if self.state.anchors.remove(&self.slot()).is_some() {
                self.persist();
            }
        } else if let Some(post) = row
            && !post.id.is_empty()
        {
            self.state
                .anchors
                .insert(self.slot(), (post.id.clone(), anchor.offset_in_item.into()));
            self.persist();
        }
    }
    pub fn forward_buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .justify_center()
            .gap_1()
            .child(
                Button::new("newer")
                    .small()
                    .label("Load newer")
                    .on_click(self.listen(cx, |this, _, _, cx| {
                        if let Some(p) = this.timeline.rows.iter().rev().find(|p| !p.id.is_empty())
                        {
                            this.load_history(Direction::After(p.id.clone()));
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new("latest")
                    .small()
                    .label("Jump to latest")
                    .on_click(self.listen(cx, |this, _, _, cx| {
                        this.state.anchors.remove(&this.slot());
                        this.scroll.target.clear();
                        this.timeline.latest();
                        this.scroll.finish();
                        this.refresh_history();
                        cx.notify();
                    })),
            )
    }
}

// A bottom-aligned GPUI list uses an end sentinel for logical_scroll_top.
// Read actual row geometry at paint time, inside the list's content mask.
fn lower_edge(y: gpui_kit::Pixels, top: gpui_kit::Pixels, bottom: gpui_kit::Pixels) -> bool {
    y > top && y <= bottom
}
impl History {
    pub fn edges(&self) -> Vec<usize> {
        self.painted.borrow().clone()
    }
}
impl Murmur {
    pub fn chat_visible(&self, w: &Window) -> bool {
        if self.gallery.visible(w) {
            return false;
        }
        if self.in_window() {
            return true;
        }
        (!self.navigation || !crate::sidebar::compact(w))
            && !self.inbox.open
            && self.notifications.is_none()
            && self.manage.is_none()
            && self.burn.form.is_none()
            && !self.dialog_open()
            && !self.bookmarks.open
            && self.team_picker.is_none()
            && self.discovery.is_none()
            && self.archive.is_none()
            && self.chat_picker.is_none()
            && self.groups.is_none()
            && self.security.is_none()
            && self.network.panel.is_none()
            && self.appearance.is_none()
            && !self.drafts.open
            && !self.contacts.open()
            && self.tools.feed.query.is_none()
            && self.tools.forward.is_none()
            && self.schedule.form.is_none()
    }
    pub fn reading_visible(&self, w: &Window) -> bool {
        w.is_visible()
            && w.is_window_active()
            && (self.in_window() || self.foreground.get())
            && (self.panes.scoped
                || self
                    .dock_id()
                    .is_none_or(|id| self.panes.focused != Some(id)))
            && self.chat_visible(w)
            && self.scroll.ready
            && !self.timeline.loading()
            && self.scroll.restore.is_none()
    }
    pub fn observe_reads(&mut self, w: &Window, cx: &Context<Self>) {
        if !self.reading_visible(w) {
            self.scroll.timer = None;
            return;
        }
        if self.scroll.timer.is_some()
            || !self
                .member()
                .is_some_and(|m| m.unread > 0 || m.mentions > 0)
        {
            return;
        }
        let id = self.composer.entity_id();
        self.scroll.timer = Some(cx.spawn_in(w, async move |view, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            let _ = view.update_in(cx, |v, w, _| {
                v.in_chat(id, |v| {
                    v.scroll.timer = None;
                    if v.reading_visible(w)
                        && let Some(m) = v.member().cloned()
                    {
                        let edges = v.scroll.edges();
                        if let Some(cmd) = v.scroll.reading.visible(&v.timeline, &m, &edges) {
                            v.request(cmd);
                        }
                    }
                });
            });
        }));
    }
    pub fn mark_confirmed(&mut self, mark: &murmur_core::Mark, result: Result<i64, &'static str>) {
        let visible = self
            .scroll
            .edges()
            .iter()
            .any(|&i| self.timeline.rows.get(i).is_some_and(|p| p.id == mark.next));
        let current = self.scroll.reading.confirm(mark, result, visible);
        match result {
            Ok(at) => {
                if mark.thread.is_none() {
                    let changed = if mark.manual {
                        self.state.rewound.insert(mark.channel.clone())
                    } else {
                        mark.next.is_empty() && self.state.rewound.remove(&mark.channel)
                    };
                    if changed {
                        self.persist();
                    }
                }
                let member = match &mark.thread {
                    None => self.browser.members.get_mut(&mark.channel),
                    Some((team, id)) if team == &self.team && id == &self.reply => {
                        self.inbox.active.as_mut().map(|t| &mut t.state)
                    }
                    _ => None,
                };
                if let Some(m) = member {
                    m.last_viewed = if mark.manual {
                        at
                    } else {
                        at.max(m.last_viewed)
                    };
                    if mark.next.is_empty() && m.last_post <= mark.time {
                        m.unread = 0;
                        m.mentions = 0;
                    }
                }
                if mark.manual && current {
                    self.notice = "Marked unread";
                    self.scroll.invalidate();
                }
                if mark.thread.is_some() {
                    self.refresh_threads();
                    self.inspect_thread();
                } else {
                    self.request(Command::Unread(mark.channel.clone()));
                }
            }
            Err(error) => {
                if mark.manual {
                    self.notice = error;
                } else if self.channel == mark.channel
                    && mark.thread.as_ref().map_or("", |(_, id)| id.as_str()) == self.reply
                {
                    self.scroll.ready = false;
                    self.notice = "Read position not synced. Refresh to retry.";
                }
            }
        }
    }
    fn unread_line(cx: &Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::component::ActiveTheme as _;
        let color = crate::theme::server_colors(cx).map_or(cx.theme().primary, |p| {
            crate::theme::color(p.new_message_separator.readable_on(p.center_channel_bg))
        });
        let rule = || div().flex_1().h(px(1.)).bg(color);
        h_flex()
            .w_full()
            .gap_3()
            .py_2()
            .text_xs()
            .text_color(color)
            .child(rule())
            .child("New messages")
            .child(rule())
    }
}

pub fn sync_rows(state: &ListState, keys: &mut Vec<String>, rows: &[Post]) {
    sync_keys(state, keys, rows, Post::key);
}

pub fn sync_keys<Row>(
    state: &ListState,
    keys: &mut Vec<String>,
    rows: &[Row],
    key_of: fn(&Row) -> &str,
) {
    let start = keys
        .iter()
        .zip(rows)
        .take_while(|(k, p)| **k == key_of(p))
        .count();
    if start == keys.len() && start == rows.len() {
        return;
    }
    let tail = keys[start..]
        .iter()
        .rev()
        .zip(rows[start..].iter().rev())
        .take_while(|(k, p)| **k == key_of(p))
        .count();
    let follow = state.is_following_tail();
    let anchor = state.logical_scroll_top();
    let old_key = keys.get(anchor.item_ix);
    let end = rows.len() - tail;
    state.splice(start..keys.len() - tail, end - start);
    if follow {
        state.set_follow_mode(FollowMode::Tail);
    } else if let Some(key) = old_key
        && let Some(item_ix) = rows.iter().position(|p| key_of(p) == key)
    {
        state.scroll_to(ListOffset { item_ix, ..anchor });
    }
    keys.splice(
        start..keys.len() - tail,
        rows[start..end].iter().map(|p| key_of(p).to_owned()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::outgoing;
    #[test]
    fn only_a_painted_bottom_inside_the_mask_counts() {
        assert!(!lower_edge(px(10.), px(10.), px(110.)));
        assert!(lower_edge(px(110.), px(10.), px(110.)));
        assert!(!lower_edge(px(111.), px(10.), px(110.)));
        assert!(!lower_edge(px(7.), px(10.), px(110.)));
    }
    fn post(id: &str) -> Post {
        let mut p = outgoing(
            "channel".into(),
            "user".into(),
            String::new(),
            String::new(),
        );
        id.clone_into(&mut p.id);
        p
    }
    #[test]
    fn restore_existing_anchor_even_when_count_is_unchanged() {
        let mut history = History::default();
        let data = [post("a"), post("b"), post("c")];
        history.sync(&data);
        history.restore = Some(("b".into(), 12.));
        history.sync(&data);
        assert_eq!(history.state.logical_scroll_top().item_ix, 1);
        assert_eq!(history.state.logical_scroll_top().offset_in_item, px(12.));
    }
    #[test]
    fn prepend_and_append_preserve_reader() {
        let mut history = History::default();
        history.sync(&[post("b"), post("c")]);
        assert_eq!(history.state.item_count(), 2);
        history.state.scroll_to(ListOffset {
            item_ix: 1,
            offset_in_item: px(8.),
        });
        history.sync(&[post("a"), post("b"), post("c"), post("d")]);
        let anchor = history.state.logical_scroll_top();
        assert_eq!(anchor.item_ix, 2);
        assert_eq!(anchor.offset_in_item, px(8.));
        history.sync(&[post("a"), post("c"), post("d")]);
        assert_eq!(history.state.logical_scroll_top().item_ix, 1);
    }
}
