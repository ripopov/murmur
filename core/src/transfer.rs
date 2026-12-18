//! Byte progress and cancellation for a single send or download. A pending
//! post identity survives retry. Every network attempt has its own control.
use crate::{Attachment, Event, Post, Result, Workspace};
use async_channel::{Sender, WeakSender};
use std::{
    io::{self, Read},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

pub type Id = uuid::Uuid;
pub const CANCELLED: &str = "Transfer cancelled";
const ACTIVE: u8 = 0;
const STOPPED: u8 = 1;
const COMMITTING: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Queued,
    Connecting,
    Bytes {
        index: usize,
        count: usize,
        sent: u64,
        total: Option<u64>,
    },
    Finishing,
}

pub enum Update {
    Progress(Id, Progress),
    Checkpoint(Id, Vec<Attachment>),
    Sent(Id, Box<Post>, Result<()>),
}

#[derive(Clone)]
pub struct Control {
    id: Id,
    phase: Arc<AtomicU8>,
    notify: Option<WeakSender<Event>>,
}

impl Default for Control {
    fn default() -> Self {
        Self {
            id: Id::new_v4(),
            phase: Arc::default(),
            notify: None,
        }
    }
}
impl Control {
    #[must_use]
    pub const fn id(&self) -> Id {
        self.id
    }
    #[must_use]
    pub fn active(&self) -> bool {
        self.phase.load(Ordering::Acquire) == ACTIVE
    }
    #[must_use]
    pub fn cancelled(&self) -> bool {
        self.phase.load(Ordering::Acquire) == STOPPED
    }
    /// After the post or final file operation begins, a cancellation can no
    /// longer guarantee non-delivery. Never tell the user that it succeeded.
    #[must_use]
    pub fn cancel(&self) -> bool {
        self.phase
            .compare_exchange(ACTIVE, STOPPED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
    pub(super) fn observe(&mut self, tx: &Sender<Event>) {
        self.notify = Some(tx.downgrade());
    }
    fn report(&self, update: Update) {
        if let Some(notify) = &self.notify
            && notify
                .upgrade()
                .is_none_or(|tx| tx.try_send(Event::Transfer(update)).is_err())
        {
            let _ = self.cancel();
        }
    }
    pub(super) fn connecting(&self) -> Result<()> {
        self.check()?;
        self.report(Update::Progress(self.id, Progress::Connecting));
        self.check()
    }
    pub(super) fn check(&self) -> Result<()> {
        if self.cancelled() {
            return Err(CANCELLED);
        }
        if self
            .notify
            .as_ref()
            .is_some_and(|weak| weak.upgrade().is_none_or(|tx| tx.is_closed()))
        {
            let _ = self.cancel();
            return Err(CANCELLED);
        }
        Ok(())
    }
    pub(super) fn commit(&self) -> Result<()> {
        self.check()?;
        self.phase
            .compare_exchange(ACTIVE, COMMITTING, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| CANCELLED)?;
        self.report(Update::Progress(self.id, Progress::Finishing));
        Ok(())
    }
    pub(super) fn checkpoint(&self, files: &[Attachment]) {
        if self.notify.is_some() {
            self.report(Update::Checkpoint(self.id, files.to_owned()));
        }
    }
    pub(super) fn reader<R: Read>(
        &self,
        input: R,
        total: Option<u64>,
        index: usize,
        count: usize,
    ) -> impl Read + use<R> {
        let mut reader = Measured {
            control: self.clone(),
            input,
            total,
            index,
            count,
            sent: 0,
            last: Instant::now(),
        };
        reader.report();
        reader
    }
}
struct Measured<R> {
    control: Control,
    input: R,
    total: Option<u64>,
    index: usize,
    count: usize,
    sent: u64,
    last: Instant,
}
impl<R> Measured<R> {
    fn report(&mut self) {
        self.last = Instant::now();
        self.control.report(Update::Progress(
            self.control.id,
            Progress::Bytes {
                index: self.index,
                count: self.count,
                sent: self.sent,
                total: self.total,
            },
        ));
    }
}
impl<R: Read> Read for Measured<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.control.check().map_err(io::Error::other)?;
        let n = self.input.read(buf)?;
        self.control.check().map_err(io::Error::other)?;
        if n > 0 {
            self.sent = self.sent.saturating_add(n as u64);
            if Some(self.sent) == self.total || self.last.elapsed() >= Duration::from_millis(100) {
                self.report();
            }
        }
        Ok(n)
    }
}

