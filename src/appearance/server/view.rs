use super::{Editor, Group, Murmur, Panel, Scope, preview::preview};
use crate::{appearance::view::color_fields, theme::icon};
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        scroll::ScrollableElement,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::appearance::server::Code;

fn label(text: impl Into<String>) -> gpui_kit::Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

impl Editor {
    fn destination(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let options = [
            (
                Scope::Team(self.team.clone()),
                "This team",
                "This team (Alt+T)",
                !self.team.is_empty(),
            ),
            (
                Scope::Everywhere,
                "All teams",
                "Replace team overrides (Alt+A)",
                true,
            ),
            (
                Scope::Inherit(self.team.clone()),
                "Use default",
                "Remove this team's override (Alt+I)",
                self.original.has_override(&self.team),
            ),
        ];
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(label("Apply to").text_sm().mr_2())
            .children(
                options
                    .into_iter()
                    .filter(|v| v.3)
                    .map(|(scope, title, tip, _)| {
                        Button::new(title)
                            .small()
                            .ghost()
                            .label(title)
                            .tooltip(tip)
                            .aria_selected(scope == self.scope)
                            .when(scope == self.scope, ButtonVariants::secondary)
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.remote_scope(scope.clone(), cx)),
                            )
                    }),
            )
    }

    fn tools(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .flex_wrap()
            .when(self.policy.custom, |d| {
                d.child(
                    Button::new("remote-custom")
                        .small()
                        .label(if self.group.is_none() {
                            "Customize"
                        } else {
                            "Hide colors"
                        })
                        .aria_expanded(self.group.is_some())
                        .toggled(self.group.is_some())
                        .tooltip("Custom colors (Ctrl+E)")
                        .on_click(cx.listener(|v, _, w, cx| v.custom_colors(w, cx))),
                )
                .child(
                    Button::new("remote-local")
                        .small()
                        .ghost()
                        .label("Use local palette")
                        .tooltip("Convert the selected local colors (Alt+L)")
                        .on_click(cx.listener(|v, _, _, cx| v.import_local_theme(cx))),
                )
            })
            .child(
                Button::new("remote-copy")
                    .small()
                    .ghost()
                    .label("Copy JSON")
                    .tooltip("Copy Mattermost theme (Ctrl+C)")
                    .on_click(cx.listener(|v, _, _, cx| v.copy_remote(cx))),
            )
            .when(self.policy.enabled, |d| {
                d.child(
                    Button::new("remote-paste")
                        .small()
                        .ghost()
                        .label("Paste JSON")
                        .tooltip("Paste Mattermost theme (Ctrl+V)")
                        .on_click(cx.listener(|v, _, _, cx| v.paste_remote(cx))),
                )
            })
    }
    fn custom(&self, group: Group, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let groups = [
            (Group::Sidebar, "Sidebar", "Sidebar and team colors (Alt+1)"),
            (
                Group::Messages,
                "Messages",
                "Message, link and button colors (Alt+2)",
            ),
            (
                Group::Indicators,
                "Indicators",
                "Status, badge and mention colors (Alt+3)",
            ),
            (Group::Code, "Code", "Code highlighting (Alt+4)"),
        ];
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children(groups.into_iter().map(|(value, name, tip)| {
                        Button::new(name)
                            .small()
                            .ghost()
                            .label(name)
                            .tooltip(tip)
                            .aria_selected(group == value)
                            .when(group == value, ButtonVariants::primary)
                            .on_click(
                                cx.listener(move |v, _, w, cx| v.custom_group(Some(value), w, cx)),
                            )
                    })),
            )
            .when_else(
                group == Group::Code,
                |d| d.child(self.syntax(cx)),
                |d| d.child(color_fields(&self.controls, cx)),
            )
    }
    fn syntax(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let options = [
            (Code::GitHub, "GitHub"),
            (Code::Monokai, "Monokai"),
            (Code::SolarizedLight, "Solarized Light"),
            (Code::SolarizedDark, "Solarized Dark"),
        ];
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(label("Code").text_sm())
            .children(options.into_iter().map(|(code, name)| {
                Button::new(name)
                    .small()
                    .ghost()
                    .label(name)
                    .when(code == Code::GitHub, |b| b.track_focus(&self.first_code))
                    .aria_selected(code == self.selected.code())
                    .when(code == self.selected.code(), ButtonVariants::secondary)
                    .on_click(cx.listener(move |v, _, _, cx| v.select_code(code, cx)))
            }))
    }

    fn notice(&self) -> String {
        if self.loading.is_some() {
            return "Loading your Mattermost themes…".into();
        }
        if self.pending.is_some() {
            return "Saving and verifying your theme…".into();
        }
        if !self.message.is_empty() {
            return self.message.clone();
        }
        if self.stale || !self.original.complete() {
            return "Themes changed. Reload to review the current settings (Ctrl+R).".into();
        }
        if !self.policy.enabled {
            return "Your server manages theme selection. You can still follow its theme here."
                .into();
        }
        if !self.policy.custom {
            return "The server allows preset themes only.".into();
        }
        String::new()
    }
    fn description(&self) -> String {
        match self.scope {
            Scope::Everywhere => match self.original.overrides() {
                0 => "Set the theme for all your teams.".into(),
                1 => "Set the account theme and remove one team override.".into(),
                n => format!("Set the account theme and remove {n} team overrides."),
            },
            Scope::Team(_) => format!("Only {} will use this theme.", self.team_name),
            Scope::Inherit(_) => format!(
                "Remove the override for {} and use the account default.",
                self.team_name
            ),
        }
    }

    fn controls(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .gap_3()
            .when(self.policy.enabled, |d| d.child(self.destination(cx)))
            .when(self.policy.enabled, |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .children(self.policy.choices().map(|t| {
                            Panel::tile(
                                Some(t),
                                t.name().to_owned(),
                                &t.scheme(),
                                t == self.preview(),
                                cx,
                            )
                        })),
                )
            })
            .child(self.tools(cx))
            .when_some(self.group, |d, group| d.child(self.custom(group, cx)))
    }
    fn footer(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("server-back")
                    .ghost()
                    .disabled(self.pending.is_some())
                    .label(if self.confirm { "Keep editing" } else { "Back" })
                    .tooltip("Back (Esc)")
                    .on_click(cx.listener(|v, _, w, cx| v.close_remote(false, w, cx))),
            )
            .child(div().flex_1().min_w_0())
            .when(!self.confirm, |d| {
                d.child(
                    Button::new("server-follow")
                        .ghost()
                        .label(if compact {
                            "Follow"
                        } else {
                            "Follow saved theme"
                        })
                        .disabled(!self.can_follow())
                        .tooltip("Use the existing server theme in Murmur (Alt+F)")
                        .on_click(cx.listener(|v, _, w, cx| v.close_remote(true, w, cx))),
                )
            })
            .when(self.policy.enabled, |d| {
                d.child(
                    Button::new("server-save")
                        .primary()
                        .disabled(!self.can_save())
                        .label(if self.confirm {
                            "Save & follow"
                        } else {
                            "Review changes"
                        })
                        .tooltip("Review and confirm (Ctrl+Enter)")
                        .on_click(cx.listener(|v, _, w, cx| v.save_remote(w, cx))),
                )
            })
    }
    fn body(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let notice = self.notice();
        let content = v_flex()
            .flex_shrink_0()
            .p_4()
            .gap_3()
            .when(self.confirm, |d| {
                d.child(label("Save to Mattermost?").text_xl())
                    .child(self.description())
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("This updates your other clients and saves your pending Appearance changes here."),
                    )
            })
            .when(self.editable(), |d| d.child(self.controls(cx)))
            .when(!notice.is_empty(), |d| {
                d.child(div()
                    .id("theme-feedback")
                    .role(gpui_kit::Role::Status)
                    .aria_label(notice.clone())
                    .rounded_md().p_2().text_sm().bg(cx.theme().muted).child(notice))
            })
            .child(
                h_flex().gap_3()
                    .child(label(format!("{} preview", self.preview().scheme().name)).text_sm())
                    .when(self.preview().name() == "custom", |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(if compact {
                                    "Contrast adapts locally"
                                } else {
                                    "Murmur adjusts contrast for display. Your colors sync as entered."
                                }),
                        )
                    }),
            )
            .child(preview(self.preview(),compact,cx))
            .when(self.editable() && self.policy.enabled, |d| {
                d.child(div().text_sm().text_color(cx.theme().muted_foreground).child(self.description()))
            });
        v_flex()
            .min_h_0()
            .overflow_y_scrollbar()
            .id(if self.confirm {
                "mattermost-theme-review"
            } else {
                "mattermost-theme-body"
            })
            .child(content)
    }

    pub(in crate::appearance) fn render(
        &self,
        form: &Panel,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let title = if self.confirm {
            format!(
                "Save {} to Mattermost? {}",
                self.preview().scheme().name,
                self.description()
            )
        } else {
            "Mattermost themes".to_owned()
        };
        v_flex()
            .id("mattermost-theme-dialog")
            .role(gpui_kit::Role::Dialog)
            .aria_label(title)
            .aria_description(if self.confirm {
                "This updates your other clients and saves pending Appearance changes here."
                    .to_owned()
            } else {
                self.description()
            })
            .track_focus(&form.focus)
            .tab_group()
            .size_full()
            .justify_center()
            .items_center()
            .when(!compact, Styled::p_4)
            .bg(cx.theme().sidebar)
            .child(
                v_flex()
                    .max_h_full()
                    .w_full()
                    .max_w(px(836.))
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(
                        h_flex()
                            .p_3()
                            .gap_3()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .child(Icon::new(I::Cloud).text_color(cx.theme().primary))
                            .child(
                                label("Mattermost themes")
                                    .text_xl()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            )
                            .when(self.editable(), |d| {
                                d.child(
                                    icon(
                                        "reload-themes",
                                        I::RefreshCw,
                                        "Reload saved themes (Ctrl+R)",
                                    )
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.open_server_theme(w, cx)),
                                    ),
                                )
                            }),
                    )
                    .child(self.body(compact, cx))
                    .child(self.footer(compact, cx)),
            )
    }
}
