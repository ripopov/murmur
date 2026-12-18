//! The GIF search field is separate from emoji completion. Until the user
//! chooses this tab, no text or request goes to the external provider.
mod view;
use super::{Murmur, input};
use gpui_kit::{
    Context, Entity, Focusable, Image, KeystrokeEvent, ScrollHandle, Task, Window,
    component::input::{InputEvent, InputState},
};
use murmur_core::{
    Feature,
    media::giphy::{self, Gif, Loader, Page, Provider},
    transfer::Id,
};
use std::{sync::Arc, time::Duration};

struct Item {
    gif: Gif,
    picture: Option<Entity<Arc<Image>>>,
    pending: bool,
}

#[derive(Default)]
struct Results {
    items: Vec<Item>,
    selected: usize,
    next: Option<u16>,
    error: Option<&'static str>,
    loading: bool,
    scroll: ScrollHandle,
}

pub(super) struct Browser {
    field: Entity<InputState>,
    ticket: Id,
    offset: u16,
    previous: Vec<u16>,
    results: Results,
    jobs: Vec<Task<()>>,
}

impl Browser {
    fn select(&mut self, step: isize) {
        let r = &mut self.results;
        r.selected = r
            .selected
            .saturating_add_signed(step)
            .min(r.items.len().saturating_sub(1));
        r.scroll.scroll_to_item(r.selected / 2);
    }
    fn reset(&mut self) {
        self.offset = 0;
        self.previous.clear();
    }
}

