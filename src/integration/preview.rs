use super::Murmur;
use crate::theme::icon;
use gpui_kit::{
    FontWeight, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{Command, integration::Card};

impl Murmur {
    fn clear_preview(
        &self,
        key: &str,
        post: &str,
        target: String,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let post = post.to_owned();
        let id = SharedString::from(format!("{key}-remove"));
        if self.integrations.confirm.as_deref() == Some(key) {
            return h_flex()
                .gap_1()
                .child(
                    Button::new(id)
                        .danger()
                        .xsmall()
                        .label("Remove for everyone")
                        .on_click(self.listen(cx, move |v, _, _, cx| {
                            v.integrations.confirm = None;
                            v.request(Command::HidePreview(post.clone(), target.clone()));
                            cx.notify();
                        })),
                )
                .child(
                    Button::new(SharedString::from(format!("{key}-cancel")))
                        .ghost()
                        .xsmall()
                        .label("Cancel")
                        .on_click(self.listen(cx, move |v, _, _, cx| {
                            v.integrations.confirm = None;
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        let key = key.to_owned();
        icon(id, I::X, "Remove link preview")
            .small()
            .on_click(self.listen(cx, move |v, _, _, cx| {
                v.integrations.confirm = Some(key.clone());
                cx.notify();
            }))
            .into_any_element()
    }
    pub(super) fn preview_card(
        &self,
        key: &str,
        post: &str,
        mine: bool,
        c: &Card,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let short = self.integrations.folded.contains(key);
        let id = |name: &str| SharedString::from(format!("{key}-{name}"));
        let target = c.title_link.as_ref().or(c.image.as_ref());
        let title = if c.author.is_empty() {
            "Image preview"
        } else {
            &c.author
        };
        let fold = key.to_owned();
        v_flex()
            .gap_2()
            .min_w_0()
            .my_1()
            .max_w(px(660.))
            .rounded_md()
            .border_l_4()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .p_3()
            .child(
                h_flex()
                    .gap_1()
                    .min_w_0()
                    .child(
                        icon(
                            id("fold"),
                            if short {
                                I::ChevronRight
                            } else {
                                I::ChevronDown
                            },
                            if short {
                                "Expand preview"
                            } else {
                                "Collapse preview"
                            },
                        )
                        .small()
                        .on_click(self.listen(cx, move |v, _, _, cx| {
                            if !v.integrations.folded.remove(&fold) {
                                v.integrations.folded.insert(fold.clone());
                            }
                            v.integrations.confirm = None;
                            v.tools.result_list.invalidate();
                            v.scroll.invalidate();
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.to_owned()),
                    )
                    .when_some(target.filter(|_| mine), |d, url| {
                        d.child(self.clear_preview(key, post, url.clone(), cx))
                    }),
            )
            .when(!short, |d| {
                d.when(!c.title.is_empty(), |d| {
                    d.child(super::view::label(
                        format!("{key}-title"),
                        &c.title,
                        c.title_link.as_deref(),
                        cx,
                    ))
                })
                .when(!c.text.is_empty(), |d| d.child(c.text.clone()))
                .when_some(c.image.as_ref(), |d, source| {
                    d.child(self.card_picture(id("image"), source, false, cx))
                })
            })
    }
}
