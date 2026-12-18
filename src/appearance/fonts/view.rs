use super::{Editor, Murmur, Panel, Range, SelectFont, selected, value};
use super::{Layout, fonts};
use gpui_kit::{
    FontWeight, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        scroll::ScrollableElement,
        select::Select,
        slider::Slider,
        v_flex,
    },
    div,
    prelude::*,
    px,
};

fn title(s: &'static str) -> gpui_kit::Div {
    div().font_weight(FontWeight::SEMIBOLD).child(s)
}

fn adjust(
    name: &'static str,
    range: &Range,
    suffix: &'static str,
    cx: &Context<Murmur>,
) -> impl IntoElement + use<> {
    h_flex()
        .flex_1()
        .min_w(px(144.))
        .gap_2()
        .child(
            div()
                .min_w_0()
                .flex_1()
                .child(Slider::new(range).horizontal().accessibility_label(name)),
        )
        .child(div().text_sm().w(px(54.)).text_right().child(format!(
            "{}{}",
            value(range, cx),
            suffix
        )))
}

fn row(
    name: &'static str,
    picker: &SelectFont,
    size: Option<&Range>,
    compact: bool,
    cx: &Context<Murmur>,
) -> impl IntoElement + use<> {
    h_flex()
        .gap_3()
        .flex_wrap()
        .child(
            title(name)
                .w(px(92.).max(cx.theme().font_size * 6.))
                .text_sm()
                .whitespace_nowrap(),
        )
        .child(
            div()
                .w(px(if compact { 208. } else { 264. }))
                .max_w_full()
                .child(
                    Select::new(picker)
                        .w_full()
                        .menu_max_h(px(205.))
                        .accessibility_label(format!("{name} font"))
                        .search_placeholder("Search installed fonts"),
                ),
        )
        .when_some(size, |d, s| {
            d.child(adjust(
                if name == "Chat" {
                    "Chat text size"
                } else {
                    "Interface text size"
                },
                s,
                " px",
                cx,
            ))
        })
        .when(size.is_none(), |d| {
            d.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Uses the chat text size"),
            )
        })
}

impl Editor {
    fn layout(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let label = |text| {
            title(text)
                .w(px(96.).max(cx.theme().font_size * 6.25))
                .text_sm()
        };
        let modes = [
            (false, "Classic", "Classic / Alt+1", I::List),
            (true, "Bubbles", "Bubbles / Alt+2", I::MessagesSquare),
        ];
        let buttons = modes.into_iter().map(|(bubble, name, tip, image)| {
            Button::new(name)
                .small()
                .ghost()
                .when(bubble == self.bubbles, ButtonVariants::primary)
                .label(name)
                .icon(image)
                .tooltip(tip)
                .on_click(cx.listener(move |v, _, _, cx| v.set_bubbles(bubble, cx)))
        });
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(label("Messages"))
                    .children(buttons),
            )
            .when(self.bubbles, |d| {
                let align = Button::new("align-bubbles")
                    .small()
                    .ghost()
                    .when(self.opposite, ButtonVariants::secondary)
                    .icon(if self.opposite { I::Check } else { I::Minus })
                    .label("Opposite sides")
                    .tooltip("Place your messages across from others when space permits (Alt+A)")
                    .on_click(cx.listener(|v, _, _, cx| v.align_bubbles(cx)));
                d.child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(label("Columns"))
                        .child(adjust("Bubble width in columns", &self.columns, "", cx))
                        .child(align),
                )
            })
    }

    fn preview(&self, w: &Window, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let interface = selected(&self.interface, cx);
        let chat = selected(&self.chat, cx);
        let code = selected(&self.code, cx);
        let chat_size = px(f32::from(value(&self.chat_size, cx)));
        let (chat, advance) = fonts::preview(w, &chat, chat_size, cx);
        let mut layout = Layout::default();
        layout.opposite = self.opposite;
        layout.set_columns(value(&self.columns, cx));
        let padding = cx.theme().font_size * if compact { 0. } else { 2. };
        let available = (crate::chrome::viewport(w).width - padding).min(px(818.))
            - cx.theme().font_size * 3.5
            - px(4.);
        let metrics = layout.measure(advance, f32::from(available));
        let bubble = |outgoing: bool, message: &'static str| {
            h_flex()
                .when(
                    self.bubbles && metrics.opposite && outgoing,
                    Styled::justify_end,
                )
                .child(
                    v_flex()
                        .min_w_0()
                        .gap_2()
                        .max_w_full()
                        .text_size(chat_size)
                        .font_family(chat.clone())
                        .when(self.bubbles, |d| {
                            d.px_3()
                                .py_2()
                                .rounded_lg()
                                .bg(if outgoing {
                                    cx.theme().sidebar_accent
                                } else {
                                    cx.theme().muted
                                })
                                .max_w(px(metrics.maximum))
                        })
                        .child(message)
                        .when(!outgoing, |d| {
                            d.child(
                                div()
                                    .text_color(cx.theme().link)
                                    .font_family(if code.is_empty() {
                                        cx.theme().mono_font_family.clone()
                                    } else {
                                        code.clone().into()
                                    })
                                    .child("let count = 42;"),
                            )
                        }),
                )
        };
        v_flex()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .p_3()
            .overflow_hidden()
            .child(
                title("Design · Alex")
                    .text_size(px(f32::from(value(&self.ui_size, cx))))
                    .when(!interface.is_empty(), |d| d.font_family(interface)),
            )
            .child(bubble(false, "Can we test this change today?"))
            .child(bubble(true, "I’ll review it this afternoon."))
    }

    fn header(cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .p_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Icon::new(I::Type).text_color(cx.theme().primary))
            .child(title("Text & layout").text_xl().flex_1())
            .child(
                Button::new("fonts-reset")
                    .ghost()
                    .small()
                    .label("Reset")
                    .tooltip("Reset this preview (Ctrl+R)")
                    .on_click(cx.listener(|v, _, w, cx| v.edit_fonts(true, w, cx))),
            )
    }

    pub(in crate::appearance) fn render(
        &self,
        f: &Panel,
        w: &Window,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .track_focus(&f.focus)
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, Styled::p_4)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(818.))
                    .max_h_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .rounded_lg()
                    .child(Self::header(cx))
                    .child(
                        v_flex()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .id("font-controls")
                            .child(
                                v_flex()
                                    .flex_shrink_0()
                                    .gap_3()
                                    .p_4()
                                    .child(row(
                                        "Interface",
                                        &self.interface,
                                        Some(&self.ui_size),
                                        compact,
                                        cx,
                                    ))
                                    .child(row(
                                        "Chat",
                                        &self.chat,
                                        Some(&self.chat_size),
                                        compact,
                                        cx,
                                    ))
                                    .child(row("Code", &self.code, None, compact, cx))
                                    .child(self.layout(cx))
                                    .child(self.preview(w, compact, cx)),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .py_3()
                            .px_4()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .when(!compact, |d| {
                                        d.child("Save changes in Appearance to keep this preview.")
                                    }),
                            )
                            .child(
                                Button::new("discard-fonts")
                                    .ghost()
                                    .label("Cancel")
                                    .tooltip("Back (Esc)")
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.finish_fonts(false, w, cx)),
                                    ),
                            )
                            .child(
                                Button::new("apply-fonts")
                                    .primary()
                                    .label("Apply preview")
                                    .tooltip("Apply preview (Ctrl+Enter)")
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.finish_fonts(true, w, cx)),
                                    ),
                            ),
                    ),
            )
    }
}
