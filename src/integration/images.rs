//! Small, per-account card image cache. Evicted images release their GPUI
//! render asset. Remote images without a server proxy require a user gesture.
use crate::{AccountEvent, Murmur};
use gpui_kit::{
    Entity, Image, ObjectFit, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
    },
    div, img,
    prelude::*,
    px,
};
use lru::LruCache;
use murmur_core::{
    Command,
    media::{
        Format, Raster,
        inline::{self, Load, Route},
    },
    transfer::Id,
};
use std::{cell::RefCell, collections::HashMap, num::NonZeroUsize, sync::Arc};

#[derive(Clone)]
struct Picture {
    source: Entity<Arc<Image>>,
    animated: bool,
    width: u16,
    height: u16,
}

struct Cache {
    recent: LruCache<String, Option<Picture>>,
    loading: HashMap<String, Id>,
    // Avoid eviction loops when many images are visible in one frame.
    attempted: LruCache<String, ()>,
}
impl Default for Cache {
    fn default() -> Self {
        Self {
            recent: LruCache::new(NonZeroUsize::new(24).unwrap_or(NonZeroUsize::MIN)),
            loading: HashMap::new(),
            attempted: LruCache::new(NonZeroUsize::new(512).unwrap_or(NonZeroUsize::MIN)),
        }
    }
}

#[derive(Default)]
pub(super) struct Images(RefCell<Cache>);

enum View {
    Ready(Picture),
    Ask(String),
    Loading,
    Retry,
    Link,
}

impl Murmur {
    fn queue_art(&self, cache: &mut Cache, source: &str, consent: bool) -> bool {
        if self.commands.is_none() || cache.loading.len() >= 8 || cache.loading.contains_key(source)
        {
            return false;
        }
        let ticket = Id::new_v4();
        cache.loading.insert(source.to_owned(), ticket);
        cache.attempted.put(source.to_owned(), ());
        cache.recent.pop(source);
        self.request(Command::Inline(Load {
            ticket,
            source: source.into(),
            consent,
        }));
        true
    }

    /// Choosing a GIF in this account is an explicit media request.
    /// Other accounts and unrequested remote pictures still ask first.
    pub(crate) fn show_chosen_gif(&self, source: &str) {
        let mut cache = self.integrations.images.0.borrow_mut();
        if !matches!(cache.recent.get(source), Some(Some(_))) {
            self.queue_art(&mut cache, source, true);
        }
    }

    fn image_view(&self, source: &str) -> View {
        let mut cache = self.integrations.images.0.borrow_mut();
        if let Some(pic) = cache.recent.get(source) {
            return pic.clone().map_or(View::Retry, View::Ready);
        }
        if cache.loading.contains_key(source) {
            return View::Loading;
        }
        match inline::route(&self.host, &self.config, source) {
            Some(Route::Ask(host)) => View::Ask(host),
            Some(Route::Account(_) | Route::Proxy) => {
                if cache.attempted.contains(source) {
                    return View::Retry;
                }
                self.queue_art(&mut cache, source, false);
                View::Loading
            }
            None => View::Link,
        }
    }

    pub fn receive_art(
        &mut self,
        job: Load,
        result: Result<Raster, &'static str>,
        cx: &mut Context<Self>,
    ) {
        let cache = self.integrations.images.0.get_mut();
        if cache.loading.get(&job.source) != Some(&job.ticket) {
            return;
        }
        cache.loading.remove(&job.source);
        let ready = result.ok().map(|r| Picture {
            animated: r.format == Format::Gif,
            width: r.width,
            height: r.height,
            source: crate::gallery::temporary(r, cx),
        });
        cache.recent.put(job.source, ready);
        // Keep at most three live inline animations. Stills have an
        // independent 24-entry limit and never retain full-size originals.
        let evict = cache
            .recent
            .iter()
            .filter(|(_, pic)| pic.as_ref().is_some_and(|p| p.animated))
            .nth(3)
            .map(|(key, _)| key.clone());
        if let Some(key) = evict {
            cache.recent.pop(&key);
        }
        self.scroll.invalidate();
        self.tools.result_list.invalidate();
        cx.notify();
    }

    pub(super) fn card_icon(
        &self,
        source: Option<&str>,
        side: f32,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::Div> {
        let View::Ready(pic) = self.image_view(source?) else {
            return None;
        };
        Some(
            div()
                .flex_none()
                .size(px(side))
                .rounded_full()
                .overflow_hidden()
                .child(
                    img(pic.source.read(cx).clone())
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                ),
        )
    }

    pub(crate) fn card_picture(
        &self,
        key: SharedString,
        source: &str,
        small: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = self.image_view(source);
        let url = source.to_owned();
        let launch = url.clone();
        let open = cx.listener(move |_, _, _, cx| cx.emit(AccountEvent::Link(launch.clone())));
        let mut line = h_flex().gap_1().min_w_0().flex_wrap();
        match view {
            View::Ready(pic) => {
                let scale = if small {
                    100.0 / f32::from(pic.width.max(pic.height))
                } else {
                    (448.0 / f32::from(pic.width)).min(288.0 / f32::from(pic.height))
                };
                let size = scale.min(1.);
                let absolute = !url.starts_with('/');
                line = line.child(
                    div()
                        .id(key)
                        .relative()
                        .when(absolute, |d| d.cursor_pointer().on_click(open))
                        .w(px(f32::from(pic.width) * size))
                        .max_w_full()
                        .h(px(f32::from(pic.height) * size))
                        .overflow_hidden()
                        .rounded_md()
                        .child(
                            img(pic.source.read(cx).clone())
                                .id(("card-art", pic.source.entity_id()))
                                .absolute()
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                );
            }
            View::Loading => {
                line = line
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Loading preview…");
            }
            View::Retry | View::Ask(_) => {
                let caption = if let View::Ask(host) = view {
                    format!("Load image from {host}")
                } else {
                    "Retry preview".into()
                };
                line = line.child(
                    Button::new(key)
                        .small()
                        .ghost()
                        .icon(I::Image)
                        .label(caption)
                        .max_w_full()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if !v.queue_art(&mut v.integrations.images.0.borrow_mut(), &url, true) {
                                v.notice = "Wait for another image to finish loading";
                            }
                            cx.notify();
                        })),
                );
            }
            View::Link => {
                line = line.child(
                    Button::new(key)
                        .small()
                        .ghost()
                        .icon(I::ExternalLink)
                        .label("Open image")
                        .on_click(open),
                );
            }
        }
        line
    }
}
