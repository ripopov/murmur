use super::{CUSTOM, Picker};
use crate::{Murmur, input, theme::icon};
use gpui_kit::{
    Entity, Focusable, PathPromptOptions, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::{
    Command,
    custom::{Custom, Request},
};
use std::path::PathBuf;

pub(super) enum Mode {
    Browse,
    Delete,
    Confirm(Custom),
    Add(Entity<InputState>, Option<PathBuf>),
}
impl Murmur {
    pub fn finish_custom(&mut self) {
        if let Some(p) = &mut self.picker {
            p.mode = Mode::Browse;
            p.group = CUSTOM;
        }
    }
    fn choose_picture(&self, cx: &Context<Self>) {
        let Some(Picker {
            mode: Mode::Add(field, _),
            ..
        }) = &self.picker
        else {
            return;
        };
        let original = field.clone();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose emoji image".into()),
        });
        cx.spawn(async move |this, cx| {
            let selected = prompt.await;
            let _ = this.update(cx, |v, cx| {
                if let Some(Picker {
                    mode: Mode::Add(field, path),
                    ..
                }) = &mut v.picker
                    && *field == original
                {
                    match selected {
                        Ok(Ok(Some(mut items))) => *path = items.pop(),
                        Ok(Ok(None)) => {}
                        _ => v.art.message = "Unable to open the file picker",
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
    fn commit_custom(&mut self, cx: &mut Context<Self>) {
        if self.art.busy {
            return;
        }
        let Some(p) = &self.picker else { return };
        let command = match &p.mode {
            Mode::Confirm(row) => Request::Remove(row.clone()),
            Mode::Add(name, Some(path)) => {
                Request::Create(name.read(cx).value().to_string(), path.clone())
            }
            _ => {
                self.art.message = "Choose an image first";
                cx.notify();
                return;
            }
        };
        self.art.busy = true;
        self.art.message = "";
        self.request(Command::Custom(command));
        cx.notify();
    }
    fn change_mode(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.picker {
            p.mode = mode;
            self.art.message = "";
            let field = if let Mode::Add(field, _) = &p.mode {
                field
            } else {
                &p.input
            };
            field.read(cx).focus_handle(cx).focus(w, cx);
            cx.notify();
        }
    }
}
impl Picker {
    pub(super) fn tools(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .text_sm()
            .child(
                Button::new("upload-emoji")
                    .small()
                    .label("Add emoji")
                    .on_click(cx.listener(|v, _, w, cx| {
                        let name = input("Name, e.g. approved", w, cx);
                        v.change_mode(Mode::Add(name, None), w, cx);
                    })),
            )
            .child(
                Button::new("remove-emoji")
                    .small()
                    .label(if matches!(self.mode, Mode::Delete) {
                        "Cancel"
                    } else {
                        "Remove"
                    })
                    .on_click(cx.listener(|v, _, w, cx| {
                        let deleting = v
                            .picker
                            .as_ref()
                            .is_some_and(|p| matches!(p.mode, Mode::Delete));
                        v.change_mode(if deleting { Mode::Browse } else { Mode::Delete }, w, cx);
                    })),
            )
            .when_some(app.art.next, |d, page| {
                d.child(
                    Button::new("more-custom")
                        .small()
                        .label("More")
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.catalog(page);
                            cx.notify();
                        })),
                )
            })
            .child(div().flex_1())
            .child(
                icon("reload-custom", I::RefreshCw, "Refresh server emoji")
                    .small()
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.catalog(0);
                        cx.notify();
                    })),
            )
    }
    pub(super) fn form(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let form = v_flex().gap_2().text_sm();
        let form = match &self.mode {
            Mode::Confirm(row) => {
                form.child(h_flex().gap_2().child(app.glyph(&row.name, 30.)).child(
                    div().flex_1().child(format!(
                        "Delete :{}: for everyone on this server?",
                        row.name
                    )),
                ))
            }
            Mode::Add(name, path) => {
                let text = path.as_ref().and_then(|p| p.file_name()).map_or_else(
                    || "Choose image…".into(),
                    |s| s.to_string_lossy().into_owned(),
                );
                form.child("New custom emoji")
                    .child(Input::new(name))
                    .child(
                        Button::new("custom-path")
                            .label(text)
                            .on_click(cx.listener(|v, _, _, cx| v.choose_picture(cx))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("PNG, JPEG or GIF · up to 512 KiB"),
                    )
            }
            _ => form,
        };
        let deleting = matches!(self.mode, Mode::Confirm(_));
        form.child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-custom")
                        .label("Cancel")
                        .on_click(cx.listener(|v, _, w, cx| v.change_mode(Mode::Browse, w, cx))),
                )
                .child(
                    Button::new("confirm-custom")
                        .label(if app.art.busy {
                            "Saving…"
                        } else if deleting {
                            "Delete"
                        } else {
                            "Upload"
                        })
                        .when(!deleting, ButtonVariants::primary)
                        .when(deleting, ButtonVariants::danger)
                        .on_click(cx.listener(|v, _, _, cx| v.commit_custom(cx))),
                ),
        )
    }
}
