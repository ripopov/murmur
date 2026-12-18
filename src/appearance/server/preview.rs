//! A read-only sample of the surfaces affected by a Mattermost theme.
//! Use the actual Kit code renderer here, including its selected syntax profile.
use crate::theme::{self, color};
use gpui_kit::{
    App, FontWeight,
    assets::IconName as I,
    component::{ActiveTheme, Icon, Sizable, h_flex, text::TextView, v_flex},
    div,
    prelude::*,
    px,
};
use murmur_core::appearance::server::{Palette, Theme};

fn sidebar(p: &Palette, compact: bool) -> impl IntoElement + use<> {
    let bg = p.sidebar_bg;
    let active = bg.mix(p.sidebar_text_active_border, 0.22);
    let status = [p.online_indicator, p.away_indicator, p.dnd_indicator];
    h_flex()
        .items_stretch()
        .flex_shrink_0()
        .child(div().w(px(10.)).bg(color(p.sidebar_team_bar_bg)))
        .child(
            v_flex()
                .bg(color(bg))
                .text_color(color(p.sidebar_text.readable_on(bg)))
                .w(px(if compact { 126. } else { 180. }))
                .gap_1()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(color(p.sidebar_header_bg))
                        .text_color(color(
                            p.sidebar_header_text_color.readable_on(p.sidebar_header_bg),
                        ))
                        .font_weight(FontWeight::BOLD)
                        .child("Studio"),
                )
                .child(
                    h_flex()
                        .mx_1()
                        .gap_1()
                        .rounded_md()
                        .py_1()
                        .px_2()
                        .bg(color(active))
                        .text_color(color(p.sidebar_text_active_color.readable_on(active)))
                        .border_l_2()
                        .border_color(color(p.sidebar_text_active_border))
                        .child(Icon::new(I::Hash).small())
                        .child("Design"),
                )
                .child(
                    h_flex()
                        .mx_1()
                        .gap_1()
                        .rounded_md()
                        .py_1()
                        .px_2()
                        .text_color(color(p.sidebar_unread_text.readable_on(bg)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(Icon::new(I::Hash).small())
                        .child(div().flex_1().min_w_0().truncate().child("Launch"))
                        .child(
                            div()
                                .rounded_full()
                                .px_1p5()
                                .text_xs()
                                .bg(color(p.mention_bg))
                                .text_color(color(p.mention_color.readable_on(p.mention_bg)))
                                .child("2"),
                        ),
                )
                .child(
                    h_flex()
                        .mx_1()
                        .gap_1()
                        .rounded_md()
                        .py_1()
                        .px_2()
                        .bg(color(p.sidebar_text_hover_bg))
                        .text_color(color(p.sidebar_text.readable_on(p.sidebar_text_hover_bg)))
                        .child(Icon::new(I::Hash).small())
                        .child("Social"),
                )
                .child(
                    h_flex()
                        .px_3()
                        .py_1()
                        .gap_2()
                        .children(status.map(|rgb| {
                            div()
                                .rounded_full()
                                .size(px(10.))
                                .bg(color(rgb))
                                .border_1()
                                .border_color(color(bg.marker_on(rgb)))
                        }))
                        .when(!compact, |d| d.child("Team")),
                ),
        )
}

fn conversation(p: &Palette, compact: bool, cx: &App) -> impl IntoElement + use<> {
    let bg = p.center_channel_bg;
    let separator = color(p.new_message_separator.readable_on(bg));
    let rule = || div().flex_1().h(px(1.)).bg(separator);
    v_flex()
        .flex_1()
        .min_w_0()
        .justify_center()
        .bg(color(bg))
        .text_color(color(p.center_channel_color.readable_on(bg)))
        .p_3()
        .gap_2()
        .child(
            h_flex()
                .gap_2()
                .text_xs()
                .text_color(separator)
                .child(rule())
                .child("New messages")
                .child(rule()),
        )
        .child(
            h_flex()
                .gap_1()
                .flex_wrap()
                .child(
                    div()
                        .rounded_sm()
                        .px_1()
                        .bg(color(p.mention_highlight_bg))
                        .text_color(color(
                            p.mention_highlight_link.readable_on(p.mention_highlight_bg),
                        ))
                        .child("@alex"),
                )
                .child("Can you review the")
                .child(
                    div()
                        .text_color(color(p.link_color.readable_on(bg)))
                        .underline()
                        .child("release notes?"),
                ),
        )
        .child(
            TextView::markdown("theme-code-sample", "```rust\nlet build = 42;\n```")
                .style(theme::code_style(cx.theme()))
                .text_size(px(13.)),
        )
        .child(
            h_flex()
                .gap_2()
                .child(
                    Icon::new(I::TriangleAlert)
                        .small()
                        .text_color(color(p.error_text_color.readable_on(bg))),
                )
                .when(!compact, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(color(p.error_text_color.readable_on(bg)))
                            .child("Delivery failed"),
                    )
                })
                .child(div().flex_1())
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(color(p.button_bg))
                        .text_color(color(p.button_color.readable_on(p.button_bg)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Retry"),
                ),
        )
}

pub(super) fn preview(t: &Theme, compact: bool, cx: &App) -> impl IntoElement + use<> {
    let p = &theme::display_colors(t.colors());
    h_flex()
        .w_full()
        .items_stretch()
        .text_sm()
        .rounded_lg()
        .overflow_hidden()
        .border_1()
        .border_color(cx.theme().border)
        .child(sidebar(p, compact))
        .child(conversation(p, compact, cx))
}
