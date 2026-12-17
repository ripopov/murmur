use crate::Murmur;
use gpui_kit::{FollowMode, ListAlignment, ListOffset, ListState, div, list, prelude::*, px};
use murmur_core::Post;

/// Store the identities represented by GPUI's height cache. REST pages and
/// optimistic confirmations can insert rows on either side of the viewport.
pub struct History {
    state: ListState,
    keys: Vec<String>,
}

impl Default for History {
    fn default() -> Self {
        let state = ListState::new(0, ListAlignment::Bottom, px(350.));
        state.set_follow_mode(FollowMode::Tail);
        Self {
            state,
            keys: vec![],
        }
    }
}

impl History {
    pub fn sync(&mut self, rows: &[Post]) {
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
