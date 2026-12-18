use super::{Mode, Murmur};
use crate::theme::icon;
use gpui_kit::{
    MouseButton,
    assets::IconName as I,
    component::{ActiveTheme, Icon, Sizable, button::ButtonVariants, h_flex, tooltip::Tooltip},
    div,
    prelude::*,
    px,
};
use murmur_core::media::elapsed;

impl Murmur {
    pub fn microphone(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mode = self.voice.as_ref().map(|r| r.mode);
        let danger = matches!(mode, Some(Mode::Outside));
        let color = if mode.is_some() {
            cx.theme().danger
        } else {
            cx.theme().primary
        };
        div()
            .id("record-voice")
            .size(px(32.))
            .flex_shrink_0()
            .flex()
            .justify_center()
            .items_center()
            .rounded_md()
            .bg(color)
            .text_color(cx.theme().primary_foreground)
            .when(self.frame.standard && mode.is_none(), |d| {
                d.bg(cx.theme().background)
                    .text_color(cx.theme().muted_foreground)
                    .hover(|d| {
                        d.bg(cx.theme().accent)
                            .text_color(cx.theme().accent_foreground)
                    })
            })
            .cursor_pointer()
            .aria_label("Hold to record a voice message. Ctrl+Shift+R for keyboard recording.")
            .child(Icon::new(if danger { I::Trash } else { I::Mic }).small())
            .when(mode.is_none(), |d| {
                d.tooltip(|w, cx| Tooltip::new("Hold to record • Ctrl+Shift+R").build(w, cx))
            })
            .on_mouse_down(
                MouseButton::Left,
                self.listen(cx, |v, _, w, cx| {
                    v.begin_recording(Mode::Hold, w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                }),
            )
            .on_hover(self.listen(cx, |v, over: &bool, _, cx| {
                if let Some(r) = &mut v.voice
                    && matches!(r.mode, Mode::Hold | Mode::Outside)
                {
                    r.mode = if *over { Mode::Hold } else { Mode::Outside };
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                self.listen(cx, |v, _, w, cx| {
                    if v.voice
                        .as_ref()
                        .is_some_and(|r| matches!(r.mode, Mode::Hold | Mode::Outside))
                    {
                        v.finish_recording(true, w, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                self.listen(cx, |v, _, w, cx| {
                    if v.voice
                        .as_ref()
                        .is_some_and(|r| matches!(r.mode, Mode::Hold | Mode::Outside))
                    {
                        v.finish_recording(false, w, cx);
                        cx.stop_propagation();
                    }
                }),
            )
    }
    pub fn recording_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex().gap_2().when_some(self.voice.as_ref(), |d, r| {
            let label = match r.mode {
                Mode::Keyboard => "Enter to send · Esc to cancel",
                Mode::Hold => "Release to send · Drag away to cancel",
                Mode::Outside => "Release to discard",
                Mode::Finalizing => "Preparing voice message…",
            };
            d.child(
                div()
                    .mx_2()
                    .rounded_full()
                    .size(px(10.))
                    .bg(cx.theme().danger),
            )
            .child(elapsed(r.time.as_secs()))
            .child(
                h_flex()
                    .gap(px(2.))
                    .children(r.peaks.into_iter().map(|peak| {
                        div()
                            .w(px(3.))
                            .h(px(3. + f32::from(peak).sqrt() / 9.))
                            .rounded_full()
                            .bg(cx.theme().primary)
                    })),
            )
            .child(
                div()
                    .truncate()
                    .min_w_0()
                    .text_sm()
                    .flex_1()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .when(r.mode == Mode::Keyboard, |d| {
                d.child(
                    icon("voice-discard", I::Trash, "Discard recording")
                        .on_click(self.listen(cx, |v, _, w, cx| v.finish_recording(false, w, cx))),
                )
                .child(
                    icon("voice-send", I::SendHorizontal, "Send recording")
                        .primary()
                        .on_click(self.listen(cx, |v, _, w, cx| v.finish_recording(true, w, cx))),
                )
            })
            .when(r.mode != Mode::Keyboard, |d| d.child(self.microphone(cx)))
        })
    }
}
