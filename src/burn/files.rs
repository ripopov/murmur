//! Previews live exactly as long as their open card. Never register the
//! protected file with gallery navigation, recent downloads or playback.
use super::Murmur;
use crate::theme::icon;
use gpui_kit::{
    Entity, Image, ObjectFit,
    assets::IconName as I,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div, img,
    prelude::*,
    px,
};
use murmur_core::{Attachment, Command, Post, burn::View, transfer::Control};
use std::sync::Arc;
use zeroize::Zeroizing;

pub(super) enum Preview {
    Picture(Entity<Arc<Image>>),
    Text(Zeroizing<String>),
}
impl Preview {
    pub(super) fn new(view: View, cx: &mut Context<Murmur>) -> Self {
        match view {
            View::Image(raster) => Self::Picture(cx.new(|cx| {
                cx.on_release(|image: &mut Arc<Image>, cx| {
                    gpui_kit::ImageSource::Image(image.clone()).remove_asset(cx);
                })
                .detach();
                crate::gallery::native(raster)
            })),
            View::Text(text) => Self::Text(text),
        }
    }

    fn render(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        match self {
            Self::Picture(pic) => div()
                .relative()
                .w_full()
                .h(px(230.))
                .overflow_hidden()
                .child(
                    img(pic.read(cx).clone())
                        .absolute()
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element(),
            Self::Text(text) => div()
                .id("private-text")
                .overflow_y_scroll()
                .max_h(px(180.))
                .text_sm()
                .child(text.as_str().to_owned())
                .into_any_element(),
        }
    }
}

impl Murmur {
    fn preview_burn(&mut self, post: &str, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self
            .burn
            .entries
            .get_mut(post)
            .filter(|e| e.pending.is_none())
        else {
            return;
        };
        let Some(request) = entry.open.as_ref().and_then(|o| o.preview(index)) else {
            return;
        };
        let control = Control::default();
        entry.pending = Some(control.clone());
        entry.preview = None;
        entry.loading_file = true;
        entry.error = "";
        self.request(Command::Burn(request, control));
        self.scroll.invalidate();
        cx.notify();
    }

    pub(super) fn burn_files(
        &self,
        p: &Post,
        files: &[Attachment],
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let entry = self.burn.entries.get(&p.id);
        let busy = entry.is_none_or(|e| e.pending.is_some());
        let id = p.id.clone();
        v_flex()
            .gap_1()
            .min_w_0()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(files.iter().enumerate().map(|(i, f)| {
                        let target = id.clone();
                        Button::new(("read-file", i))
                            .small()
                            .ghost()
                            .icon(I::Paperclip)
                            .label(f.name.chars().take(42).collect::<String>())
                            .tooltip("Preview until this message disappears")
                            .disabled(busy)
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.preview_burn(&target, i, cx)),
                            )
                    })),
            )
            .when_some(entry.and_then(|e| e.preview.as_ref()), |d, preview| {
                d.child(
                    h_flex()
                        .items_start()
                        .child(div().flex_1().min_w_0().child(preview.render(cx)))
                        .child(
                            icon("close-private-file", I::X, "Close preview")
                                .small()
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if let Some(entry) = v.burn.entries.get_mut(&id) {
                                        entry.preview = None;
                                    }
                                    v.scroll.invalidate();
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
}
