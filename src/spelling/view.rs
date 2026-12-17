use super::{Command, Murmur, Status};
use crate::theme::icon;
use gpui_kit::{
    Div, FontWeight, SharedString,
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

impl Murmur {
    fn spell_button(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        label: impl Into<SharedString>,
        command: Command,
        cx: &Context<Self>,
    ) -> Button {
        let action = self.proof.action(command);
        Button::new(id)
            .small()
            .label(label.into())
            .on_click(self.listen(cx, move |v, _, w, cx| v.spelling_action(&action, w, cx)))
    }
    fn language_choices(&self, cx: &Context<Self>) -> Div {
        let settings = &self.state.spelling;
        let installed = &self.proof.report.available;
        let selected = settings.selected(installed);
        let info = if self.proof.status == Status::Unavailable {
            "Spelling service unavailable"
        } else if installed.is_empty() {
            "No dictionaries found. Install a system language or Hunspell dictionary and restart Murmur."
        } else if !settings.enabled {
            "Spell checking is off for this account."
        } else {
            "Select one or more languages. Automatic follows the system language and uses US English and Russian when installed."
        };
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(info),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .child(self.spell_button(
                        "toggle-spelling",
                        if settings.enabled {
                            "Disable"
                        } else {
                            "Enable"
                        },
                        Command::Toggle,
                        cx,
                    ))
                    .child(
                        self.spell_button(
                            "automatic-dictionaries",
                            "Automatic",
                            Command::Automatic,
                            cx,
                        )
                        .when(
                            settings.languages.is_empty() && settings.enabled,
                            ButtonVariants::primary,
                        ),
                    )
                    .children(installed.iter().enumerate().map(|(i, locale)| {
                        self.spell_button(
                            ("dict", i),
                            locale.clone(),
                            Command::Language(locale.clone()),
                            cx,
                        )
                        .when(
                            selected.contains(locale) && settings.enabled,
                            ButtonVariants::primary,
                        )
                    })),
            )
            .when(!settings.personal().is_empty(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Personal dictionary"),
                )
                .child(h_flex().flex_wrap().gap_1().children(
                    settings.personal().iter().enumerate().map(|(i, word)| {
                        self.spell_button(
                            ("forget", i),
                            word.clone(),
                            Command::Remove(word.clone()),
                            cx,
                        )
                        .icon(I::X)
                        .tooltip("Remove word")
                    }),
                ))
            })
    }

    fn spell_status(&self, cx: &Context<Self>) -> Option<&'static str> {
        let proof = &self.proof;
        if proof.status == Status::Unavailable {
            Some("Spelling service unavailable")
        } else if !self.state.spelling.enabled {
            Some("Spell checking is off")
        } else if proof.status == Status::Checking {
            Some("Checking spelling…")
        } else if self.composer.read(cx).value().is_empty() {
            Some("Type a message to check its spelling.")
        } else if proof.report.active.is_empty() {
            Some("No active dictionaries. Choose a language.")
        } else {
            None
        }
    }

    fn spell_empty(&self, msg: Option<&'static str>, cx: &Context<Self>) -> Div {
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(msg.unwrap_or("No spelling issues found"))
            .when(!self.state.spelling.enabled, |d| {
                d.child(self.spell_button("enable-spelling", "Enable", Command::Toggle, cx))
            })
    }
    fn spell_review(&self, cx: &Context<Self>) -> Div {
        let proof = &self.proof;
        let msg = self.spell_status(cx);
        let Some(miss) = proof.current().filter(|_| msg.is_none()) else {
            return self.spell_empty(msg, cx);
        };
        let choices = proof.choices();
        let count = proof.report.misses.len();
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .truncate()
                            .min_w_0()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(miss.word.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{} of {count}", proof.cursor + 1)),
                    )
                    .child(
                        icon("previous-error", I::ChevronLeft, "Previous word (Shift+F7)")
                            .small()
                            .disabled(count < 2)
                            .on_click(self.listen(cx, |v, _, _, cx| v.move_word(true, cx))),
                    )
                    .child(
                        icon("next-error", I::ChevronRight, "Next word (F7)")
                            .small()
                            .disabled(count < 2)
                            .on_click(self.listen(cx, |v, _, _, cx| v.move_word(false, cx))),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .when(choices.is_none_or(<[String]>::is_empty), |d| {
                        d.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(if choices.is_some() {
                                    "No alternatives"
                                } else {
                                    "Finding suggestions…"
                                }),
                        )
                    })
                    .children(
                        choices
                            .unwrap_or_default()
                            .iter()
                            .enumerate()
                            .map(|(i, s)| {
                                self.spell_button(
                                    ("correction", i),
                                    s.clone(),
                                    Command::Replace(miss.clone(), s.clone()),
                                    cx,
                                )
                                .when(i == proof.choice, ButtonVariants::primary)
                                .tooltip("Replace word (Enter)")
                            }),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .child(
                        self.spell_button(
                            "ignore-word",
                            "Ignore for this session",
                            Command::Ignore(miss.clone()),
                            cx,
                        )
                        .ghost(),
                    )
                    .child(
                        self.spell_button(
                            "add-word",
                            "Add to dictionary",
                            Command::Add(miss.clone()),
                            cx,
                        )
                        .ghost(),
                    ),
            )
    }

    pub fn spelling_panel(&self, cx: &Context<Self>) -> Option<Div> {
        if !self.proof.open {
            return None;
        }
        let languages = self.proof.languages;
        let title = if languages {
            "Spelling languages"
        } else {
            "Check spelling"
        };
        let toggle = if languages {
            Command::Review(None)
        } else {
            Command::Settings
        };
        Some(
            v_flex()
                .p_2()
                .gap_2()
                .bg(cx.theme().background)
                .rounded_md()
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            self.spell_button(
                                "spell-settings",
                                if languages { "Review" } else { "Languages" },
                                toggle,
                                cx,
                            )
                            .ghost()
                            .icon(I::Languages),
                        )
                        .child(
                            icon("close-spelling", I::X, "Close (Escape)")
                                .small()
                                .on_click(self.listen(cx, |v, _, _, cx| {
                                    v.proof.open = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .id("spelling-body")
                        .max_h(px(185.))
                        .overflow_y_scroll()
                        .child(if languages {
                            self.language_choices(cx)
                        } else {
                            self.spell_review(cx)
                        }),
                ),
        )
    }
}
