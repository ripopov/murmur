//! Bound a busy account to one snapshot being written and one replacement.
//! A shutdown observer owns only a weak sender so signing out releases the
//! store and the account claim without waiting for application shutdown.
use super::Workspace;

pub struct Writer<T = Workspace> {
    sender: async_channel::Sender<Box<T>>,
    finished: async_channel::Receiver<()>,
}

#[derive(Clone)]
pub struct Drain<T> {
    sender: async_channel::WeakSender<Box<T>>,
    finished: async_channel::Receiver<()>,
}

impl<T: Send + 'static> Writer<T> {
    /// Serialize writes on a dedicated worker with just one newer snapshot
    /// waiting. Keep the drain alive for shutdown even after the UI is gone.
    #[must_use]
    pub fn new(mut save: impl FnMut(&T) + Send + 'static) -> Self {
        let (sender, queue) = async_channel::bounded::<Box<T>>(1);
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

    pub fn submit(&self, snapshot: T) {
        let _ = self.sender.force_send(Box::new(snapshot));
    }

    #[must_use]
    pub fn drain(&self) -> Drain<T> {
        Drain {
            sender: self.sender.downgrade(),
            finished: self.finished.clone(),
        }
    }
}

impl<T> Drain<T> {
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
        let save = Writer::new(move |state: &Workspace| {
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
