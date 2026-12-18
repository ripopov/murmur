//! The visible transfer list belongs to just one account. Restore receipts,
//! never reissue writes, when a session resumes.
mod actions;
mod batch;
mod preferences;
use super::{Control, Id, Progress, Task, Transfers};
use crate::{Murmur, chat::Shelf};
use gpui_kit::{
    Context, SharedString,
    assets::IconName as I,
    component::{Sizable, button::Button},
};
use murmur_core::{
    Attachment, Command,
    downloads::{Action, Availability, Destination, Reply, Request, Saved, Settings, Snapshot},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub(super) struct Download {
    remote: String,
    original: String,
    destination: Destination,
    pub saved: Option<Saved>,
    pub reused: bool,
    batch: Option<Id>,
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}

impl Download {
    pub(super) fn status(&self) -> String {
        let Some(file) = &self.saved else {
            return "Saved".into();
        };
        let state = match file.state {
            Availability::Missing => "Missing from disk",
            Availability::Changed => "File changed",
            Availability::Ready if !file.indexed => "Saved without history",
            Availability::Ready if self.reused => "Reused saved copy",
            Availability::Ready if file.managed => "Downloaded",
            Availability::Ready => "Saved as",
        };
        format!("{state} · {}", super::render::bytes(file.bytes))
    }
}
impl Task {
    fn restore(item: Saved) -> Self {
        let destination = if item.managed {
            Destination::Managed
        } else {
            Destination::Exact(item.path.clone())
        };
        Self {
            name: name(&item.path),
            progress: Progress::Finishing,
            control: Control::default(),
            pending: String::new(),
            result: Some(Ok(())),
            save: Some(Download {
                remote: item.remote.clone(),
                original: item.name.clone(),
                destination,
                saved: Some(item),
                reused: false,
                batch: None,
            }),
        }
    }
}

#[derive(Clone, Copy)]
enum Job {
    Read,
    Edit,
    Forget(Option<Id>),
    Locate(Id),
}
#[derive(Default)]
pub(super) struct Library {
    settings: Option<Settings>,
    used: u64,
    reserved: u64,
    pending: HashMap<Id, Job>,
    verifying: Option<Control>,
    edit: Option<preferences::Form>,
    pub confirm: Option<Id>,
    pub status: &'static str,
}

impl Library {
    fn ask(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.ask)
    }
    pub fn stop_verifying(&mut self) {
        if let Some(task) = self.verifying.take() {
            let _ = task.cancel();
            self.pending.remove(&task.id());
            self.status = "";
        }
    }
    pub fn dismiss(&mut self) {
        self.stop_verifying();
        self.edit = None;
        self.confirm = None;
        self.status = "";
    }
}

