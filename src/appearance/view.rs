use super::{Mode, Murmur, Panel};
use crate::theme::{color, icon};
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    base::A11yDisabledExt,
    component::{
        ActiveTheme, Colorize, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        scroll::ScrollableElement,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::appearance::Scheme;

fn label(text: impl Into<String>) -> gpui_kit::Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

pub(super) fn preview(s: &Scheme, compact: bool) -> impl IntoElement + use<> {
    let chat = s.chat;
    let bubble = |own: bool, message: &'static str| {
        let surface = if own { chat.outgoing } else { chat.incoming };
        h_flex().when(own, Styled::justify_end).child(
            v_flex()
                .gap_1()
                .max_w_full()
                .rounded_lg()
                .px_3()
                .py_2()
                .bg(color(surface))
                .text_color(color(s.colors.text.readable_on(surface)))
                .when(!own, |d| {
                    d.child(
                        label("Alex")
                            .text_sm()
                            .text_color(color(s.colors.link.readable_on(surface))),
                    )
                })
                .child(message),
        )
    };
    h_flex()
        .w_full()
        .items_stretch()
        .rounded_lg()
        .overflow_hidden()
        .border_1()
        .border_color(color(s.colors.divider))
        .when(!compact, |row| {
            row.child(
                v_flex()
                    .w(px(182.))
                    .gap_2()
                    .p_3()
                    .bg(color(s.colors.window))
                    .text_color(color(s.colors.header_text.readable_on(s.colors.window)))
                    .child(label("Studio").mb_1())
                    .child(
                        h_flex()
                            .rounded_md()
                            .py_1()
                            .px_2()
                            .gap_2()
                            .bg(color(s.colors.accent))
                            .text_color(color(s.colors.accent_text.readable_on(s.colors.accent)))
                            .child(Icon::new(I::Hash).small())
                            .child(label("Design").text_sm()),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .px_2()
                            .text_sm()
                            .child(Icon::new(I::Hash).small())
                            .child("Town Square"),
                    ),
            )
        })
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .bg(color(chat.background))
                .relative()
                .child(crate::theme::wallpaper(s, true))
                .gap_2()
                .p_3()
                .child(bubble(false, "Can we review the new layout?"))
                .child(bubble(true, "Yes, I’ll share my notes.")),
        )
}

impl Panel {
    fn mode(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex().gap_2().flex_wrap().children(
            [
                (Mode::Light, I::Sun, "Light", "Light (Alt+1)"),
                (Mode::Dark, I::Moon, "Dark", "Dark (Alt+2)"),
                (
                    Mode::System,
                    I::Monitor,
                    "System",
                    "Follow your desktop (Alt+3)",
                ),
            ]
            .into_iter()
            .map(|(mode, image, text, tip)| {
                Button::new(text)
                    .ghost()
                    .when(
                        !self.draft.follow_server && self.draft.mode == mode,
                        ButtonVariants::primary,
                    )
                    .label(text)
                    .icon(image)
                    .tooltip(tip)
                    .on_click(cx.listener(move |v, _, w, cx| v.appearance_mode(mode, w, cx)))
            }),
        )
    }

