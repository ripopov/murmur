use crate::{Murmur, profiles::prefilled};
use gpui_kit::{
    Entity, FontWeight, Window,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{ProfileChange, Status};

const DURATIONS: [(&str, &str); 7] = [
    ("", "Never"),
    ("thirty_minutes", "30 minutes"),
    ("one_hour", "1 hour"),
    ("four_hours", "4 hours"),
    ("today", "Today"),
    ("this_week", "This week"),
    ("date_and_time", "Choose time"),
];
const SUGGESTIONS: [(&str, &str, &str); 5] = [
    ("calendar", "In a meeting", "one_hour"),
    ("hamburger", "Out for lunch", "thirty_minutes"),
    ("sneezing_face", "Out sick", "today"),
    ("house", "Working from home", "today"),
    ("palm_tree", "On a vacation", "this_week"),
];

pub fn emoji(name: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    emojis::get_by_shortcode(name).map_or_else(|| format!(":{name}:"), |e| e.as_str().into())
}
pub fn status_label(status: &Status) -> String {
    format!("{}  {}", emoji(&status.emoji), status.text)
        .trim()
        .to_owned()
}

fn local_expiry(status: &Status) -> String {
    if status.duration != "date_and_time" {
        return String::new();
    }
    status.expires_at.parse::<jiff::Timestamp>().map_or_else(
        |_| String::new(),
        |t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}
pub struct StatusEditor {
    text: Entity<InputState>,
    icon: Entity<InputState>,
    duration: String,
    date: Entity<InputState>,
    dnd: bool,
    pub recent: Vec<Status>,
}
impl StatusEditor {
    pub fn new(source: &Status, dnd: bool, w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let icon = prefilled("Emoji name", &source.emoji, w, cx);
        cx.subscribe(&icon, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        Self {
            text: prefilled("What’s happening?", &source.text, w, cx),
            icon,
            date: prefilled("YYYY-MM-DD HH:MM", &local_expiry(source), w, cx),
            duration: source.duration.clone(),
            dnd,
            recent: vec![],
        }
    }
    fn select(&mut self, row: &Status, w: &mut Window, cx: &mut Context<Murmur>) {
        self.text
            .update(cx, |v, cx| v.set_value(row.text.clone(), w, cx));
        self.icon
            .update(cx, |v, cx| v.set_value(row.emoji.clone(), w, cx));
        self.date
            .update(cx, |v, cx| v.set_value(local_expiry(row), w, cx));
        self.duration.clone_from(&row.duration);
        cx.notify();
    }
    fn change(&self, cx: &Context<Murmur>) -> ProfileChange {
        let local = self.date.read(cx).value().to_string();
        if self.dnd {
            return ProfileChange::Availability("dnd".into(), self.duration.clone(), local);
        }
        let status = Status {
            emoji: self.icon.read(cx).value().to_string(),
            text: self.text.read(cx).value().to_string(),
            duration: self.duration.clone(),
            expires_at: String::new(),
        };
        ProfileChange::Custom(status, local)
    }
    fn suggestions(&self) -> Vec<Status> {
        SUGGESTIONS
            .iter()
            .filter(|(emoji, text, _)| {
                !self
                    .recent
                    .iter()
                    .any(|r| r.emoji == *emoji && r.text == *text)
            })
            .map(|&(emoji, text, duration)| Status {
                emoji: emoji.into(),
                text: text.into(),
                duration: duration.into(),
                expires_at: String::new(),
            })
            .collect()
    }
    fn recent(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let options = self.suggestions();
        v_flex().gap_1().children(
            self.recent
                .iter()
                .chain(&options)
                .enumerate()
                .map(|(i, row)| {
                    let target = row.clone();
                    let remove = row.clone();
                    v_flex()
                        .gap_1()
                        .when(i == 0 && !self.recent.is_empty(), |d| {
                            d.child("Recent statuses")
                        })
                        .when(i == self.recent.len(), |d| {
                            d.child(div().pt_2().child("Suggestions"))
                        })
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new(("choose", i))
                                        .ghost()
                                        .label(status_label(row))
                                        .on_click(cx.listener(move |v: &mut Murmur, _, w, cx| {
                                            if let Some(editor) = &mut v.contacts.editor {
                                                editor.select(&target, w, cx);
                                            }
                                        })),
                                )
                                .when(i < self.recent.len(), |d| {
                                    d.child(
                                        Button::new(("remove", i))
                                            .small()
                                            .label("Remove")
                                            .on_click(cx.listener(
                                                move |v: &mut Murmur, _, _, _| {
                                                    v.change(ProfileChange::RemoveRecent(
                                                        remove.clone(),
                                                    ));
                                                },
                                            )),
                                    )
                                }),
                        )
                }),
        )
    }
    fn emojis(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let query = self.icon.read(cx).value().to_lowercase();
        let term = query.trim_matches(':');
        let icons = if term.is_empty() {
            vec![
                "calendar",
                "speech_balloon",
                "headphones",
                "computer",
                "rocket",
                "coffee",
                "house",
                "pizza",
                "wave",
                "eyes",
                "sparkles",
                "heart",
            ]
        } else {
            emojis::iter()
                .flat_map(emojis::Emoji::shortcodes)
                .filter(|s| s.contains(term))
                .take(12)
                .collect()
        };
        h_flex()
            .flex_wrap()
            .gap_1()
            .children(icons.into_iter().enumerate().map(|(i, name)| {
                Button::new(("emoji", i))
                    .ghost()
                    .label(emoji(name))
                    .tooltip(name)
                    .on_click(cx.listener(move |v: &mut Murmur, _, w, cx| {
                        if let Some(editor) = &v.contacts.editor {
                            editor.icon.update(cx, |s, cx| s.set_value(name, w, cx));
                        }
                    }))
            }))
    }
    pub fn view(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let title = if self.dnd {
            "Do not disturb"
        } else {
            "Custom status"
        };
        v_flex()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .when(!self.dnd, |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .child(div().w(px(118.)).child(Input::new(&self.icon)))
                        .child(Input::new(&self.text)),
                )
                .child(self.emojis(cx))
            })
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Clear after"),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(DURATIONS.into_iter().enumerate().map(|(i, (key, label))| {
                        Button::new(("expiration", i))
                            .small()
                            .label(label)
                            .when(key == self.duration, ButtonVariants::primary)
                            .on_click(cx.listener(move |v: &mut Murmur, _, _, cx| {
                                if let Some(editor) = &mut v.contacts.editor {
                                    key.clone_into(&mut editor.duration);
                                }
                                cx.notify();
                            }))
                    })),
            )
            .when(self.duration == "date_and_time", |d| {
                d.child("Local date and time").child(Input::new(&self.date))
            })
            .child(
                Button::new("save-status")
                    .primary()
                    .label(if self.dnd {
                        "Turn on Do not disturb"
                    } else {
                        "Save status"
                    })
                    .on_click(cx.listener(|v: &mut Murmur, _, _, cx| {
                        if let Some(editor) = &v.contacts.editor {
                            v.change(editor.change(cx));

                            cx.notify();
                        }
                    })),
            )
            .when(!self.dnd, |d| d.child(self.recent(cx)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_shortcodes_and_text() {
        let mut status = Status {
            emoji: "rocket".into(),
            ..Status::default()
        };
        assert_eq!(status_label(&status), "🚀");
        status.emoji = "my_server".into();
        status.text = "Busy".into();
        assert_eq!(status_label(&status), ":my_server:  Busy");
        status.emoji.clear();
        assert_eq!(status_label(&status), "Busy");
    }
}
