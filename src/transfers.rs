//! Per-account jobs. UI controls are scoped to one attempt. Switching a
//! conversation does not redirect an upload or its completion.
mod render;
use crate::{Murmur, chat::Shelf};
use gpui_kit::{Context, Focusable, Window};
use murmur_core::{
    Command, Post, Workspace,
    transfer::{Control, Id, Progress, Update},
};
pub use render::label;
use std::{collections::HashMap, path::PathBuf};

struct Download {
    remote: String,
    path: PathBuf,
}
struct Task {
    control: Control,
    name: String,
    progress: Progress,
    save: Option<Download>,
    pending: String,
    result: Option<Result<(), &'static str>>,
}
#[derive(Default)]
pub struct Transfers {
    rows: Vec<Task>,
    errors: HashMap<String, &'static str>,
}
impl Drop for Transfers {
    fn drop(&mut self) {
        for row in &self.rows {
            if row.result.is_none() {
                let _ = row.control.cancel();
            }
        }
    }
}
impl Transfers {
    pub fn saved(&self, id: &str) -> Option<&std::path::Path> {
        self.rows.iter().find_map(|r| {
            let save = r.save.as_ref()?;
            (save.remote == id && r.result == Some(Ok(()))).then_some(save.path.as_path())
        })
    }
    fn add(&mut self, name: String, pending: String, save: Option<Download>) -> Control {
        let control = Control::default();
        self.rows.insert(
            0,
            Task {
                control: control.clone(),
                name,
                progress: Progress::Queued,
                save,
                pending,
                result: None,
            },
        );
        self.trim();
        control
    }
    fn trim(&mut self) {
        let mut complete = 0;
        self.rows.retain(|row| {
            if row.result.is_none() {
                return true;
            }
            complete += 1;
            complete <= 20
        });
    }
    pub fn upload(&mut self, post: &Post) -> Control {
        let pending = post.key().to_owned();
        self.errors.remove(&pending);
        self.rows.retain(|r| r.pending != pending);
        let name = match post.files.as_slice() {
            [] => String::new(),
            [file] => file.name.clone(),
            files => format!("{} and {} more", files[0].name, files.len() - 1),
        };
        self.add(name, pending, None)
    }
    pub fn visible(&self) -> bool {
        self.rows.iter().any(|r| !r.name.is_empty())
    }
    fn find(&mut self, id: Id) -> Option<&mut Task> {
        self.rows
            .iter_mut()
            .find(|r| r.control.id() == id && r.result.is_none())
    }
    fn accepted(&mut self, post: &Post) {
        self.errors.remove(post.key());
    }
}

impl Murmur {
    pub fn start_download(&mut self, remote: String, path: PathBuf) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let control = self.transfers.add(
            name,
            String::new(),
            Some(Download {
                remote: remote.clone(),
                path: path.clone(),
            }),
        );
        self.request(Command::Download(remote, path, control));
        if self.tools.feed.query.is_none() {
            self.shelf = Shelf::Transfers;
        } else {
            self.notice = "Downloading • Ctrl+J for transfers";
        }
    }
    pub fn toggle_transfers(&mut self, cx: &mut Context<Self>) {
        if self.shelf == Shelf::Transfers {
            self.shelf = Shelf::None;
        } else {
            self.navigation = false;
            self.inbox.open = false;
            self.contacts.close();
            self.drafts.close();
            self.tools.feed.close();
            self.shelf = Shelf::Transfers;
        }
        cx.notify();
    }
    pub fn transferred(&mut self, update: Update) {
        match update {
            Update::Progress(id, progress) => {
                if let Some(row) = self.transfers.find(id) {
                    row.progress = progress;
                }
            }
            Update::Checkpoint(id, files) => {
                if let Some(row) = self.transfers.find(id)
                    && self.state.checkpoint(&row.pending, files)
                {
                    self.persist();
                }
            }
            Update::Saved(id, result) => {
                let Some(row) = self.transfers.find(id) else {
                    return;
                };
                row.result = Some(result);
                if result.is_ok()
                    && let Some(file) = &row.save
                {
                    self.state.save_dir = file.path.parent().map(std::path::Path::to_path_buf);
                    self.persist();
                }
                if self.shelf != Shelf::Transfers {
                    self.notice = result.err().unwrap_or("File saved • Ctrl+J for transfers");
                }
            }
            Update::Sent(id, post, result) => {
                let Some(row) = self.transfers.find(id) else {
                    return;
                };
                let key = row.pending.clone();
                row.result = Some(result);
                if let Err(error) = result {
                    // A socket confirmation may arrive before a failed HTTP response.
                    if !self.state.pending(&post.channel).any(|p| p.key() == key) {
                        row.result = Some(Ok(()));
                        return;
                    }
                    self.transfers.errors.insert(key, error);
                } else {
                    self.transfers.errors.remove(&key);
                    self.show_direct(&post.channel, Some(post.time));
                    if self.state.alerts.sounds
                        && let Some(cue) = self.state.sounds.cue(murmur_core::alerts::Sound::Sent)
                    {
                        let _ = crate::sound::play(cue);
                    }
                }
                self.transfers
                    .rows
                    .retain(|r| r.control.id() != id || !r.name.is_empty());
                self.merge(&post.channel.clone(), vec![*post]);
                self.scroll.invalidate();
            }
        }
        self.transfers.trim();
    }
    pub fn recover_post(&mut self, post: &Post, w: &mut Window, cx: &mut Context<Self>) {
        let slot = Workspace::slot(&post.channel, &post.root);
        if self.importing.contains_key(&slot) {
            self.notice = "Wait for attachments to finish preparing";
        } else if let Err(error) = self.state.restore_pending(post.key(), &slot) {
            self.notice = error;
        } else {
            self.transfers.accepted(post);
            self.timeline.rows.retain(|p| p.key() != post.key());
            self.draft_changed(&slot, cx);
            if self.slot() == slot {
                self.restore_draft_text(w, cx);
            } else {
                self.open_conversation(post.channel.clone(), post.root.clone(), w, cx);
            }
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
            self.notice = "";
        }
        cx.notify();
    }
    fn cancel_transfer(&mut self, id: Id, cx: &mut Context<Self>) {
        if let Some(task) = self.transfers.find(id)
            && !task.control.cancel()
            && !task.control.cancelled()
        {
            self.notice = "Already confirming with the server or saving to disk";
        }
        cx.notify();
    }
    fn retry_download(&mut self, id: Id, cx: &mut Context<Self>) {
        if let Some(i) = self
            .transfers
            .rows
            .iter()
            .position(|row| row.control.id() == id && row.result.is_some_and(|r| r.is_err()))
            && let Some(download) = self.transfers.rows.remove(i).save
        {
            self.start_download(download.remote, download.path);
            cx.notify();
        }
    }
}