    pub(super) fn tile(
        server: Option<&'static murmur_core::appearance::server::Theme>,
        id: String,
        scheme: &Scheme,
        selected: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let p = scheme.colors;
        let name = scheme.name.clone();
        let swatches = [p.window, p.accent, scheme.chat.outgoing, p.text];
        v_flex()
            .id(gpui_kit::SharedString::from(format!("palette-{id}")))
            .tab_index(0)
            .role(gpui_kit::Role::Button)
            .aria_label(name.clone())
            .aria_selected(selected)
            .aria_toggled(if selected {
                gpui_kit::Toggled::True
            } else {
                gpui_kit::Toggled::False
            })
            .focus_visible(|s| {
                s.shadow(vec![gpui_kit::BoxShadow {
                    inset: false,
                    color: cx.theme().foreground,
                    offset: gpui_kit::point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                }])
            })
            .w(px(145.))
            .p_2()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .bg(if selected {
                cx.theme().accent
            } else {
                cx.theme().background
            })
            .when(selected, |s| s.text_color(cx.theme().accent_foreground))
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(cx.theme().accent)
                    .text_color(cx.theme().accent_foreground)
            })
            .child(
                h_flex()
                    .rounded_md()
                    .overflow_hidden()
                    .border_1()
                    .border_color(cx.theme().border)
                    .children(
                        swatches
                            .into_iter()
                            .map(|value| div().flex_1().h(px(26.)).bg(color(value))),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .text_sm()
                    .child(label(name).truncate().flex_1().min_w_0())
                    .when(selected, |d| {
                        d.child(Icon::new(I::Check).small().text_color(cx.theme().primary))
                    }),
            )
            .on_click(cx.listener(move |v, _, _, cx| {
                if let Some(t) = server {
                    v.choose_remote(t.clone(), cx);
                } else {
                    v.choose_palette(&id, cx);
                }
            }))
            // Register this custom control's bounds for Kit's focus scrolling.
            .a11y_disabled(false)
    }

    fn palettes(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let selected = self.draft.selected(self.dark).0;
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .justify_between()
                    .child(label(if self.draft.follow_server {
                        "Local palettes"
                    } else {
                        "Palettes"
                    }))
                    .child(
                        h_flex().gap_1().children(
                            [
                                (false, "Light palette", "Choose a light palette (Alt+L)"),
                                (true, "Dark palette", "Choose a dark palette (Alt+D)"),
                            ]
                            .into_iter()
                            .map(|(dark, text, tip)| {
                                Button::new(text)
                                    .ghost()
                                    .small()
                                    .when(self.dark == dark, ButtonVariants::secondary)
                                    .label(text)
                                    .tooltip(tip)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.appearance_class(dark, cx);
                                    }))
                            }),
                        ),
                    ),
            )
            .child(
                h_flex().flex_wrap().gap_2().children(
                    self.draft
                        .choices(self.dark)
                        .into_iter()
                        .map(|(id, scheme)| {
                            Self::tile(None, id.to_owned(), scheme, id == selected, cx)
                        }),
                ),
            )
    }

    fn heading(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .px_5()
            .py_4()
            .gap_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Icon::new(I::Palette).text_color(cx.theme().primary))
            .child(label("Appearance").text_xl().flex_1().min_w_0().truncate())
            .child(
                Button::new("server-themes")
                    .small()
                    .ghost()
                    .icon(I::Cloud)
                    .when(!compact, |b| b.label("Mattermost"))
                    .when(self.draft.follow_server, ButtonVariants::secondary)
                    .accessibility_label("Mattermost themes")
                    .tooltip("Team and account themes (Alt+M)")
                    .on_click(cx.listener(|v, _, w, cx| v.open_server_theme(w, cx))),
            )
            .child(
                Button::new("appearance-fonts")
                    .ghost()
                    .small()
                    .icon(I::Type)
                    .when(!compact, |b| b.label("Text & layout"))
                    .accessibility_label("Text & layout")
                    .tooltip("Fonts and chat layout (Alt+T)")
                    .on_click(cx.listener(|v, _, w, cx| v.edit_fonts(false, w, cx))),
            )
            .child(
                icon("close-appearance", I::X, "Cancel (Esc)")
                    .on_click(cx.listener(|v, _, w, cx| v.appearance_done(false, w, cx))),
            )
    }

    fn footer(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .flex_shrink_0()
            .gap_2()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(muted)
                    .min_w_0()
                    .truncate()
                    .when(!compact, |d| {
                        use murmur_core::appearance::WorkspaceLayout;
                        let label = match self.draft.workspace {
                            WorkspaceLayout::Auto => "Workspace · Auto",
                            WorkspaceLayout::Standard => "Workspace · Standard",
                            WorkspaceLayout::Compact => "Workspace · Compact",
                        };
                        d.child(
                            Button::new("workspace-layout")
                                .small()
                                .icon(I::PanelTop)
                                .label(label)
                                .tooltip("Change workspace layout (Alt+W)")
                                .on_click(cx.listener(|v, _, _, cx| v.cycle_workspace(cx))),
                        )
                    }),
            )
            .child(
                Button::new("discard-appearance")
                    .ghost()
                    .label("Cancel")
                    .on_click(cx.listener(|v, _, w, cx| v.appearance_done(false, w, cx))),
            )
            .child(
                Button::new("save-appearance")
                    .primary()
                    .label("Save changes")
                    .tooltip("Save for this account (Ctrl+Enter)")
                    .on_click(cx.listener(|v, _, w, cx| v.appearance_done(true, w, cx))),
            )
    }

    pub fn render(
        &self,
        w: &gpui_kit::Window,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        if let Some(remote) = &self.remote {
            return remote.render(self, compact, cx).into_any_element();
        }
        if let Some(fonts) = &self.fonts {
            return fonts.render(self, w, compact, cx).into_any_element();
        }
        if let Some(editor) = &self.editor {
            return editor.render(self, compact, cx).into_any_element();
        }
        let selected = if self.draft.follow_server {
            crate::theme::active(cx)
        } else {
            self.draft.selected(self.dark).1
        };
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .tab_group()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(818.))
                    .max_h_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(self.heading(compact, cx))
                    .child(
                        v_flex()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .id("appearance-body")
                            .child(
                                v_flex()
                                    .flex_shrink_0()
                                    .p_5()
                                    .gap_4()
                                    .child(
                                        h_flex()
                                            .gap_3()
                                            .flex_wrap()
                                            .justify_between()
                                            .child(label(if self.draft.follow_server {
                                                "Following Mattermost"
                                            } else {
                                                "Color mode"
                                            }))
                                            .child(self.mode(cx)),
                                    )
                                    .child(self.palettes(cx))
                                    .child(self.actions(cx))
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .gap_2()
                                                    .text_sm()
                                                    .child(label("Preview"))
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .min_w_0()
                                                            .text_color(muted)
                                                            .child(selected.name.clone()),
                                                    ),
                                            )
                                            .child(preview(selected, compact)),
                                    ),
                            ),
                    )
                    .child(self.feedback(cx))
                    .child(self.footer(compact, cx)),
            )
            .into_any_element()
    }
}

