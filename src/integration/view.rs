use super::{Murmur, select::Pick};
use crate::{AccountEvent, timestamp};
use gpui_kit::{
    FontWeight, Hsla, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px, rgb,
};
use murmur_core::{
    Post,
    integration::{Action, Card, Color, Field, Presentation, Source},
};

fn color(style: Color, cx: &Context<Murmur>) -> Hsla {
    let theme = cx.theme();
    match style {
        Color::Default => theme.border,
        Color::Primary => theme.primary,
        Color::Good => theme.success,
        Color::Warning => theme.warning,
        Color::Danger => theme.danger,
        Color::Hex(rgb24) => rgb(rgb24).into(),
    }
}

pub(super) fn label(
    key: String,
    text: &str,
    link: Option<&str>,
    cx: &Context<Murmur>,
) -> impl IntoElement + use<> {
    let target = link.map(str::to_owned);
    h_flex()
        .gap_1()
        .min_w_0()
        .child(
            div()
                .id(SharedString::from(key))
                .font_weight(FontWeight::SEMIBOLD)
                .min_w_0()
                .child(text.to_owned())
                .when_some(target, |d, url| {
                    d.cursor_pointer()
                        .text_color(cx.theme().primary)
                        .hover(gpui_kit::Styled::underline)
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(AccountEvent::Link(url.clone()));
                        }))
                }),
        )
        .when(link.is_some(), |d| {
            d.child(
                Icon::new(I::ExternalLink)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
        })
}

impl Murmur {
    pub fn post_avatar(&self, p: &Post, size: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        if let Some(name) = p
            .presentation
            .as_ref()
            .and_then(|a| a.icon_emoji(&self.config))
        {
            return h_flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(cx.theme().muted)
                .size(px(size))
                .text_lg()
                .child(self.glyph(name, size * 0.7))
                .into_any_element();
        }
        let custom = p
            .presentation
            .as_ref()
            .and_then(|a| a.icon_url(&self.config));
        if let Some(icon) = self.card_icon(custom, size, cx) {
            return icon.into_any_element();
        }
        self.avatar(&p.author, size, cx).into_any_element()
    }

    fn card_action(
        &self,
        key: SharedString,
        a: &Action,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let disabled = a.disabled || self.integrations.busy(a.post());
        if a.source != Source::Button {
            return Pick {
                key,
                pane: self.composer.entity_id(),
                owner: cx.entity(),
                action: a.clone(),
                disabled,
            }
            .into_any_element();
        }
        let action = a.clone();
        Button::new(key)
            .small()
            .disabled(disabled)
            .when(a.color == Color::Primary, ButtonVariants::primary)
            .when(a.color == Color::Danger, ButtonVariants::danger)
            .when(
                matches!(a.color, Color::Good | Color::Hex(_) | Color::Warning),
                |b| {
                    b.border_1()
                        .border_color(color(a.color, cx))
                        .text_color(color(a.color, cx))
                },
            )
            .when(!a.tooltip.is_empty(), |b| b.tooltip(a.tooltip.clone()))
            .max_w_full()
            .label(a.name.clone())
            .on_click(self.listen(cx, move |v, _, _, cx| {
                v.click_post_action(&action, "", None, cx);
            }))
            .into_any_element()
    }

    fn card_field(&self, f: &Field, key: String, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .when(!f.title.is_empty(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(f.title.clone()),
                )
            })
            .when(!f.value.is_empty(), |d| {
                d.child(self.markdown(SharedString::from(key), &f.value, cx))
            })
    }
    fn card_fields(
        &self,
        fields: &[Field],
        key: &str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut lines = v_flex().gap_2();
        let mut iter = fields.iter().enumerate().peekable();
        while let Some((i, f)) = iter.next() {
            let mut line = h_flex()
                .items_start()
                .gap_4()
                .w_full()
                .child(self.card_field(f, format!("{key}-field-{i}"), cx));
            if f.short
                && let Some((j, other)) = iter.next_if(|(_, n)| n.short)
            {
                line = line.child(self.card_field(other, format!("{key}-field-{j}"), cx));
            }
            lines = lines.child(line);
        }
        lines
    }
    fn card(
        &self,
        c: &Card,
        key: &str,
        interactive: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = |name: &str| SharedString::from(format!("{key}-{name}"));
        let mut block = v_flex()
            .gap_2()
            .min_w_0()
            .rounded_md()
            .border_l_4()
            .border_color(color(c.color, cx))
            .bg(cx.theme().muted)
            .p_3()
            .when(!c.author.is_empty(), |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .children(self.card_icon(c.author_icon.as_deref(), 18., cx))
                        .child(label(
                            format!("{key}-by"),
                            &c.author,
                            c.author_link.as_deref(),
                            cx,
                        )),
                )
            })
            .when(!c.title.is_empty(), |d| {
                d.child(label(
                    format!("{key}-title"),
                    &c.title,
                    c.title_link.as_deref(),
                    cx,
                ))
            })
            .when(!c.text.trim().is_empty(), |d| {
                d.child(self.markdown(id("text"), &c.text, cx))
            })
            .when(!c.fields.is_empty(), |d| {
                d.child(self.card_fields(&c.fields, key, cx))
            });
        for (name, source, small) in [("image", &c.image, false), ("thumb", &c.thumb, true)] {
            if let Some(url) = source {
                block = block.child(self.card_picture(id(name), url, small, cx));
            }
        }
        block = block
            .when(interactive && !c.actions.is_empty(), |d| {
                d.child(
                    h_flex().gap_2().flex_wrap().children(
                        c.actions
                            .iter()
                            .enumerate()
                            .map(|(i, a)| self.card_action(id(&format!("action-{i}")), a, cx)),
                    ),
                )
            })
            .when(!c.footer.trim().is_empty() || c.timestamp.is_some(), |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .children(self.card_icon(c.footer_icon.as_deref(), 16., cx))
                        .when(!c.footer.trim().is_empty(), |d| {
                            d.child(self.markdown(id("footer"), &c.footer, cx))
                        })
                        .when_some(c.timestamp, |d, t| d.child(timestamp(t))),
                )
            });
        v_flex()
            .gap_1()
            .my_1()
            .w_full()
            .max_w(px(660.))
            .min_w_0()
            .when(!c.pretext.trim().is_empty(), |d| {
                d.child(self.markdown(id("pretext"), &c.pretext, cx))
            })
            .child(block)
    }

    pub fn cards(
        &self,
        post: &str,
        data: &Presentation,
        mine: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        self.present_cards(post, data, mine, true, cx)
    }
    pub fn present_cards(
        &self,
        post: &str,
        data: &Presentation,
        mine: bool,
        interactive: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        v_flex().gap_1().min_w_0().children(
            data.cards
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    !c.preview || self.config.enabled(murmur_core::Feature::LinkPreviews)
                })
                .map(|(index, c)| {
                    let key = format!("card-{post}-{index}");
                    if c.preview {
                        self.preview_card(&key, post, mine && interactive, c, cx)
                            .into_any_element()
                    } else {
                        self.card(c, &key, interactive, cx).into_any_element()
                    }
                }),
        )
    }
}