impl Transfers {
    pub fn downloading(&self, remote: &str) -> Option<(Id, Progress)> {
        self.rows.iter().find_map(|r| {
            let file = r.save.as_ref()?;
            (file.remote == remote && r.result.is_none()).then_some((r.control.id(), r.progress))
        })
    }
    pub fn leave_downloads(&mut self) {
        self.library.stop_verifying();
        if self.library.confirm.take().is_some() {
            self.library.status = "";
        }
    }
    fn merge(&mut self, snapshot: Snapshot) {
        self.library.used = snapshot.used;
        self.library.reserved = snapshot.reserved;
        self.library.settings = Some(snapshot.settings);
        let mut files = snapshot.files;
        self.rows.retain_mut(|row| {
            let Some(saved) = row.save.as_mut().and_then(|d| d.saved.as_mut()) else {
                return true;
            };
            if !saved.indexed {
                return true;
            }
            files
                .iter()
                .position(|f| f.key == saved.key)
                .is_some_and(|i| {
                    *saved = files.remove(i);
                    true
                })
        });
        self.rows.extend(files.into_iter().map(Task::restore));
        self.trim();
    }
    fn finish(&mut self, id: Id, reply: Result<Box<Reply>, &'static str>) -> Option<PathBuf> {
        let row = self.find(id)?;
        let item = row.save.as_mut()?;
        match reply {
            Ok(data) => {
                if let Reply::Saved(receipt, reused) = *data {
                    let folder = matches!(item.destination, Destination::Exact(_))
                        .then(|| receipt.path.parent().map(Path::to_owned))
                        .flatten();
                    row.name = name(&receipt.path);
                    item.saved = Some(receipt);
                    item.reused = reused;
                    row.result = Some(Ok(()));
                    return folder;
                }
                row.result = Some(Err("Unexpected download result"));
            }
            Err(msg) => row.result = Some(Err(msg)),
        }
        None
    }
}
impl Murmur {
    fn library_request(&mut self, job: Job, request: Request) {
        let control = Control::default();
        if matches!(job, Job::Locate(_)) {
            self.transfers.library.stop_verifying();
            self.transfers.library.verifying = Some(control.clone());
            self.transfers.library.status = "Checking saved file…";
        }
        self.transfers.library.pending.insert(control.id(), job);
        self.request(Command::Downloads(request, control));
    }
    pub fn reload_downloads(&mut self) {
        self.library_request(Job::Read, Request::History);
    }
    pub(super) fn clear_downloads(&mut self, key: Option<Id>) {
        self.transfers.library.dismiss();
        self.transfers.rows.retain(|row| {
            row.result.is_none()
                || key.is_some_and(|k| {
                    row.save
                        .as_ref()
                        .and_then(|d| d.saved.as_ref())
                        .is_none_or(|s| s.key != k)
                })
        });
        self.library_request(Job::Forget(key), Request::Clear(key));
    }
    pub fn start_download(&mut self, remote: String, original: String, destination: Destination) {
        self.queue_download(remote, original, destination, None);
    }
    fn queue_download(
        &mut self,
        remote: String,
        original: String,
        destination: Destination,
        batch: Option<Id>,
    ) {
        let title = if let Destination::Exact(path) = &destination {
            name(path)
        } else {
            original.clone()
        };
        let download = Download {
            remote: remote.clone(),
            original: original.clone(),
            destination: destination.clone(),
            saved: None,
            reused: false,
            batch,
        };
        let control = self.transfers.add(title, String::new(), Some(download));
        self.request(Command::Downloads(
            Request::Save(remote, original, destination),
            control,
        ));
        self.transfers.library.dismiss();
        if self.tools.feed.query.is_none() {
            self.shelf = Shelf::Transfers;
        } else {
            self.notice = "Downloading • Ctrl+J for transfers";
        }
    }
    pub(super) fn retry_download(&mut self, id: Id, cx: &mut Context<Self>) {
        if let Some(i) =
            self.transfers.rows.iter().position(|row| {
                row.control.id() == id && row.save.is_some() && row.result.is_some()
            })
            && let Some(file) = self.transfers.rows.remove(i).save
        {
            let target = if file
                .saved
                .as_ref()
                .is_some_and(|f| f.state == Availability::Changed)
            {
                Destination::Managed
            } else {
                file.destination
            };
            self.start_download(file.remote, file.original, target);
            cx.notify();
        }
    }
    pub fn download_reply(
        &mut self,
        id: Id,
        reply: Result<Box<Reply>, &'static str>,
        cx: &mut Context<Self>,
    ) {
        if let Some(job) = self.transfers.library.pending.remove(&id) {
            if matches!(job, Job::Locate(_)) {
                self.transfers.library.verifying = None;
                if !self.foreground.get() && !self.gallery.detached() {
                    self.transfers.library.status = "";
                    return;
                }
            }
            self.library_reply(job, reply, cx);
            return;
        }
        if !self
            .transfers
            .rows
            .iter()
            .any(|r| r.control.id() == id && r.result.is_none() && r.save.is_some())
        {
            return;
        }
        let result = reply.as_ref().map(|_| ()).map_err(|e| *e);
        if let Some(folder) = self.transfers.finish(id, reply) {
            self.state.save_dir = Some(folder);
            self.persist();
        }
        if self.shelf != Shelf::Transfers {
            self.notice = result.err().unwrap_or("File saved • Ctrl+J for transfers");
        }
        if let Some(remote) = self
            .transfers
            .rows
            .iter()
            .find(|r| r.control.id() == id)
            .and_then(|r| r.save.as_ref())
            .map(|s| s.remote.clone())
        {
            self.download_feedback(&remote, result);
        }
        // Save jobs are serialized. Refresh once when the last queued item settles.
        if !self
            .transfers
            .rows
            .iter()
            .any(|row| row.save.is_some() && row.result.is_none())
        {
            self.reload_downloads();
        }
    }
    fn library_reply(
        &mut self,
        job: Job,
        reply: Result<Box<Reply>, &'static str>,
        cx: &mut Context<Self>,
    ) {
        match reply.map(|r| *r) {
            Ok(Reply::History(snapshot)) => {
                self.transfers.merge(snapshot);
                match job {
                    Job::Edit => {
                        self.transfers.library.dismiss();
                        self.transfers.library.status = "Preferences saved";
                        cx.emit(crate::AccountEvent::DownloadPreferences);
                    }
                    Job::Forget(key) => {
                        self.transfers.library.status = if key.is_some() {
                            "Removed from history"
                        } else {
                            "Finished transfers cleared"
                        }
                    }
                    _ => {}
                }
            }
            Ok(Reply::Located(key, action, path)) if matches!(job, Job::Locate(id) if id==key) => {
                self.download_action(action, path, cx);
            }
            Err(error) => {
                self.transfers.library.status = error;
                if let Job::Locate(key) = job {
                    self.mark_changed(key);
                    if let Some(remote) = self
                        .transfers
                        .rows
                        .iter()
                        .filter_map(|r| r.save.as_ref()?.saved.as_ref())
                        .find(|s| s.key == key)
                        .map(|s| s.remote.clone())
                    {
                        self.download_feedback(&remote, Err(error));
                    }
                }
            }
            _ => {}
        }
    }
    pub fn download_button(&self, file: &Attachment, cx: &Context<Self>) -> Button {
        if let Some((id, _)) = self.transfers.downloading(&file.id) {
            return crate::theme::icon(
                SharedString::from(format!("stop-{id}")),
                I::X,
                "Cancel download",
            )
            .small()
            .on_click(cx.listener(move |v, _, _, cx| v.cancel_transfer(id, cx)));
        }
        let selected = file.clone();
        let ask = self.transfers.library.ask();
        crate::theme::icon(
            SharedString::from(format!("take-{}", file.id)),
            I::ArrowDownToLine,
            if ask {
                "Choose download destination"
            } else {
                "Download or reuse saved copy"
            },
        )
        .small()
        .on_click(cx.listener(move |v, _, _, cx| {
            if ask {
                v.choose_destination(&selected, cx);
            } else {
                v.start_download(
                    selected.id.clone(),
                    selected.name.clone(),
                    Destination::Managed,
                );
                cx.notify();
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt() -> Saved {
        Saved {
            key: Id::new_v4(),
            remote: "report".into(),
            name: "Report.txt".into(),
            path: "Report (1).txt".into(),
            managed: true,
            bytes: 42,
            state: Availability::Ready,
            indexed: true,
        }
    }

    #[test]
    fn refresh_updates_saved_rows_once_and_retains_live_transfers() {
        let mut list = Transfers::default();
        let mut report = receipt();
        let snapshot = |report: &Saved| Snapshot {
            files: vec![report.clone()],
            used: report.bytes,
            ..Snapshot::default()
        };
        list.merge(snapshot(&report));
        let active = list.add("New.txt".into(), "post".into(), None);
        let mut reused = Task::restore(report.clone());
        assert_eq!(reused.name, "Report (1).txt");
        if let Some(download) = reused.save.as_mut() {
            download.reused = true;
        }
        list.rows.insert(0, reused);
        list.merge(snapshot(&report));
        assert_eq!(list.rows.len(), 2);
        assert!(list.rows[0].save.as_ref().is_some_and(|s| s.reused));
        assert_eq!(list.saved("report").map(|s| s.bytes), Some(42));
        report.state = Availability::Missing;
        list.merge(snapshot(&report));
        assert!(list.saved("report").is_none());
        assert_eq!(list.rows.len(), 2);
        list.merge(Snapshot::default());
        assert_eq!(list.rows.len(), 1);
        assert!(list.find(active.id()).is_some());
        assert!(active.active());
    }

    #[test]
    fn switching_away_cancels_verification_and_forgets_consent() {
        let mut list = Transfers::default();
        let control = Control::default();
        let key = receipt().key;
        list.library.pending.insert(control.id(), Job::Locate(key));
        list.library.verifying = Some(control.clone());
        list.library.confirm = Some(key);
        list.library.status = "Checking saved file…";
        list.leave_downloads();
        assert!(control.cancelled());
        assert!(list.library.pending.is_empty());
        assert!(list.library.confirm.is_none());
        assert!(list.library.verifying.is_none());
        assert_eq!(list.library.status, "");
    }
}
