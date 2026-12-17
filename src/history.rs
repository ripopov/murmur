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
            keys: vec![],
            target: String::new(),
            restore: None,
        }
    }
}

impl History {
    pub fn new(cx: &Context<Murmur>) -> Self {
        let history = Self::default();
        let view = cx.weak_entity();
        history.state.set_scroll_handler(move |_, _, cx| {
            let weak = view.clone();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |v, _| v.remember_position());
            });
        });
        history
    }
    pub fn is_target(&self, id: &str) -> bool {
        !id.is_empty() && self.target == id
    }
    pub fn sync(&mut self, rows: &[Post]) {
        self.sync_items(rows);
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
    fn sync_items(&mut self, rows: &[Post]) {
        let start = self
            .keys
            .iter()
            .zip(rows)
            .take_while(|(k, p)| **k == p.key())
            .count();
        if start == self.keys.len() && start == rows.len() {
            return;
        }
        let tail = self.keys[start..]
            .iter()
            .rev()
            .zip(rows[start..].iter().rev())
            .take_while(|(k, p)| **k == p.key())
            .count();
        let follow = self.state.is_following_tail();
        let anchor = self.state.logical_scroll_top();
        let old_key = self.keys.get(anchor.item_ix);
        let end = rows.len() - tail;
        self.state
            .splice(start..self.keys.len() - tail, end - start);
        if follow {
            self.finish();
        } else if let Some(key) = old_key
            && let Some(item_ix) = rows.iter().position(|p| p.key() == key)
        {
            self.state.scroll_to(ListOffset { item_ix, ..anchor });
        }
        self.keys.splice(
            start..self.keys.len() - tail,
            rows[start..end].iter().map(|p| p.key().to_owned()),
        );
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
        list(
            self.scroll.state.clone(),
            cx.processor(|this, index: usize, _, cx| {
                let Some(post) = this.timeline.rows.get(index) else {
                    return div().into_any();
                };
                div()
                    .w_full()
                    .py_1()
                    .child(this.post(post, index, cx))
                    .into_any()
            }),
        )
        .flex_1()
        .w_full()
    }
}

impl Murmur {
    pub fn connected(&mut self, resumed: bool) {
        if self.notice.starts_with("Disconnected") {
            self.notice = "";
        }
        if resumed {
            self.sync_preferences();
            self.refresh_people();
            if !self.team.is_empty() {
                self.request(Command::Channels(self.team.clone()));
            }
            if let Some(query) = self.tools.query.clone() {
                self.collect(query);
            }
        }
        if !self.channel.is_empty() {
            self.refresh_history();
        }
    }
    pub fn load_history(&mut self, dir: Direction) {
        let command = self.timeline.request(&self.channel, dir);
        self.request(command);
    }
    pub fn refresh_history(&mut self) {
        let direction = self
            .state
            .anchors
            .get(&self.channel)
            .map_or(Direction::Latest, |(post, _)| {
                Direction::Around(post.clone())
            });
        self.load_history(direction);
    }
    pub fn history_received(&mut self, q: &HistoryQuery, page: Result<Page, &'static str>) {
        if !self.timeline.current(q) {
            return;
        }
        if let Ok(data) = &page {
            self.authors(&data.posts);
            for p in &data.posts {
                self.state.reconcile(p);
            }
        }
        match self.timeline.apply(q, page) {
            Err(e) => {
                self.notice = e;
                if matches!(q.direction, Direction::Around(_)) {
                    self.state.anchors.remove(&self.channel);
                    self.scroll.finish();
                    self.load_history(Direction::Latest);
                }
            }
            Ok(true) => {
                if let Direction::Around(id) = &q.direction {
                    let offset = self
                        .state
                        .anchors
                        .get(&self.channel)
                        .map_or(0., |(_, y)| *y);
                    self.scroll.restore = Some((id.clone(), offset));
                }
                if !self.timeline.detached() {
                    self.state.cache(&self.channel, &self.timeline.rows);
                }
                self.persist();
            }
            Ok(false) => {}
        }
    }
    pub fn reveal(&mut self, post: &Post, w: &mut Window, cx: &mut Context<Self>) {
        self.state
            .anchors
            .insert(post.channel.clone(), (post.id.clone(), 0.));
        self.channel(post.channel.clone(), w, cx);
        self.scroll.target.clone_from(&post.id);
        self.navigation = false;
    }
    fn remember_position(&mut self) {
        if self.channel.is_empty() {
            return;
        }
        let anchor = self.scroll.state.logical_scroll_top();
        let row = self.timeline.rows.get(anchor.item_ix);
        if self.scroll.state.is_following_tail() && !self.timeline.detached() {
            if self.state.anchors.remove(&self.channel).is_some() {
                self.persist();
            }
        } else if let Some(post) = row
            && !post.id.is_empty()
        {
            self.state.anchors.insert(
                self.channel.clone(),
                (post.id.clone(), anchor.offset_in_item.into()),
            );
            self.persist();
        }
    }
    pub fn forward_buttons(cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .justify_center()
            .gap_1()
            .child(
                Button::new("newer")
                    .small()
                    .label("Load newer")
                    .on_click(cx.listener(|this, _, _, cx| {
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
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.anchors.remove(&this.channel);
                        this.scroll.target.clear();
                        this.timeline.latest();
                        this.scroll.finish();
                        this.refresh_history();
                        cx.notify();
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::outgoing;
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