impl Murmur {
    pub fn update_picker(
        &mut self,
        provider: Option<Provider>,
        emoji: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.config.gifs == provider && self.config.enabled(Feature::EmojiPicker) == emoji {
            return;
        }
        self.config.gifs = provider;
        self.config.update_emoji_picker(emoji);
        self.for_panes(|v| v.dismiss_stale_picker(emoji, w, cx));
        self.dismiss_stale_picker(emoji, w, cx);
        cx.notify();
    }
    fn dismiss_stale_picker(&mut self, emoji: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &self.picker
            && (!emoji || p.gifs.is_some())
        {
            let input = p.gifs.as_ref().map_or(&p.input, |g| &g.field);
            if input.read(cx).focus_handle(cx).is_focused(w) {
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
            self.picker = None;
        }
    }

    fn gifs(&mut self) -> Option<&mut Browser> {
        self.picker.as_mut()?.gifs.as_mut()
    }

    pub(super) fn open_gifs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self
            .picker
            .as_mut()
            .filter(|p| p.offers_gifs() && self.config.gifs.is_some())
        else {
            return;
        };
        let field = input("Search GIPHY", w, cx);
        field.read(cx).focus_handle(cx).focus(w, cx);
        let id = self.composer.entity_id();
        cx.subscribe(&field, move |v, s, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                v.in_chat(id, |v| {
                    if let Some(g) = v.gifs().filter(|g| g.field == s) {
                        g.reset();
                        v.load_gifs(true, cx);
                    }
                });
            }
        })
        .detach();
        p.holding = None;
        p.tones = false;
        p.variants = None;
        p.gifs = Some(Browser {
            field,
            ticket: Id::nil(),
            offset: 0,
            previous: vec![],
            results: Results::default(),
            jobs: vec![],
        });
        self.load_gifs(false, cx);
    }

    fn load_gifs(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let id = self.composer.entity_id();
        let Some(provider) = self.config.gifs.clone() else {
            return;
        };
        let Some(g) = self.gifs() else { return };
        let ticket = Id::new_v4();
        g.ticket = ticket;
        // Dropping the previous tasks cancels the debounce and any thumbnails
        // still waiting for a worker. Also check the ticket on every reply.
        g.jobs.clear();
        g.results = Results::default();
        cx.notify();
        let query = g.field.read(cx).value().trim().to_owned();
        if query.chars().count() > giphy::QUERY_LIMIT {
            g.results.error = Some(giphy::TOO_LONG);
            return;
        }
        g.results.loading = true;
        let offset = g.offset;
        g.jobs.push(cx.spawn(async move |owner, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(320))
                    .await;
            }
            let reply = cx
                .background_executor()
                .spawn(async move { provider.search(&query, offset) })
                .await;
            let _ = owner.update(cx, |v, cx| {
                v.in_chat(id, |v| v.gif_reply(ticket, reply, cx));
            });
        }));
    }

    fn gif_reply(
        &mut self,
        ticket: Id,
        reply: Result<(Page, Loader), &'static str>,
        cx: &mut Context<Self>,
    ) {
        let id = self.composer.entity_id();
        let Some(g) = self.gifs().filter(|g| g.ticket == ticket) else {
            return;
        };
        let r = &mut g.results;
        r.loading = false;
        cx.notify();
        let (page, loader) = match reply {
            Ok(data) => data,
            Err(error) => {
                r.error = Some(error);
                return;
            }
        };
        r.next = page.next;
        r.items = page
            .items
            .into_iter()
            .map(|gif| Item {
                gif,
                picture: None,
                pending: true,
            })
            .collect();
        // Keep at most two media requests in flight per picker. Each worker
        // advances independently so a bad preview cannot block the grid.
        for start in 0..2.min(r.items.len()) {
            let lane: Vec<_> = r
                .items
                .iter()
                .enumerate()
                .skip(start)
                .step_by(2)
                .map(|(index, item)| (index, item.gif.clone()))
                .collect();
            let load = loader.clone();
            g.jobs.push(cx.spawn(async move |owner, cx| {
                for (index, gif) in lane {
                    let loader = load.clone();
                    let preview = cx
                        .background_executor()
                        .spawn(async move { loader.preview(&gif) })
                        .await;
                    let _ = owner.update(cx, |v, cx| {
                        v.in_chat(id, |v| {
                            if let Some(g) = v.gifs().filter(|g| g.ticket == ticket)
                                && let Some(item) = g.results.items.get_mut(index)
                            {
                                item.pending = false;
                                item.picture =
                                    preview.ok().map(|p| crate::gallery::temporary(p, cx));
                                cx.notify();
                            }
                        });
                    });
                }
            }));
        }
    }

    fn gif_page(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(g) = self.gifs() else { return };
        if back {
            let Some(offset) = g.previous.pop() else {
                return;
            };
            g.offset = offset;
        } else {
            let Some(next) = g.results.next else { return };
            g.previous.push(g.offset);
            g.offset = next;
        }
        self.load_gifs(false, cx);
    }

    fn emoji_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.picker.as_mut() {
            p.gifs = None;
            p.input.read(cx).focus_handle(cx).focus(w, cx);
            cx.notify();
        }
    }

    fn close_gifs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.picker = None;
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    fn insert_gif(&mut self, ticket: Id, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.gifs().filter(|g| g.ticket == ticket) else {
            return;
        };
        let Some(item) = g.results.items.get(index) else {
            return;
        };
        let gif = item.gif.clone();
        let field = self.composer.read(cx);
        let value = field.value();
        let Some(edit) = gif.insert(&value, field.selected_range()) else {
            return;
        };
        if !self.config.fits_paste(
            self.draft_length(&value),
            &value[edit.remove.clone()],
            &edit.text,
        ) {
            if let Some(g) = self.gifs() {
                g.results.error = Some("The GIF would exceed the message limit");
            }
            cx.notify();
            return;
        }
        self.picker = None;
        self.apply_edit(edit, w, cx);
        self.show_chosen_gif(gif.source());
    }

    pub(super) fn gif_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(g) = self.gifs() else { return false };
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        match key {
            "escape" => self.close_gifs(w, cx),
            "e" if m.alt => self.emoji_tab(w, cx),
            "f5" => self.load_gifs(false, cx),
            "pageup" | "pagedown" => self.gif_page(key == "pageup", cx),
            "enter" => {
                let (ticket, index) = (g.ticket, g.results.selected);
                self.insert_gif(ticket, index, w, cx);
            }
            "down" => g.select(2),
            "up" => g.select(-2),
            "right" | "left" if m.alt || g.field.read(cx).value().is_empty() => {
                g.select(if key == "right" { 1 } else { -1 });
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}
