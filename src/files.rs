use crate::Murmur;
use gpui_kit::{
    Image, ImageFormat, PathPromptOptions, SharedString,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div, img,
    prelude::*,
    px,
};
use murmur_core::{Attachment, Command, Preview};
use std::sync::Arc;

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
    pub fn attach(cx: &Context<Self>) -> Button {
        crate::theme::icon(
            "upload",
            gpui_kit::assets::IconName::Paperclip,
            "Attach files",
        )
        .on_click(cx.listener(|this, _, _, cx| {
            if this.channel.is_empty() {
                return;
            }
            let room = this.slot();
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
                            v.state
                                .files
                                .entry(room.clone())
                                .or_default()
                                .extend(paths.into_iter().map(Attachment::local));
                            v.draft_changed(&room, cx);
                        }
                        Ok(Ok(None)) => {}
                        _ => v.notice = "Unable to open the file picker",
                    }
                    cx.notify();
                });
            })
            .detach();
        }))
    }
    pub fn queued_files(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex().flex_wrap().gap_1().children(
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
                        .on_click(cx.listener(move |this, _, _, cx| {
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
    fn save_file(file: &Attachment, cx: &Context<Self>) -> Button {
        let remote = file.clone();
        Button::new(SharedString::from(format!("download-{}", file.id)))
            .small()
            .ghost()
            .label("Save as")
            .on_click(cx.listener(move |_, _, _, cx| {
                let prompt = cx.prompt_for_new_path(std::path::Path::new("."), Some(&remote.name));
                let id = remote.id.clone();
                cx.spawn(async move |this, cx| {
                    let result = prompt.await;
                    let _ = this.update(cx, |v, cx| {
                        match result {
                            Ok(Ok(Some(path))) => {
                                v.notice = "Downloading…";
                                v.request(Command::Download(id, path));
                            }
                            Ok(Ok(None)) => {}
                            _ => v.notice = "Cannot open file picker",
                        }
                        cx.notify();
                    });
                })
                .detach();
            }))
    }
    pub fn attachment(&self, file: &Attachment, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = file.id.clone();
        let active = self.preview_id == id;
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
                                .on_click(cx.listener(move |this, _, _, cx| {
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
    }
}
