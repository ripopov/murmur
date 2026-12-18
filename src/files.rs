use crate::Murmur;
use gpui_kit::{
    Image, ImageFormat, PathPromptOptions, SharedString,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div, img,
    prelude::*,
    px,
};
use murmur_core::{Attachment, Command, Feature, Preview, Selection};
use std::sync::Arc;

/// GPUI 0.3 reads images and text on X11. Prefer an actual file-manager
/// selection to any plain text fallback, so a private path isn't sent as prose.
/// Never interpret pasted text as a command to read a file.
#[cfg(target_os = "linux")]
fn clipboard_files() -> Option<Result<Vec<std::path::PathBuf>, &'static str>> {
    let files = arboard::Clipboard::new().ok()?.get().file_list().ok()?;
    if files.is_empty() {
        return None;
    }
    if files.iter().any(|path| {
        !path.is_absolute()
            || path.as_os_str().as_encoded_bytes().starts_with(b"//")
            || path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
    }) {
        return Some(Err("Only local clipboard files can be attached"));
    }
    Some(Ok(files))
}

/// GPUI 0.3 updates input modality before translating external drag motion
/// into a mouse move. After a keystroke the drop hitbox stays suppressed.
/// Replay just that first motion after dispatch to re-enable mouse hit tests.
pub fn native_drag(
    event: &gpui_kit::DragMoveEvent<gpui_kit::ExternalPaths>,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) {
    if window.last_input_was_keyboard() {
        let movement = event.event.clone();
        window.defer(cx, move |w, cx| {
            if cx.has_active_drag() && w.last_input_was_keyboard() {
                let _ = w.dispatch_event(gpui_kit::PlatformInput::MouseMove(movement), cx);
            }
        });
    }
}
pub enum Viewer {
    Text(SharedString),
    Image(Arc<Image>),
}
impl From<Preview> for Viewer {
    fn from(view: Preview) -> Self {
        match view {
            Preview::Text(s) => Self::Text(s.into()),
            Preview::Jpeg(data) => {
                Self::Image(Arc::new(Image::from_bytes(ImageFormat::Jpeg, data)))
            }
            Preview::Png(data) => Self::Image(Arc::new(Image::from_bytes(ImageFormat::Png, data))),
        }
    }
}
impl Murmur {
    #[cfg(target_os = "linux")]
    pub fn paste_selection(&mut self, w: &gpui_kit::Window, cx: &Context<Self>) {
        use gpui_kit::Focusable;
        let slot = self.slot();
        let field = self.composer.read(cx);
        let text = field.value();
        let selection = field.selected_range();
        let task = cx.background_spawn(async { clipboard_files() });
        *self.importing.entry(slot.clone()).or_default() += 1;
        cx.spawn_in(w, async move |this, cx| {
            let paths = task.await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.finish_preparing(&slot, 1);
                let current = v.composer.read(cx);
                if v.slot() != slot
                    || !v.foreground.get()
                    || !current.focus_handle(cx).is_focused(w)
                {
                    cx.notify();
                    return;
                }
                match paths {
                    Some(Ok(files)) => v.stage(slot, Selection::Paths(files), cx),
                    Some(Err(message)) => v.notice = message,
                    None if current.value() == text && current.selected_range() == selection => {
                        w.dispatch_action(Box::new(gpui_kit::base::input::Paste), cx);
                    }
                    None => v.notice = "Draft changed. Paste again.",
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub fn stage(&mut self, room: String, choice: Selection, cx: &mut Context<Self>) {
        let n = choice.count();
        if room.is_empty() || n == 0 {
            return;
        }
        let total = self.state.files.get(&room).map_or(0, Vec::len)
            + self.importing.get(&room).copied().unwrap_or_default();
        if !self.config.enabled(Feature::Uploads) {
            self.notice = Selection::DISABLED;
        } else if total + n > Selection::LIMIT {
            self.notice = Selection::TOO_MANY;
        } else {
            *self.importing.entry(room.clone()).or_default() += n;
            self.request(Command::PrepareAttachments(room, choice));
        }
        cx.notify();
    }
    fn finish_preparing(&mut self, room: &str, n: usize) {
        if let Some(count) = self.importing.get_mut(room) {
            *count = count.saturating_sub(n);
            if *count == 0 {
                self.importing.remove(room);
            }
        }
    }
    pub fn prepared(
        &mut self,
        room: &str,
        n: usize,
        result: Result<Vec<Attachment>, &'static str>,
        cx: &Context<Self>,
    ) {
        self.finish_preparing(room, n);
        match result {
            Ok(items) => {
                let pasted = items.iter().any(Attachment::pasted_text) && self.slot() == room;
                let files = self.state.files.entry(room.to_owned()).or_default();
                if files.len() + items.len() > Selection::LIMIT {
                    self.notice = Selection::TOO_MANY;
                    return;
                }
                files.extend(items);
                self.draft_changed(room, cx);
                if pasted {
                    self.notice = "Long paste attached as a text file";
                } else if self.notice == "Wait for attachments to finish preparing" {
                    self.notice = "";
                }
            }
            Err(error) => self.notice = error,
        }
    }
    pub fn attach(&self, cx: &Context<Self>) -> Button {
        crate::theme::icon(
            "upload",
            gpui_kit::assets::IconName::Paperclip,
            "Attach files (Ctrl+U)",
        )
        .on_click(self.listen(cx, |this, _, _, cx| this.choose_files(cx)))
    }
    pub fn choose_files(&mut self, cx: &mut Context<Self>) {
        if self.channel.is_empty() {
            return;
        }
        if !self.config.enabled(Feature::Uploads) {
            self.notice = Selection::DISABLED;
            cx.notify();
            return;
        }
        let room = self.slot();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |v, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        v.stage(room, Selection::Paths(paths), cx);
                    }
                    Ok(Ok(None)) => {}
                    _ => v.notice = "Unable to open the file picker",
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub fn has_attachments(&self) -> bool {
        let slot = self.slot();
        self.importing.contains_key(&slot)
            || self
                .state
                .files
                .get(&slot)
                .is_some_and(|files| !files.is_empty())
    }
    pub fn queued_files(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .gap_1()
            .when(self.importing.contains_key(&self.slot()), |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Preparing attachments…"),
                )
            })
            .children(
                self.state
                    .files
                    .get(&self.slot())
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(i, f)| {
                        Button::new(("pending-file", i))
                            .small()
                            .label(format!("{}  ×", f.name))
                            .on_click(self.listen(cx, move |this, _, _, cx| {
                                if let Some(files) = this.state.files.get_mut(&this.slot())
                                    && i < files.len()
                                {
                                    files.remove(i);
                                    this.draft_changed(&this.slot(), cx);
                                    cx.notify();
                                }
                            }))
                    }),
            )
    }
    pub fn save_file(file: &Attachment, cx: &Context<Self>) -> Button {
        let remote = file.clone();
        Button::new(SharedString::from(format!("download-{}", file.id)))
            .small()
            .ghost()
            .label("Save as")
            .on_click(cx.listener(move |v, _, _, cx| {
                v.choose_destination(&remote, cx);
            }))
    }
    pub fn owns_picker(&self, owner: &async_channel::WeakSender<Command>) -> bool {
        self.commands
            .as_ref()
            .zip(owner.upgrade())
            .is_some_and(|(current, original)| current.same_channel(&original))
    }
    pub fn choose_destination(&self, remote: &Attachment, cx: &Context<Self>) {
        let Some(owner) = self.commands.as_ref().map(async_channel::Sender::downgrade) else {
            return;
        };
        let prompt = cx.prompt_for_new_path(
            self.state
                .save_dir
                .as_deref()
                .unwrap_or_else(|| std::path::Path::new(".")),
            Some(&remote.name),
        );
        let id = remote.id.clone();
        let name = remote.name.clone();
        cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |v, cx| {
                if !v.owns_picker(&owner) {
                    return;
                }
                match result {
                    Ok(Ok(Some(path))) => {
                        v.start_download(
                            id,
                            name,
                            murmur_core::downloads::Destination::Exact(path),
                        );
                    }
                    Ok(Ok(None)) => {}
                    _ => v.notice = "Cannot open file picker",
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub fn attachment(
        &self,
        file: &Attachment,
        post: &str,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        if let Some(kind) = file.playable() {
            return self.media_card(file, post, kind, cx).into_any_element();
        }
        let id = file.id.clone();
        let active = self.preview_id == id;
        let selected = file.clone();
        let origin = post.to_owned();
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(div().truncate().child(file.name.clone()))
                    .when(!id.is_empty(), |d| {
                        d.child(
                            Button::new(SharedString::from(format!("preview-{id}")))
                                .small()
                                .label(if active { "Close" } else { "Preview" })
                                .on_click(self.listen(cx, move |this, _, w, cx| {
                                    if selected.image() {
                                        this.open_image(&selected, w, cx);
                                        return;
                                    }
                                    if this.open_document(&selected, &origin, w, cx) {
                                        return;
                                    }
                                    this.stop_playback();
                                    this.preview = None;
                                    if this.preview_id == id {
                                        this.preview_id.clear();
                                    } else {
                                        this.preview_id.clone_from(&id);
                                        this.request(Command::Preview(id.clone()));
                                    }
                                    this.scroll.invalidate();
                                    this.tools.result_list.invalidate();
                                    cx.notify();
                                })),
                        )
                        .when(!cfg!(target_os = "android"), |d| {
                            d.child(Self::save_file(file, cx))
                                .child(self.download_button(file, cx))
                        })
                    }),
            )
            .when(active && !file.id.is_empty(), |d| match &self.preview {
                Some(Viewer::Image(data)) => d.child(
                    img(data.clone())
                        .w_full()
                        .h(px(220.))
                        .object_fit(gpui_kit::ObjectFit::Contain),
                ),
                Some(Viewer::Text(s)) => d.child(
                    div()
                        .id("file-text")
                        .max_h(px(240.))
                        .overflow_y_scroll()
                        .child(s.clone()),
                ),
                None => d,
            })
            .into_any_element()
    }
}
