//! Interactive messages use the originating account and composer even when
//! presented inside a docked thread or a detached native window.
mod images;
mod preview;
mod select;
mod view;

use crate::Murmur;
use gpui_kit::{Context, EntityId, WeakEntity, Window};
use murmur_core::{Command, CommandReply, integration::Action, transfer::Id};
use std::collections::HashMap;

struct Pending {
    pane: EntityId,
    channel: String,
    post: String,
    rollback: Option<(WeakEntity<select::Field>, String)>,
}

#[derive(Default)]
pub struct Interactions {
    pending: HashMap<Id, Pending>,
    search: Option<select::Search>,
    images: images::Images,
    folded: std::collections::HashSet<String>,
    confirm: Option<String>,
}

impl Interactions {
    fn busy(&self, post: &str) -> bool {
        self.pending.values().any(|p| p.post == post)
    }
}

impl Murmur {
    fn contains_action(&self, action: &Action) -> bool {
        let match_id = |p: &&murmur_core::Post| p.id == action.post();
        self.timeline
            .rows
            .iter()
            .chain(self.timeline.parent.iter())
            .chain(self.tools.feed.rows.iter())
            .filter(match_id)
            .filter_map(|p| p.presentation.as_deref())
            .chain(
                self.tools
                    .private
                    .iter()
                    .filter(|n| n.channel == self.channel && n.id == action.post())
                    .filter_map(|n| n.presentation.as_deref()),
            )
            .any(|data| data.cards.iter().any(|card| card.actions.contains(action)))
    }

    fn click_post_action(
        &mut self,
        action: &Action,
        choice: &str,
        menu: Option<WeakEntity<select::Field>>,
        cx: &mut Context<Self>,
    ) {
        if self.integrations.busy(action.post()) || !self.contains_action(action) {
            return;
        }
        let Some(press) = action.press(choice) else {
            return;
        };
        let pending = Pending {
            pane: self.composer.entity_id(),
            channel: self.channel.clone(),
            post: press.post().into(),
            rollback: menu.map(|menu| (menu, action.default.clone())),
        };
        self.integrations.pending.insert(press.ticket(), pending);
        self.request(Command::Interact(press));
        cx.notify();
    }

    pub fn interacted(
        &mut self,
        ticket: Id,
        reply: Result<CommandReply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.integrations.pending.remove(&ticket) else {
            return;
        };
        if reply.is_err()
            && let Some((weak, default)) = pending.rollback
            && let Some(menu) = weak.upgrade()
        {
            menu.update(cx, |field, cx| {
                field.set_selected_value(&default, w, cx);
                cx.notify();
            });
        }
        self.in_chat(pending.pane, |v| {
            if pending.channel != v.channel {
                return;
            }
            match reply {
                Ok(reply) if !reply.redirect.is_empty() => {
                    v.completion.action_reply(v.slot(), reply);
                }
                Ok(_) => v.notice = "Action submitted",
                Err(msg) => v.notice = msg,
            }
            v.scroll.invalidate();
            cx.notify();
        });
    }
}
