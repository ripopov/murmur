use super::{Job, Library, Request, Settings};
use crate::{Murmur, chat::Shelf, theme::icon, transfers::render::bytes};
use gpui_kit::{
    Entity, Focusable, KeystrokeEvent, PathPromptOptions, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};

pub(super) struct Form {
    data: Settings,
    limit: Entity<InputState>,
}

impl Murmur {
    fn preferences(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let library = &mut self.transfers.library;
        if library.edit.is_some() {
            library.dismiss();
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
        } else if let Some(data) = library.settings.clone() {
            library.dismiss();
            let limit =
                cx.new(|cx| InputState::new(w, cx).default_value(data.limit_mb.to_string()));
            limit.read(cx).focus_handle(cx).focus(w, cx);
            library.edit = Some(Form { data, limit });
        } else {
            self.reload_downloads();
        }
        cx.notify();
    }
    fn save_preferences(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let library = &mut self.transfers.library;
        if library.editing() {
            return;
        }
        let Some(form) = library.edit.as_mut() else {
            return;
        };
        let Some(value) = form
            .limit
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (Settings::MIN_MB..=Settings::MAX_MB).contains(n))
        else {
            library.status = "Enter 16–102400 MiB";
            cx.notify();
            return;
        };
        form.data.limit_mb = value;
        let request = Request::Configure(form.data.clone());
        library.status = "Saving…";
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        self.library_request(Job::Edit, request);
        cx.notify();
    }
    fn download_directory(&self, cx: &Context<Self>) {
        let Some(form) = &self.transfers.library.edit else {
            return;
        };
        let editor = form.limit.entity_id();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose download folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |v, cx| {
                let library = &mut v.transfers.library;
                if let Some(form) = library.edit.as_mut()
                    && form.limit.entity_id() == editor
                {
                    match result {
                        Ok(Ok(Some(mut choices))) => {
                            if let Some(path) = choices.pop() {
                                form.data.folder = path;
                            }
                        }
                        Ok(Ok(None)) => {}
                        _ => library.status = "Cannot open the folder picker",
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn transfer_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.shelf != Shelf::Transfers || self.panes.scoped {
            return false;
        }
        let library = &mut self.transfers.library;
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" if library.confirm.is_some() || library.edit.is_some() => {
                library.dismiss();
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
            "escape" => self.toggle_transfers(w, cx),
            "j" if m.control && !m.shift && !m.alt => self.toggle_transfers(w, cx),
            "s" if m.control && library.edit.is_some() => self.save_preferences(w, cx),
            "comma" | "," if m.control => self.preferences(w, cx),
            "f5" => self.reload_downloads(),
            _ if library
                .edit
                .as_ref()
                .is_some_and(|f| f.limit.read(cx).focus_handle(cx).is_focused(w)) =>
            {
                return true;
            }
            _ => return false,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }
}

impl Library {
    fn editing(&self) -> bool {
        self.pending.values().any(|j| matches!(j, Job::Edit))
    }
    pub(in crate::transfers) fn button(&self, cx: &Context<Murmur>) -> Button {
        icon(
            "transfer-settings",
            I::Settings,
            "Download preferences (Ctrl+,)",
        )
        .when(self.edit.is_some(), ButtonVariants::primary)
        .small()
        .disabled(self.editing())
        .on_click(cx.listener(|v, _, w, cx| v.preferences(w, cx)))
    }
    pub(in crate::transfers) fn summary(&self) -> String {
        if self.status.is_empty() {
            self.settings.as_ref().map_or_else(String::new, |s| {
                let mut summary = format!("{} of {} MiB", bytes(self.used), s.limit_mb);
                if self.reserved != 0 {
                    use std::fmt::Write as _;
                    let _ = write!(summary, " · {} in progress", bytes(self.reserved));
                }
                summary
            })
        } else {
            self.status.to_owned()
        }
    }
    pub(in crate::transfers) fn form(&self, cx: &Context<Murmur>) -> Option<gpui_kit::AnyElement> {
        let edit = self.edit.as_ref()?;
        let path = edit.data.folder.to_string_lossy().to_string();
        let busy = self.editing();
        let directory = h_flex()
            .gap_2()
            .child(div().truncate().min_w_0().flex_1().child(path))
            .child(
                Button::new("pick-destination")
                    .small()
                    .icon(I::FolderOpen)
                    .label("Change folder")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, _, cx| v.download_directory(cx))),
            );
        let prompt = Checkbox::new("always-ask")
            .label("Ask where to save each download")
            .checked(edit.data.ask)
            .disabled(busy)
            .on_change(cx.listener(|v, value: &bool, _, cx| {
                if let Some(form) = &mut v.transfers.library.edit {
                    form.data.ask = *value;
                }
                cx.notify();
            }));
        let limit = Input::new(&edit.limit)
            .small()
            .disabled(busy)
            .aria_label("Download limit in MiB");
        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .child("Storage limit")
            .child(div().w(px(90.)).child(limit))
            .child("MiB")
            .child(div().flex_1())
            .child(
                Button::new("cancel-download-options")
                    .small()
                    .ghost()
                    .label("Cancel")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, w, cx| v.preferences(w, cx))),
            )
            .child(
                Button::new("save-download-options")
                    .small()
                    .primary()
                    .label("Save")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, w, cx| v.save_preferences(w, cx))),
            );
        let help = div().text_xs().text_color(cx.theme().muted_foreground)
            .child("Shared across accounts. Files are kept until you remove them. Save as is outside this limit.");
        Some(
            v_flex()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .gap_2()
                .px_3()
                .py_2()
                .text_sm()
                .child(directory)
                .child(prompt)
                .child(actions)
                .child(help)
                .into_any_element(),
        )
    }
}
