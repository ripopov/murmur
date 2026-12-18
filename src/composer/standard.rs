//! Two-row editor for the full desktop layout. Both sizes use the same
//! input entity, paste handlers and actions. The extra tools stay accessible
//! via the overflow button when the thread pane leaves little space.
use super::{Murmur, TOOLS, icon};
use gpui_kit::{
    Focusable,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::Feature;

impl Murmur {
    fn quick_format(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let options = &self.state.compose;
        let width = self.frame.pane;
        let actions = if options.toolbar || options.hide_shortcuts {
            0
        } else if width >= 660. {
            10
        } else if width >= 560. {
            7
        } else if width >= 500. {
            4
        } else if width >= 412. {
            3
        } else {
            0
        };
        let priority = self.reply.is_empty()
            && (self.config.enabled(Feature::Priority) || self.priority().active());
        h_flex()
            .min_w_0()
            .gap_1()
            .flex_wrap()
            .children(
                [0, 1, 2, 3, 9, 7, 6, 4, 5, 8]
                    .into_iter()
                    .take(actions)
                    .map(|index| {
                        if index == TOOLS.len() {
                            return self.insert_link_button(cx).small();
                        }
                        let (glyph, name, code) = TOOLS[index];
                        icon(("quick-format", index), glyph, name)
                            .small()
                            .on_click(self.listen(cx, move |v, _, w, cx| v.format(code, w, cx)))
                    }),
            )
            .when(priority, |d| d.child(self.priority_button(cx).small()))
            .when(self.can_burn(), |d| d.child(Self::burn_button(cx).small()))
            .child(
                icon(
                    "formatting",
                    I::Ellipsis,
                    if options.toolbar {
                        "Close formatting tools (Ctrl+Down)"
                    } else {
                        "More formatting, paste and send options (Ctrl+Up)"
                    },
                )
                .small()
                .when(options.toolbar, ButtonVariants::primary)
                .on_click(self.listen(cx, |v, _, w, cx| {
                    v.toolbar_visible(!v.state.compose.toolbar);
                    v.composer.read(cx).focus_handle(cx).focus(w, cx);
                    cx.notify();
                })),
            )
    }

    fn toggle_format(&self, cx: &Context<Self>) -> Button {
        let show = self.state.compose.hide_shortcuts;
        let hint = if show {
            "Show formatting"
        } else {
            "Hide formatting"
        };
        Button::new("inline-formatting")
            .small()
            .ghost()
            .label("Aa")
            .accessibility_label(hint)
            .tooltip(hint)
            .on_click(self.listen(cx, move |v, _, w, cx| {
                v.state.compose.hide_shortcuts = !show;
                v.toolbar_visible(false);
                v.composer.read(cx).focus_handle(cx).focus(w, cx);
                cx.notify();
            }))
    }

    fn send_tools(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let empty = self.composer.read(cx).value().trim().is_empty() && !self.has_attachments();
        h_flex()
            .gap_1()
            .flex_none()
            .when(
                self.frame.pane >= 412. && !self.state.compose.toolbar,
                |d| {
                    d.child(self.toggle_format(cx))
                        .child(div().w(px(1.)).h(px(18.)).bg(cx.theme().border))
                },
            )
            .when(self.config.enabled(Feature::Uploads), |d| {
                d.child(self.attach(cx).small())
            })
            .when(self.config.enabled(Feature::EmojiPicker), |d| {
                d.child(self.emoji_button(cx).small())
            })
            .when(self.can_record(cx), |d| d.child(self.microphone(cx)))
            .child(self.send_button(cx).disabled(empty))
            .when(self.config.enabled(Feature::Scheduled), |d| {
                d.child(self.schedule_button(cx).icon(I::ChevronDown).small())
            })
    }

    pub(super) fn standard_compose(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .gap_2()
            .w_full()
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .min_h(px(36.))
                    .child(self.message_input(cx))
                    .when(!self.state.compose.toolbar, |d| {
                        d.child(self.preview_button(cx))
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .justify_between()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.quick_format(cx))
                    .child(self.send_tools(cx)),
            )
    }

    pub(crate) fn composer_status(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex_none()
            .h(px(17.))
            .mx_6()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .truncate()
            .children(self.typing_label())
    }
}
