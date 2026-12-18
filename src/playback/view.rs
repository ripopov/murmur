use super::{Action, Deck, Position};
use crate::{Murmur, theme::icon, transfers};
use gpui_kit::{
    SharedString, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        slider::Slider,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Attachment,
    media::{Kind, elapsed},
};

const RATES: [f32; 5] = [1., 1.25, 1.5, 2., 0.75];

impl Deck {
    fn controls(&self, p: Position, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (symbol, name) = if p.ended {
            (I::RotateCcw, "Replay")
        } else if p.playing {
            (I::Pause, "Pause")
        } else {
            (I::Play, "Resume")
        };
        let stamp = elapsed(p.elapsed.as_secs());
        let duration = p.duration.map_or_else(
            || stamp.clone(),
            |d| format!("{stamp} / {}", elapsed(d.as_secs())),
        );
        let mute = self.muted || self.volume == 0.;
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                icon("toggle", symbol, name)
                    .small()
                    .primary()
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.command(Action::Toggle);
                        cx.notify();
                    })),
            )
            .child(div().text_sm().child(duration))
            .child(
                div()
                    .min_w(px(70.))
                    .flex_1()
                    .when(p.duration.is_some(), |d| {
                        d.child(
                            Slider::new(&self.seek)
                                .horizontal()
                                .accessibility_label("Playback position in seconds"),
                        )
                    }),
            )
            .child(
                Button::new("rate")
                    .ghost()
                    .small()
                    .label(format!("{}×", RATES[self.speed]))
                    .tooltip("Playback speed")
                    .accessibility_label("Change playback speed")
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.speed = (v.speed + 1) % RATES.len();
                        v.command(Action::Speed(RATES[v.speed]));
                        cx.notify();
                    })),
            )
            .child(
                icon(
                    "mute",
                    if mute { I::VolumeX } else { I::Volume2 },
                    if mute { "Unmute" } else { "Mute" },
                )
                .small()
                .on_click(cx.listener(move |v, _, w, cx| {
                    v.muted = !mute;
                    if v.volume == 0. {
                        v.volume = 1.;
                    }
                    let level = if v.muted { 0. } else { v.volume };
                    v.level.update(cx, |v, cx| v.set_value(level, w, cx));
                    v.command(Action::Volume(level));
                    cx.notify();
                })),
            )
            .child(
                div().w(px(76.)).child(
                    Slider::new(&self.level)
                        .horizontal()
                        .accessibility_label("Playback volume"),
                ),
            )
    }
}

impl Render for Deck {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let popped = self.stage.window == Some(w.window_handle());
        let body = v_flex()
            .w_full()
            .gap_1()
            .when(popped, |d| {
                d.size_full()
                    .p_3()
                    .bg(cx.theme().background)
                    .text_color(cx.theme().foreground)
                    .child(self.header(!crate::chrome::visible(w), cx))
            })
            .when(self.kind == Kind::Video, |d| {
                d.child(self.screen(popped, cx))
            })
            .when_some(self.position, |d, p| d.child(self.controls(p, cx)))
            .when(self.position.is_none() && self.status.is_none(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "Loading media · {}",
                            transfers::label(self.progress)
                        )),
                )
            })
            .when_some(self.status, |d, message| {
                d.child(div().text_sm().text_color(cx.theme().danger).child(message))
            });
        if popped {
            crate::chrome::frame("Murmur · Media", body, w, cx, |_, w, cx| {
                crate::placement::Surface::Media.capture(w, cx);
                w.remove_window();
            })
            .into_any_element()
        } else {
            body.into_any_element()
        }
    }
}

impl Murmur {
    pub fn media_card(
        &self,
        file: &Attachment,
        post: &str,
        kind: Kind,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let deck = self.playing(&file.id, post).cloned();
        let separate = deck.as_ref().and_then(|v| v.read(cx).stage.window);
        let active = deck.clone();
        let voice = murmur_core::voice::label(&file.name);
        let symbol = match kind {
            Kind::Audio if voice.is_some() => I::Mic,
            Kind::Audio => I::Music,
            Kind::Video => I::Film,
        };
        let (action, label) = if deck.is_some() {
            (I::X, "Close")
        } else {
            (I::Play, "Play")
        };
        let item = file.clone();
        let post = post.to_owned();
        v_flex()
            .w_full()
            .min_w_0()
            .max_w(px(640.))
            .gap_2()
            .rounded_lg()
            .p_2()
            .bg(cx.theme().sidebar_accent.opacity(0.65))
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(symbol).small().text_color(cx.theme().primary))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(voice.unwrap_or_else(|| file.name.clone())),
                    )
                    .child(
                        Button::new(SharedString::from(format!("play-{}", file.id)))
                            .small()
                            .icon(action)
                            .label(label)
                            .accessibility_label(format!("{label} {}", file.name))
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.toggle_media(&item, &post, cx)),
                            ),
                    )
                    .when_some(active, |d, view| {
                        d.child(
                            icon(
                                SharedString::from(format!("expand-{}", file.id)),
                                I::ExternalLink,
                                "Open player window",
                            )
                            .small()
                            .on_click(move |_, _, cx| view.update(cx, Deck::expand)),
                        )
                    })
                    .child(Self::save_file(file, cx))
                    .child(self.download_button(file, cx)),
            )
            .children(deck.filter(|_| separate.is_none()))
    }
}
