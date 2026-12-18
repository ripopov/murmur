use super::{Action, Availability, Id, Job, Request, Saved, Task};
use crate::{Murmur, theme::icon};
use gpui_kit::{
    ClipboardItem,
    assets::IconName as I,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        h_flex,
    },
    prelude::*,
};
use std::path::{Path, PathBuf};

// Never directly launch scripts, executable programs or desktop shortcuts.
// Unrecognized formats still have Show in folder and Copy path.
fn can_open(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "txt"
                        | "md"
                        | "pdf"
                        | "docx"
                        | "pptx"
                        | "xlsx"
                        | "odt"
                        | "ods"
                        | "odp"
                        | "rtf"
                        | "png"
                        | "jpg"
                        | "jpeg"
                        | "bmp"
                        | "gif"
                        | "webp"
                        | "heic"
                        | "avif"
                        | "tif"
                        | "tiff"
                        | "wav"
                        | "mp3"
                        | "mp4"
                        | "m4a"
                        | "mov"
                        | "mkv"
                        | "webm"
                        | "flac"
                        | "ogg"
                        | "opus"
                )
            })
}

impl Murmur {
    pub fn locate_download(&mut self, key: Id, action: Action, cx: &Context<Self>) {
        let Some(receipt) = self
            .transfers
            .rows
            .iter()
            .filter_map(|row| row.save.as_ref()?.saved.as_ref())
            .find(|f| f.key == key && f.state == Availability::Ready)
        else {
            return;
        };
        self.transfers.library.confirm = None;
        if !receipt.indexed {
            if action == Action::Reveal {
                self.download_action(action, receipt.path.clone(), cx);
            }
            return;
        }
        self.library_request(Job::Locate(key), Request::Locate(key, action));
    }
    pub(super) fn mark_changed(&mut self, key: Id) {
        for row in &mut self.transfers.rows {
            if let Some(item) = row
                .save
                .as_mut()
                .and_then(|s| s.saved.as_mut())
                .filter(|f| f.key == key)
            {
                item.state = Availability::Changed;
            }
        }
    }

    pub(super) fn download_action(&mut self, action: Action, path: PathBuf, cx: &Context<Self>) {
        self.transfers.library.status = "";
        match action {
            Action::CopyPath => {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    path.to_string_lossy().to_string(),
                ));
                self.transfers.library.status = "Path copied";
            }
            Action::Reveal => cx.reveal_path(&path),
            Action::Open => {
                if !can_open(&path) {
                    self.transfers.library.status = "Use Show in folder to open this file type.";
                    return;
                }
                let task = cx.background_spawn(async move { open::that_detached(path) });
                cx.spawn(async move |this, cx| {
                    if task.await.is_err() {
                        let _ = this.update(cx, |v, cx| {
                            v.transfers.library.status = "No application could open this file.";
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }
    }
}

impl Task {
    pub(in crate::transfers) fn download_actions(
        &self,
        file: &Saved,
        confirm: Option<Id>,
        cx: &Context<Murmur>,
    ) -> gpui_kit::AnyElement {
        let key = file.key;
        let id = self.control.id();
        if confirm == Some(key) {
            return h_flex()
                .gap_1()
                .child(
                    Button::new("decline-launch")
                        .small()
                        .ghost()
                        .label("Cancel")
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.transfers.library.confirm = None;
                            v.transfers.library.status = "";
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("confirm-launch")
                        .small()
                        .primary()
                        .label("Open in default app")
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.locate_download(key, Action::Open, cx);
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        let ready = file.state == Availability::Ready;
        h_flex()
            .gap_1()
            .when(!ready, |d| {
                d.child(
                    icon("another", I::RotateCw, "Download again")
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| v.retry_download(id, cx))),
                )
            })
            .when(ready && file.indexed && can_open(&file.path), |d| {
                d.child(
                    icon("launch", I::ExternalLink, "Open with default application")
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.transfers.library.confirm = Some(key);
                            v.transfers.library.status = "Only open files from people you trust.";
                            cx.notify();
                        })),
                )
            })
            .when(ready && file.indexed, |d| {
                d.child(
                    icon("copy-path", I::Copy, "Copy file path")
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.locate_download(key, Action::CopyPath, cx);
                            cx.notify();
                        })),
                )
            })
            .when(ready, |d| {
                d.child(
                    icon("show", I::FolderOpen, "Show in folder")
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.locate_download(key, Action::Reveal, cx);
                            cx.notify();
                        })),
                )
            })
            .child(
                icon("forget", I::X, "Remove from history and keep the file")
                    .small()
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.clear_downloads(Some(key));
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn only_known_non_executable_file_types_can_launch() {
        let folder = std::env::temp_dir();
        for name in [
            "README",
            "review.pdf.exe",
            "link.desktop",
            "go.cmd",
            "clip.MP4.lnk",
            "file.js",
            "page.html",
            "test.url",
        ] {
            assert!(!super::can_open(&folder.join(name)));
        }
        assert!(super::can_open(&folder.join("Design review.PDF")));
        assert!(!super::can_open(std::path::Path::new("report.pdf")));
    }
}
