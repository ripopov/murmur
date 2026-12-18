//! Queued downloads share the existing serial transfer worker. A batch groups
//! controls for the user without tying progress to a recycled message view.
use super::{Destination, Id, Transfers};
use crate::{Murmur, theme::icon};
use gpui_kit::{
    PathPromptOptions, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
    },
    div,
    prelude::*,
};
use murmur_core::Attachment;
use std::collections::BTreeMap;

#[derive(Default)]
struct Group {
    pending: usize,
    active: usize,
    saved: usize,
    failed: usize,
}

impl Transfers {
    fn batches(&self) -> BTreeMap<Id, Group> {
        let mut batches = BTreeMap::<Id, Group>::new();
        for row in &self.rows {
            let Some(batch) = row.save.as_ref().and_then(|d| d.batch) else {
                continue;
            };
            let group = batches.entry(batch).or_default();
            match row.result {
                Some(Ok(())) => group.saved += 1,
                Some(Err(_)) => group.failed += 1,
                None => {
                    group.pending += 1;
                    group.active += usize::from(row.control.active());
                }
            }
        }
        batches.retain(|_, group| group.pending > 0);
        batches
    }
    fn cancel_batch(&self, batch: Id) {
        for row in &self.rows {
            if row.result.is_none() && row.save.as_ref().and_then(|d| d.batch) == Some(batch) {
                let _ = row.control.cancel();
            }
        }
    }
}

impl Murmur {
    pub fn batch_actions(
        &self,
        files: &[Attachment],
        post: &str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let entries: Vec<_> = files
            .iter()
            .map(|f| (f.id.clone(), f.name.clone()))
            .collect();
        let label = format!("Save all {} files…", entries.len());
        let pick = entries.clone();
        h_flex()
            .id(SharedString::from(format!("batch-{post}")))
            .gap_1()
            .child(
                Button::new("save-all")
                    .small()
                    .ghost()
                    .icon(I::FolderOpen)
                    .label(label)
                    .tooltip("Choose a folder for these attachments")
                    .on_click(cx.listener(move |v, _, _, cx| v.batch_picker(pick.clone(), cx))),
            )
            .when(!self.transfers.library.ask(), |d| {
                d.child(
                    icon(
                        "download-all",
                        I::ArrowDownToLine,
                        "Download all to the default folder",
                    )
                    .small()
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.start_batch(entries.clone(), &Destination::Managed, cx);
                    })),
                )
            })
    }

    fn batch_picker(&self, files: Vec<(String, String)>, cx: &Context<Self>) {
        let Some(session) = self.commands.as_ref().map(async_channel::Sender::downgrade) else {
            return;
        };
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Save all attachments".into()),
        });
        cx.spawn(async move |this, cx| {
            let selected = prompt.await;
            let _ = this.update(cx, |v, cx| {
                if !v.owns_picker(&session) {
                    return;
                }
                match selected {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(folder) = paths.pop() {
                            v.start_batch(files, &Destination::Folder(folder), cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        v.notice = "Cannot open the folder picker";
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn start_batch(
        &mut self,
        files: Vec<(String, String)>,
        target: &Destination,
        cx: &mut Context<Self>,
    ) {
        let key = Id::new_v4();
        for (remote, name) in files {
            self.queue_download(remote, name, target.clone(), Some(key));
        }
        cx.notify();
    }

    pub(in crate::transfers) fn batch_progress(
        &self,
        cx: &Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        self.transfers
            .batches()
            .into_iter()
            .map(move |(id, group)| {
                let total = group.pending + group.saved + group.failed;
                let label = format!("{} of {total} files saved", group.saved);
                h_flex()
                    .id(SharedString::from(id.to_string()))
                    .gap_2()
                    .px_3()
                    .py_1()
                    .text_sm()
                    .child(label)
                    .when(group.failed > 0, |d| {
                        d.child(
                            div()
                                .text_color(cx.theme().warning)
                                .child(format!("{} unsaved", group.failed)),
                        )
                    })
                    .child(div().flex_1())
                    .when(group.active > 0, |d| {
                        d.child(
                            Button::new("stop-group")
                                .ghost()
                                .small()
                                .label("Cancel batch")
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.transfers.cancel_batch(id);
                                    cx.notify();
                                })),
                        )
                    })
                    .into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfers::Download;

    #[test]
    fn cancellation_affects_only_unfinished_files_in_that_batch() {
        let mut list = Transfers::default();
        let a = Id::new_v4();
        let b = Id::new_v4();
        let job = |batch| {
            Some(Download {
                batch,
                destination: Destination::Managed,
                remote: "id".into(),
                original: "Report.txt".into(),
                saved: None,
                reused: false,
            })
        };
        let add =
            |list: &mut Transfers, batch| list.add("Report.txt".into(), String::new(), job(batch));
        let done = add(&mut list, Some(a));
        list.rows[0].result = Some(Ok(()));
        let canceled = add(&mut list, Some(a));
        let other = add(&mut list, Some(b));
        let single = add(&mut list, None);
        assert_eq!(list.batches()[&a].saved, 1);
        assert_eq!(list.batches()[&a].active, 1);
        list.cancel_batch(a);
        assert!(canceled.cancelled());
        assert_eq!(list.batches()[&a].active, 0);
        assert!(done.active() && single.active() && other.active());
        if let Some(task) = list.find(canceled.id()) {
            task.result = Some(Err(murmur_core::transfer::CANCELLED));
        }
        assert_eq!(list.batches().keys().copied().collect::<Vec<_>>(), vec![b]);
    }
}
