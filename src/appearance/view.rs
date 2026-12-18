use super::{Mode, Murmur, Panel};
use crate::theme::{color, icon};
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::appearance::Scheme;

fn label(text: impl Into<String>) -> gpui_kit::Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

fn preview(s: &Scheme, compact: bool) -> impl IntoElement + use<> {
    let chat = s.chat;
    let bubble = |own: bool, message: &'static str| {
        let surface = if own { chat.outgoing } else { chat.incoming };
        h_flex().when(own, Styled::justify_end).child(
            v_flex()
                .gap_1()
                .max_w_full()
                .rounded_lg()
                .px_3()
                .py_2()
                .bg(color(surface))
                .text_color(color(s.colors.text.readable_on(surface)))
                .when(!own, |d| {
                    d.child(
                        label("Alex")
                            .text_sm()
                            .text_color(color(s.colors.link.readable_on(surface))),
                    )
                })
                .child(message),
        )
    };
    h_flex()
        .w_full()
        .items_stretch()
        .rounded_lg()
        .overflow_hidden()
        .border_1()
        .border_color(color(s.colors.divider))
        .when(!compact, |row| {
            row.child(
                v_flex()
                    .w(px(182.))
                    .gap_2()
                    .p_3()
                    .bg(color(s.colors.window))
                    .text_color(color(s.colors.header_text.readable_on(s.colors.window)))
                    .child(label("Studio").mb_1())
                    .child(
                        h_flex()
                            .rounded_md()
                            .py_1()
                            .px_2()
                            .gap_2()
                            .bg(color(s.colors.accent))
                            .text_color(color(s.colors.accent_text.readable_on(s.colors.accent)))
                            .child(Icon::new(I::Hash).small())
                            .child(label("Design").text_sm()),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .px_2()
                            .text_sm()
                            .child(Icon::new(I::Hash).small())
                            .child("Town Square"),
                    ),
            )
        })
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .bg(color(chat.background))
                .gap_2()
                .p_3()
                .child(bubble(false, "Can we review the new layout?"))
                .child(bubble(true, "Yes, I’ll share my notes.")),
        )
}

impl Panel {
    fn mode(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex().gap_2().flex_wrap().children(
            [
                (Mode::Light, I::Sun, "Light", "Light (Alt+1)"),
                (Mode::Dark, I::Moon, "Dark", "Dark (Alt+2)"),
                (
                    Mode::System,
                    I::Monitor,
                    "System",
                    "Follow your desktop (Alt+3)",
                ),
            ]
            .into_iter()
            .map(|(mode, image, text, tip)| {
                Button::new(text)
                    .ghost()
                    .when(self.draft.mode == mode, ButtonVariants::primary)
                    .label(text)
                    .icon(image)
                    .tooltip(tip)
                    .on_click(cx.listener(move |v, _, w, cx| v.appearance_mode(mode, w, cx)))
            }),
        )
    }

    fn tile(
        id: String,
        scheme: &Scheme,
        selected: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let p = scheme.colors;
        let name = scheme.name.clone();
        let swatches = [p.window, p.accent, scheme.chat.outgoing, p.text];
        v_flex()
            .id(gpui_kit::SharedString::from(format!("palette-{id}")))
            .w(px(145.))
            .p_2()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .bg(if selected {
                cx.theme().accent
            } else {
                cx.theme().background
            })
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().accent))
            .child(
                h_flex()
                    .rounded_md()
                    .overflow_hidden()
                    .border_1()
                    .border_color(cx.theme().border)
                    .children(
                        swatches
                            .into_iter()
                            .map(|value| div().flex_1().h(px(26.)).bg(color(value))),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .text_sm()
                    .child(label(name).truncate().flex_1().min_w_0())
                    .when(selected, |d| {
                        d.child(Icon::new(I::Check).small().text_color(cx.theme().primary))
                    }),
            )
            .on_click(cx.listener(move |v, _, _, cx| v.choose_palette(&id, cx)))
    }

    fn palettes(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let selected = self.draft.selected(self.dark).0;
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .justify_between()
                    .child(label("Palettes"))
                    .child(
                        h_flex().gap_1().children(
                            [
                                (false, "Light palette", "Choose a light palette (Alt+L)"),
                                (true, "Dark palette", "Choose a dark palette (Alt+D)"),
                            ]
                            .into_iter()
                            .map(|(dark, text, tip)| {
                                Button::new(text)
                                    .ghost()
                                    .small()
                                    .when(self.dark == dark, ButtonVariants::secondary)
                                    .label(text)
                                    .tooltip(tip)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.appearance_class(dark, cx);
                                    }))
                            }),
                        ),
                    ),
            )
            .child(
                h_flex().flex_wrap().gap_2().children(
                    self.draft
                        .choices(self.dark)
                        .into_iter()
                        .map(|(id, scheme)| Self::tile(id.to_owned(), scheme, id == selected, cx)),
                ),
            )
    }

    fn heading(cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .px_5()
            .py_4()
            .gap_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Icon::new(I::Palette).text_color(cx.theme().primary))
            .child(label("Appearance").text_xl().flex_1())
            .child(
                icon("close-appearance", I::X, "Cancel (Esc)")
                    .on_click(cx.listener(|v, _, w, cx| v.appearance_done(false, w, cx))),
            )
    }

    pub fn render(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let (_, selected) = self.draft.selected(self.dark);
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(818.))
                    .max_h_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(Self::heading(cx))
                    .child(
                        v_flex()
                            .id("appearance-body")
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(
                                v_flex()
                                    .flex_shrink_0()
                                    .p_5()
                                    .gap_4()
                                    .child(
                                        h_flex()
                                            .gap_3()
                                            .flex_wrap()
                                            .justify_between()
                                            .child(label("Color mode"))
                                            .child(self.mode(cx)),
                                    )
                                    .child(self.palettes(cx))
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .gap_2()
                                                    .text_sm()
                                                    .child(label("Preview"))
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .min_w_0()
                                                            .text_color(muted)
                                                            .child(selected.name.clone()),
                                                    ),
                                            )
                                            .child(preview(selected, compact)),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .px_5()
                            .py_3()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .text_color(muted)
                                    .when(!compact, |d| d.child("← →  Browse palettes")),
                            )
                            .child(
                                Button::new("discard-appearance")
                                    .ghost()
                                    .label("Cancel")
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.appearance_done(false, w, cx)),
                                    ),
                            )
                            .child(
                                Button::new("save-appearance")
                                    .primary()
                                    .label("Save changes")
                                    .tooltip("Save for this account (Ctrl+Enter)")
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.appearance_done(true, w, cx)),
                                    ),
                            ),
                    ),
            )
    }
}