use super::editor::Editor;
use gpui_kit::component::{color_picker::ColorSelect, input::Input, slider::Slider};

pub(super) fn color_fields(
    controls: &[super::picker::Field],
    cx: &Context<Murmur>,
) -> impl IntoElement + use<> {
    h_flex()
        .flex_wrap()
        .gap_2()
        .children(controls.iter().map(|(name, state)| {
            let label = state.read(cx).value().map_or_else(
                || format!("{name} color"),
                |value| format!("{name} color, {}", value.to_hex()),
            );
            h_flex()
                .w(px(258.).max(cx.theme().font_size * 16.125))
                .flex_shrink_0()
                .max_w_full()
                .gap_1()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(*name),
                )
                .child(
                    ColorSelect::new(state)
                        .small()
                        .w(px(145.).max(cx.theme().font_size * 9.0625))
                        .max_w_full()
                        .accessibility_label(label),
                )
        }))
}

impl Editor {
    fn header(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let dark = self.palette.dark;
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w(px(144.))
                    .child(Input::new(&self.name).aria_label("Palette name")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .children([(false, "Light"), (true, "Dark")].into_iter().map(
                        |(choice, text)| {
                            Button::new(text)
                                .ghost()
                                .when(choice == dark, ButtonVariants::primary)
                                .label(text)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if let Some(editor) =
                                        v.appearance.as_mut().and_then(|f| f.editor.as_mut())
                                    {
                                        editor.palette.dark = choice;
                                        cx.notify();
                                    }
                                }))
                        },
                    )),
            )
    }

    fn footer(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .gap_2()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("export-edit")
                    .ghost()
                    .label("Export…")
                    .tooltip("Export draft (Ctrl+S)")
                    .on_click(cx.listener(|v, _, _, cx| v.export_palette(cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("cancel-edit")
                    .ghost()
                    .label("Cancel")
                    .tooltip("Discard this edit (Esc)")
                    .on_click(cx.listener(|v, _, w, cx| v.finish_palette(false, false, w, cx))),
            )
            .when(!self.copy_only(), |d| {
                d.child(
                    Button::new("copy-edit")
                        .label("Save as copy")
                        .tooltip("Keep the original (Ctrl+Shift+Enter)")
                        .on_click(cx.listener(|v, _, w, cx| v.finish_palette(true, true, w, cx))),
                )
            })
            .child(
                Button::new("apply-edit")
                    .primary()
                    .label(if self.copy_only() {
                        "Add palette"
                    } else {
                        "Apply"
                    })
                    .tooltip("Apply to the preview (Ctrl+Enter)")
                    .on_click(cx.listener(|v, _, w, cx| v.finish_palette(true, false, w, cx))),
            )
    }

    fn render(
        &self,
        panel: &Panel,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let percent = self.palette.chat.pattern_opacity * 100.;
        v_flex()
            .size_full()
            .track_focus(&panel.focus)
            .bg(cx.theme().sidebar)
            .items_center()
            .justify_center()
            .when(!compact, Styled::p_4)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(834.))
                    .max_h_full()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(
                        h_flex()
                            .gap_2()
                            .px_5()
                            .pt_4()
                            .child(Icon::new(I::Palette).text_color(cx.theme().primary))
                            .child(
                                label(if self.copy_only() {
                                    "New palette"
                                } else {
                                    "Edit palette"
                                })
                                .text_lg(),
                            ),
                    )
                    .child(
                        v_flex()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .id("edit-colors")
                            .child(
                                v_flex()
                                    .p_5()
                                    .gap_3()
                                    .flex_shrink_0()
                                    .child(self.header(cx))
                                    .child(preview(&self.palette, compact))
                                    .child(
                                        h_flex()
                                            .gap_3()
                                            .text_sm()
                                            .child(label("Pattern opacity"))
                                            .child(
                                                div().flex_1().min_w_0().child(
                                                    Slider::new(&self.opacity)
                                                        .horizontal()
                                                        .accessibility_label("Pattern opacity"),
                                                ),
                                            )
                                            .child(
                                                div().w(px(48.)).child(format!("{percent:.0}%")),
                                            ),
                                    )
                                    .child(color_fields(&self.controls, cx)),
                            ),
                    )
                    .child(panel.feedback(cx))
                    .child(self.footer(cx)),
            )
    }
}

