use super::{Browser, Item, Murmur, giphy};
use crate::theme::icon;
use gpui_kit::{
    Image, ImageFormat, ObjectFit, Role,
    assets::IconName as I,
    component::{ActiveTheme, Disableable, Sizable, button::Button, h_flex, input::Input, v_flex},
    div, img,
    prelude::*,
    px,
};
use std::sync::{Arc, LazyLock};

fn attribution(dark: bool) -> impl IntoElement {
    static DARK: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/giphy-Dark.png").to_vec(),
        ))
    });
    static LIGHT: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/giphy-Light.png").to_vec(),
        ))
    });
    img(if dark { DARK.clone() } else { LIGHT.clone() })
        .id("giphy-attribution")
        .role(Role::Image)
        .aria_label("Powered by GIPHY")
        .w(px(100.))
        .h(px(21.))
        .object_fit(ObjectFit::Contain)
}

impl Browser {
    fn search(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .child(
                Button::new("pick-emoji")
                    .small()
                    .label("Emoji")
                    .tooltip("Back to emoji (Alt+E)")
                    .on_click(app.listen(cx, |v, _, w, cx| v.emoji_tab(w, cx))),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(Input::new(&self.field).cleanable(true)),
            )
            .child(
                icon("close-gifs", I::X, "Close (Escape)")
                    .small()
                    .on_click(app.listen(cx, |v, _, w, cx| v.close_gifs(w, cx))),
            )
    }

    fn tile(
        &self,
        i: usize,
        item: &Item,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let ticket = self.ticket;
        let selected = i == self.results.selected;
        let label = item.gif.title.clone();
        let theme = cx.theme();
        div()
            .id(("gif", i))
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_description(if selected {
                "Selected. Press Enter to insert this GIF."
            } else {
                "Insert GIF"
            })
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.muted)
            .rounded_md()
            .border_2()
            .border_color(if selected {
                theme.primary
            } else {
                theme.border
            })
            .hover(|d| d.border_color(theme.primary))
            .overflow_hidden()
            .cursor_pointer()
            .on_click(app.listen(cx, move |v, _, w, cx| v.insert_gif(ticket, i, w, cx)))
            .map(|d| {
                if let Some(source) = &item.picture {
                    d.child(
                        img(source.read(cx).clone())
                            .id(("preview", source.entity_id()))
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    )
                } else {
                    d.child(
                        v_flex()
                            .size_full()
                            .p_2()
                            .justify_center()
                            .text_sm()
                            .child(div().truncate().child(label))
                            .child(div().text_xs().text_color(theme.muted_foreground).child(
                                if item.pending {
                                    "Loading…"
                                } else {
                                    "Preview unavailable"
                                },
                            )),
                    )
                }
            })
    }

    fn grid(&self, compact: bool, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let r = &self.results;
        let height = if compact { 84. } else { 108. };
        let area = v_flex()
            .w_full()
            .h(px(f32::mul_add(height, 2., 4.)))
            .gap_1();
        if r.items.is_empty() {
            let message = r.error.unwrap_or(if r.loading {
                "Searching GIPHY…"
            } else {
                "No GIFs found"
            });
            return area
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("gif-feedback")
                        .role(Role::Status)
                        .aria_label(message)
                        .text_sm()
                        .text_center()
                        .child(message),
                )
                .when(r.error.is_some_and(|s| s != giphy::TOO_LONG), |d| {
                    d.child(
                        Button::new("retry-gifs")
                            .small()
                            .icon(I::RefreshCw)
                            .label("Try again")
                            .on_click(app.listen(cx, |v, _, _, cx| v.load_gifs(false, cx))),
                    )
                })
                .into_any();
        }
        area.id("gif-results")
            .overflow_y_scroll()
            .track_scroll(&r.scroll)
            .children(r.items.chunks(2).enumerate().map(|(row, pair)| {
                h_flex()
                    .gap_1()
                    .w_full()
                    .flex_none()
                    .h(px(height))
                    .children(
                        pair.iter()
                            .enumerate()
                            .map(|(col, item)| self.tile(row * 2 + col, item, app, cx)),
                    )
                    .when(pair.len() == 1, |d| d.child(div().flex_1()))
            }))
            .into_any()
    }

    fn footer(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let r = &self.results;
        let caption = r.items.get(r.selected).map_or_else(
            || "Searches go to GIPHY".to_owned(),
            |item| {
                format!(
                    "{} · {}",
                    usize::from(self.offset) + r.selected + 1,
                    item.gif.title
                )
            },
        );
        h_flex()
            .gap_1()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .id("gif-caption")
                    .role(Role::Status)
                    .aria_label(caption.clone())
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(caption),
            )
            .child(
                icon("reload-gifs", I::RefreshCw, "Refresh GIFs (F5)")
                    .small()
                    .disabled(r.loading)
                    .on_click(app.listen(cx, |v, _, _, cx| v.load_gifs(false, cx))),
            )
            .child(
                icon("previous-gifs", I::ChevronLeft, "Previous GIFs (Page Up)")
                    .small()
                    .disabled(self.previous.is_empty())
                    .on_click(app.listen(cx, |v, _, _, cx| v.gif_page(true, cx))),
            )
            .child(
                icon("next-gifs", I::ChevronRight, "More GIFs (Page Down)")
                    .small()
                    .disabled(r.next.is_none())
                    .on_click(app.listen(cx, |v, _, _, cx| v.gif_page(false, cx))),
            )
    }

    pub(in crate::picker) fn render(
        &self,
        compact: bool,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let r = &self.results;
        v_flex()
            .id("gif-picker")
            .role(Role::Dialog)
            .aria_label("Search GIFs on GIPHY")
            .aria_description(
                "Searches go to GIPHY. Use arrows to choose a GIF and Enter to insert it.",
            )
            .gap_2()
            .w_full()
            .child(self.search(app, cx))
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .text_sm()
                    .child(div().min_w_0().truncate().child(
                        if self.field.read(cx).value().trim().is_empty() {
                            "Trending GIFs"
                        } else {
                            "Search results"
                        },
                    ))
                    .child(attribution(cx.theme().is_dark())),
            )
            .child(self.grid(compact, app, cx))
            .when_some(r.error.filter(|_| !r.items.is_empty()), |d, error| {
                d.child(div().text_sm().text_color(cx.theme().danger).child(error))
            })
            .child(self.footer(app, cx))
    }
}
