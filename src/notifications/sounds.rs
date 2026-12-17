use super::{
    Form,
    view::{choice, heading, item, note, toggle},
};
use crate::{Murmur, sound, theme::icon};
use gpui_kit::{
    Entity, PathPromptOptions,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        slider::{Slider, SliderEvent, SliderState, SliderValue},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::alerts::{
    Sound,
    sounds::{Mode, Sounds, Theme},
};
const EVENTS: [(Sound, &str); 5] = [
    (Sound::Message, "New message"),
    (Sound::Favorite, "Favorite channel"),
    (Sound::Mention, "Mention"),
    (Sound::Personal, "Personal mention"),
    (Sound::Sent, "Message sent"),
];

pub(super) struct Editor {
    pub settings: Sounds,
    volume: Entity<SliderState>,
    preview: u64,
}

impl Editor {
    pub fn new(settings: Sounds, cx: &mut Context<Murmur>) -> Self {
        let volume = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(f32::from(settings.volume.min(100)))
        });
        cx.subscribe(&volume, |app, source, event: &SliderEvent, cx| {
            if let Some(f) = &mut app.notifications
                && source == f.sounds.volume
                && f.pending.is_none()
                && let SliderEvent::Change(SliderValue::Single(level)) = event
            {
                f.sounds.settings.volume = percent(*level);
                f.message = "";
                cx.notify();
            }
        })
        .detach();
        Self {
            settings,
            volume,
            preview: 0,
        }
    }
}
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The slider supplies whole steps clamped to 0 through 100"
)]
const fn percent(value: f32) -> u8 {
    value.round().clamp(0., 100.) as u8
}

impl Murmur {
    fn preview_tone(&mut self, event: Sound, cx: &mut Context<Self>) {
        let Some(form) = &mut self.notifications else {
            return;
        };
        let Some(cue) = form
            .sounds
            .settings
            .cue(event)
            .filter(|_| form.local.sounds)
        else {
            form.message = "This event is silent with the current settings.";
            cx.notify();
            return;
        };
        form.sounds.preview = form.sounds.preview.wrapping_add(1);
        let id = form.sounds.preview;
        let editor = form.sounds.volume.entity_id();
        form.message = "";
        match sound::play(cue) {
            Err(message) => form.message = message,
            Ok(response) => {
                cx.spawn(async move |this, cx| {
                    if let Ok(Err(message)) = response.recv().await {
                        let _ = this.update(cx, |v, cx| {
                            if let Some(form) = &mut v.notifications
                                && form.sounds.volume.entity_id() == editor
                                && form.sounds.preview == id
                            {
                                form.message = message;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
        }
        cx.notify();
    }
    fn pick_sound(&self, event: Sound, cx: &Context<Self>) {
        let Some(form) = &self.notifications else {
            return;
        };
        let editor = form.sounds.volume.entity_id();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use sound".into()),
        });
        cx.spawn(async move |this, cx| {
            let selected = match prompt.await {
                Ok(Ok(Some(mut paths))) => {
                    let Some(file) = paths.pop() else { return };
                    cx.background_executor()
                        .spawn(async move { sound::validate(&file).map(|()| file) })
                        .await
                }
                Ok(Ok(None)) => return,
                _ => Err("Unable to open the file picker."),
            };
            let _ = this.update(cx, |v, cx| {
                if let Some(f) = &mut v.notifications
                    && f.sounds.volume.entity_id() == editor
                    && f.pending.is_none()
                {
                    match selected {
                        Ok(path) => {
                            f.sounds.settings.modes.insert(event, Mode::File(path));
                            f.message = "";
                        }
                        Err(message) => f.message = message,
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
impl Form {
    fn sound_row(
        &self,
        event: Sound,
        text: &'static str,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let current = self.sounds.settings.mode(event);
        let buttons = [
            (Mode::Inherit, "Use mention"),
            (Mode::Theme, "Theme"),
            (Mode::Off, "Off"),
        ];
        let example = match current {
            Mode::File(path) => path.file_name().map_or_else(
                || "Custom".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            ),
            _ => "Choose file".into(),
        };
        let playing = matches!(current, Mode::File(_));
        let busy = self.pending.is_some();
        item(text, cx).child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(
                    buttons
                        .into_iter()
                        .enumerate()
                        .filter(|(_, (mode, _))| *mode != Mode::Inherit || event == Sound::Personal)
                        .map(|(i, (mode, name))| {
                            Button::new((text, i))
                                .small()
                                .ghost()
                                .label(name)
                                .accessibility_label(format!("{text}, {name}"))
                                .disabled(busy)
                                .when(current == &mode, ButtonVariants::primary)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if let Some(f) = &mut v.notifications {
                                        f.sounds.settings.modes.insert(event, mode.clone());
                                        f.message = "";
                                        cx.notify();
                                    }
                                }))
                        }),
                )
                .child(
                    Button::new((text, 3usize))
                        .small()
                        .ghost()
                        .max_w(px(144.))
                        .icon(I::FolderOpen)
                        .when(playing, ButtonVariants::primary)
                        .label(example)
                        .disabled(busy)
                        .tooltip("Choose WAV, FLAC, M4A, Ogg Vorbis or MP3")
                        .on_click(cx.listener(move |v, _, _, cx| v.pick_sound(event, cx))),
                )
                .child(
                    icon((text, 4usize), I::Play, "Preview sound")
                        .small()
                        .disabled(busy)
                        .accessibility_label(format!("Preview {text}"))
                        .on_click(cx.listener(move |v, _, _, cx| v.preview_tone(event, cx))),
                ),
        )
    }
    pub(super) fn tones(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let settings = &self.sounds.settings;
        v_flex()
            .gap_1()
            .child(heading("Sound theme", cx))
            .child(toggle(
                "Play notification sounds",
                self.local.sounds,
                |f, on| f.local.sounds = on,
                cx,
            ))
            .child(choice(
                "Theme",
                settings.theme,
                &[
                    (Theme::Quiet, "Quiet"),
                    (Theme::Minimal, "Minimal"),
                    (Theme::System, "System"),
                    (Theme::Silent, "Silent"),
                ],
                |f, x| f.sounds.settings.theme = x,
                cx,
            ))
            .child(
                item("Volume", cx).child(
                    h_flex()
                        .gap_3()
                        .w(px(288.))
                        .max_w_full()
                        .child(
                            div().flex_1().min_w_0().child(
                                Slider::new(&self.sounds.volume)
                                    .horizontal()
                                    .accessibility_label("Notification volume")
                                    .disabled(self.pending.is_some()),
                            ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().primary)
                                .w(px(42.))
                                .child(format!("{}%", settings.volume.min(100))),
                        ),
                ),
            )
            .child(heading("Event sounds", cx))
            .child(note(
                "Custom audio plays for up to five seconds. Preview each event before saving.",
                cx,
            ))
            .children(
                EVENTS
                    .into_iter()
                    .map(|(event, label)| self.sound_row(event, label, cx)),
            )
    }
}