impl Workspace {
    /// Keep confirmed file IDs for retry even if the program exits between
    /// uploads. Never replace an already confirmed ID or revive a delivered post.
    pub fn checkpoint(&mut self, pending: &str, files: Vec<Attachment>) -> bool {
        let Some(post) = self.pending_mut(pending) else {
            return false;
        };
        if post.failed
            || files.len() != post.files.len()
            || post.files.iter().zip(&files).any(|(old, new)| {
                if new.id.is_empty() {
                    old != new
                } else {
                    (!old.id.is_empty() && old.id != new.id) || !crate::quote::safe_id(&new.id)
                }
            })
        {
            return false;
        }
        post.files = files;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Command,
        fixture::{self, Test},
    };
    use std::path::PathBuf;
    #[test]
    fn exact_progress_cancellation_and_commit_exclude_each_other() -> Test {
        let (tx, rx) = async_channel::unbounded();
        let mut c = Control::default();
        c.observe(&tx);
        c.connecting()?;
        assert!(
            matches!(rx.try_recv()?, Event::Transfer(Update::Progress(id, Progress::Connecting)) if id == c.id())
        );
        let mut reader = c.reader(&b"abc"[..], Some(3), 1, 2);
        let mut out = Vec::new();
        reader.read_to_end(&mut out)?;
        assert_eq!(out, b"abc");
        for expected in [0, 3] {
            let Event::Transfer(Update::Progress(
                id,
                Progress::Bytes {
                    index: 1,
                    count: 2,
                    sent,
                    total: Some(3),
                },
            )) = rx.try_recv()?
            else {
                return Err("Expected bytes".into());
            };
            assert_eq!(id, c.id());
            assert_eq!(sent, expected);
        }
        assert!(c.active());
        c.commit()?;
        assert!(!c.cancel() && !c.active());
        assert!(matches!(
            rx.try_recv()?,
            Event::Transfer(Update::Progress(_, Progress::Finishing))
        ));
        let mut next = Control::default();
        next.observe(&tx);
        let mut reader = next.reader(&b"private"[..], None, 0, 1);
        assert!(next.clone().cancel());
        assert!(reader.read_to_end(&mut out).is_err());
        assert_eq!(next.commit(), Err(CANCELLED));
        assert_eq!(out, b"abc");
        let mut closed = Control::default();
        closed.observe(&tx);
        drop(rx);
        assert!(closed.check().is_err());
        assert!(closed.cancelled());
        Ok(())
    }
    #[test]
    fn cancelled_work_never_touches_disk_or_network() -> Test {
        fixture::run(vec![], |s| {
            let control = Control::default();
            assert!(control.cancel());
            let post = crate::outgoing("room".into(), "me".into(), "hello".into(), String::new());
            let Event::Transfer(Update::Sent(id, p, Err(CANCELLED))) =
                s.execute(Command::Send(post, control.clone()))?
            else {
                return Err("Expected cancelled post".into());
            };
            assert!(p.failed);
            assert_eq!(control.id(), id);
            let dir = tempfile::tempdir()?;
            assert!(matches!(
                s.execute(Command::Downloads(
                    crate::downloads::Request::Save(
                        "file".into(),
                        "copy".into(),
                        crate::downloads::Destination::Exact(dir.path().join("copy"))
                    ),
                    control
                ))?,
                Event::Downloads(_, Err(CANCELLED))
            ));
            assert_eq!(dir.path().read_dir()?.count(), 0);
            Ok(())
        })
    }
    #[test]
    fn checkpoint_does_not_replace_confirmations_or_revive_accepted_posts() -> Test {
        let (tx, rx) = async_channel::unbounded();
        let mut control = Control::default();
        control.observe(&tx);
        let local = Attachment::local(PathBuf::from("a.txt"));
        let remote = |id: &str| {
            Attachment::from_result(&serde_json::json!({"id":id,"name":"a.txt"})).ok_or("file")
        };
        let mut workspace = Workspace::default();
        let mut post = crate::outgoing("room".into(), "me".into(), "body".into(), String::new());
        post.files = vec![local.clone(), local.clone()];
        workspace.enqueue(&post);
        let key = post.key().to_owned();
        control.checkpoint(&[remote("first")?, local.clone()]);
        let Event::Transfer(Update::Checkpoint(id, files)) = rx.try_recv()? else {
            return Err("Missing snapshot".into());
        };
        assert_eq!(id, control.id());
        assert!(workspace.checkpoint(&key, files));
        assert!(!workspace.checkpoint(&key, vec![]));
        assert!(!workspace.checkpoint(&key, vec![remote("different")?, local.clone()]));
        assert!(!workspace.checkpoint(&key, vec![local.clone(), local]));
        assert_eq!(
            workspace.pending("room").next().ok_or("missing")?.files[0].id,
            "first"
        );
        post.id = "sent".into();
        assert!(workspace.reconcile(&post));
        assert!(!workspace.checkpoint(&key, post.files));
        Ok(())
    }
    #[test]
    fn edit_failed_returns_to_same_empty_draft_only_and_never_resurrects() -> Test {
        let mut workspace = Workspace::default();
        let mut post = crate::outgoing("room".into(), "me".into(), "caption".into(), "root".into());
        post.files.push(Attachment::local("draft.txt".into()));
        let key = post.key().to_owned();
        workspace.enqueue(&post);
        assert!(workspace.retry_pending(&key).is_none());
        assert!(workspace.restore_pending(&key, "room:root").is_err());
        post.failed = true;
        workspace.enqueue(&post);
        assert!(workspace.restore_pending(&key, "room").is_err());
        workspace.edit("room:root", "existing".into());
        assert!(workspace.restore_pending(&key, "room:root").is_err());
        post = workspace.retry_pending(&key).ok_or("retry")?;
        assert!(!post.failed && workspace.retry_pending(&key).is_none());
        post.failed = true;
        workspace.reconcile(&post);
        workspace.discard_draft("room:root");
        workspace.restore_pending(&key, "room:root")?;
        assert!(workspace.pending("room").next().is_none());
        let draft = workspace.draft("room:root").ok_or("missing")?;
        assert_eq!(draft.body, "caption");
        assert!(draft.files == post.files);
        assert!(workspace.restore_pending(&key, "room:root").is_err());
        Ok(())
    }
    #[test]
    fn ignore_misdirected_receipts_and_preserve_pending_identity() -> Test {
        use crate::fixture::Exchange;
        use serde_json::json;
        for (field, wrong) in [
            ("id", "../invalid"),
            ("channel_id", "another"),
            ("user_id", "not-me"),
            ("pending_post_id", "someone-else"),
            ("root_id", "not-root"),
        ] {
            let mut receipt = json!({"id":"server","channel_id":"here","user_id":"reader","root_id":"root","message":"hi"});
            receipt[field] = json!(wrong);
            fixture::run(vec![Exchange::new("POST", "posts", receipt)], |s| {
                let p = crate::outgoing("here".into(), "reader".into(), "hi".into(), "root".into());
                let key = p.key().to_owned();
                let Event::Transfer(Update::Sent(_, failed, Err(_))) =
                    s.execute(Command::Send(p, Control::default()))?
                else {
                    return Err("Unexpected acceptance".into());
                };
                assert_eq!(key, failed.key());
                assert!(failed.failed && failed.id.is_empty());
                Ok(())
            })?;
        }
        Ok(())
    }
}
