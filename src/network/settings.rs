use crate::Murmur;
use gpui_kit::{
    Entity, Focusable, FontWeight, KeystrokeEvent, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::fallback::Intervals;

pub struct Panel {
    posts: Entity<InputState>,
    counts: Entity<InputState>,
    invalid: bool,
}

impl Murmur {
    pub fn connection_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.me.is_empty() || self.network.panel.is_some() {
            return;
        }
        self.leave_typing();
        self.browser.popup = crate::sidebar::Popup::None;
        let mut field = |value: u32| {
            let input = crate::input("Seconds", w, cx);
            input.update(cx, |f, cx| f.set_value(value.to_string(), w, cx));
            input
        };
        let posts = field(self.state.polling.posts());
        let counts = field(self.state.polling.activity());
        posts.read(cx).focus_handle(cx).focus(w, cx);
        self.network.panel = Some(Panel {
            posts,
            counts,
            invalid: false,
        });
        cx.notify();
    }

    fn reset_intervals(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.network.panel {
            let defaults = Intervals::default();
            for (field, value) in [
                (&panel.posts, defaults.posts()),
                (&panel.counts, defaults.activity()),
            ] {
                field.update(cx, |v, cx| v.set_value(value.to_string(), w, cx));
            }
            panel.invalid = false;
            cx.notify();
        }
    }

    fn finish_connection_settings(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.network.panel else {
            return;
        };
        if save {
            let number = |input: &Entity<InputState>| {
                input
                    .read(cx)
                    .value()
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|v| (1..=86400).contains(v))
            };
            let (posts, counts) = (number(&panel.posts), number(&panel.counts));
            let (Some(a), Some(b)) = (posts, counts) else {
                panel.invalid = true;
                let invalid = if posts.is_none() {
                    &panel.posts
                } else {
                    &panel.counts
                };
                invalid.read(cx).focus_handle(cx).focus(w, cx);
                cx.notify();
                return;
            };
            let intervals = Intervals::new(a, b);
            if intervals != self.state.polling {
                self.state.polling = intervals;
                self.network.polls = murmur_core::fallback::Poller::default();
                self.persist();
                self.poll_changes();
            }
        }
        self.network.panel = None;
        w.blur(cx);
        if !self.channel.is_empty() {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }

    fn disconnect_account(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.finish_connection_settings(false, w, cx);
        self.save(cx);
        self.request(murmur_core::Command::Disconnect);
    }

    pub fn connection_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        match e.keystroke.key.as_str() {
            "d" if e.keystroke.modifiers.control && e.keystroke.modifiers.shift => {
                self.disconnect_account(w, cx);
                cx.stop_propagation();
                w.prevent_default();
            }
            "escape" => self.finish_connection_settings(false, w, cx),
            "enter" | "return" if e.keystroke.modifiers.control => {
                self.finish_connection_settings(true, w, cx);
            }
            "tab" => {
                if let Some(panel) = &self.network.panel {
                    let posts = panel.posts.read(cx).focus_handle(cx);
                    let counts = panel.counts.read(cx).focus_handle(cx);
                    if posts.is_focused(w) {
                        counts.focus(w, cx);
                    } else {
                        posts.focus(w, cx);
                    }
                    cx.stop_propagation();
                }
            }
            _ => {}
        }
    }
}

impl Panel {
    pub fn render(
        &self,
        v: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let row = |title: &'static str, field: &Entity<InputState>| {
            h_flex()
                .w_full()
                .gap_3()
                .child(div().min_w_0().flex_1().child(title))
                .child(div().w(px(90.)).child(Input::new(field).aria_label(title)))
                .child(div().text_sm().text_color(muted).child("sec"))
        };
        v_flex().size_full().justify_center().items_center().bg(cx.theme().sidebar)
            .when(!compact,Styled::p_5)
            .child(v_flex().w_full().max_w(px(528.)).p_5().gap_4().rounded_lg().border_1()
                .border_color(cx.theme().border).bg(cx.theme().background).text_color(cx.theme().foreground)
                .child(h_flex().gap_2().child(Icon::new(I::Globe)).child(div().font_weight(FontWeight::SEMIBOLD).text_lg().child("Connection settings")))
                .child(if v.network.waiting() {
                    v.connection_status(cx).into_any_element()
                } else {
                    let online = v.network.link.as_ref().is_some_and(murmur_core::Connection::online);
                    h_flex().gap_2().text_sm().text_color(muted)
                        .child(Icon::new(if online { I::Check } else { I::RefreshCw }).small())
                        .child(if online {"Live updates connected"} else {"Connecting to live updates…"}).into_any_element()
                })
                .child(div().text_sm().text_color(muted)
                    .child("If the live connection drops, Murmur checks this account for changes over HTTP until live updates resume."))
                .child(row("Open channels and threads", &self.posts))
                .child(row("Unread counts in other channels", &self.counts))
                .child(div().text_sm().text_color(if self.invalid {cx.theme().danger} else {muted})
                    .child("Enter whole seconds from 1 to 86,400."))
                .child(h_flex().flex_wrap().gap_2().justify_between()
                    .child(Button::new("network-disconnect").ghost().label("Disconnect")
                        .tooltip("Pause this account and keep its saved login (Ctrl+Shift+D)")
                        .on_click(cx.listener(|v,_,w,cx|v.disconnect_account(w,cx))))
                    .child(Button::new("network-defaults").ghost().label("Use defaults")
                        .on_click(cx.listener(|v,_,w,cx| v.reset_intervals(w,cx))))
                    .child(h_flex().gap_2()
                        .child(Button::new("network-back").label("Cancel").tooltip("Cancel (Esc)")
                            .on_click(cx.listener(|v,_,w,cx| v.finish_connection_settings(false,w,cx))))
                        .child(Button::new("network-save").primary().label("Save").tooltip("Save (Ctrl+Enter)")
                            .on_click(cx.listener(|v,_,w,cx| v.finish_connection_settings(true,w,cx)))))))
    }
}
