//! Bound a busy account to one snapshot being written and one replacement.
//! A shutdown observer owns only a weak sender so signing out releases the
//! store and the account claim without waiting for application shutdown.
use super::Workspace;

pub struct Writer {
    sender: async_channel::Sender<Box<Workspace>>,
    finished: async_channel::Receiver<()>,
}

#[derive(Clone)]
pub struct Drain {
    sender: async_channel::WeakSender<Box<Workspace>>,
    finished: async_channel::Receiver<()>,
}

impl Writer {
    pub(crate) fn new(mut save: impl FnMut(&Workspace) + Send + 'static) -> Self {
        let (sender, queue) = async_channel::bounded::<Box<Workspace>>(1);
        let (done, finished) = async_channel::bounded(1);
        std::thread::spawn(move || {
            while let Ok(state) = queue.recv_blocking() {
                save(&state);
            }
            drop(save);
            done.close();
        });
        Self { sender, finished }
    }

    pub fn submit(&self, snapshot: Workspace) {
        let _ = self.sender.force_send(Box::new(snapshot));
    }

    #[must_use]
    pub fn drain(&self) -> Drain {
        Drain {
            sender: self.sender.downgrade(),
            finished: self.finished.clone(),
        }
    }
}

impl Drain {
    /// Stop accepting writes before waiting for the last snapshot's atomic
    /// replacement. This can also be called after the view has gone away.
    pub async fn finish(self) {
        if let Some(sender) = self.sender.upgrade() {
            sender.close();
        }
        let _ = self.finished.recv().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn keeps_only_the_latest_snapshot_even_with_a_stalled_disk() -> crate::fixture::Test {
        let (writes, records) = mpsc::channel();
        let (release, blocker) = mpsc::channel();
        let save = Writer::new(move |state| {
            let _ = writes.send(state.channel.clone());
            if state.channel == "first" {
                let _ = blocker.recv_timeout(Duration::from_secs(5));
            }
        });
        let mut state = Workspace {
            channel: "first".into(),
            ..Workspace::default()
        };
        save.submit(state.clone());
        assert_eq!(records.recv_timeout(Duration::from_secs(3))?, "first");
        for i in 0..200 {
            state.channel = i.to_string();
            save.submit(state.clone());
        }
        assert_eq!(save.sender.len(), 1);
        let drain = save.drain();
        drop(save);
        assert!(drain.sender.upgrade().is_none());
        assert!(!drain.finished.is_closed());
        release.send(())?;
        assert_eq!(records.recv_timeout(Duration::from_secs(3))?, "199");
        assert!(drain.finished.recv_blocking().is_err());
        assert!(records.try_recv().is_err());
        Ok(())
    }
}