impl Panel {
    fn feedback(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        div().when(!self.message.is_empty(), |d| {
            d.px_5()
                .py_2()
                .text_sm()
                .text_color(cx.theme().foreground)
                .bg(cx.theme().muted)
                .child(self.message.clone())
        })
    }
    fn actions(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Button::new("copy-colors")
                    .small()
                    .label("Customize")
                    .tooltip("Create a copy (Ctrl+N)")
                    .on_click(cx.listener(|v, _, w, cx| v.edit_palette(true, w, cx))),
            )
            .when(self.editable(), |d| {
                d.child(
                    Button::new("edit-colors")
                        .small()
                        .ghost()
                        .label("Edit")
                        .tooltip("Edit this palette (Ctrl+E)")
                        .on_click(cx.listener(|v, _, w, cx| v.edit_palette(false, w, cx))),
                )
            })
            .when_some(self.action(), |d, action| {
                d.child(
                    Button::new("remove-colors")
                        .small()
                        .ghost()
                        .label(action)
                        .tooltip("Remove from this preview (Delete)")
                        .on_click(cx.listener(|v, _, _, cx| v.remove_palette(cx))),
                )
            })
            .child(div().flex_1())
            .child(
                Button::new("import-colors")
                    .small()
                    .ghost()
                    .label("Import…")
                    .tooltip("Choose palette JSON (Ctrl+O) or paste (Ctrl+V)")
                    .on_click(cx.listener(|v, _, _, cx| v.import_palette(cx))),
            )
            .child(
                Button::new("export-colors")
                    .small()
                    .ghost()
                    .label("Export…")
                    .tooltip("Save palette JSON (Ctrl+S) or copy (Ctrl+C)")
                    .on_click(cx.listener(|v, _, _, cx| v.export_palette(cx))),
            )
    }
}
