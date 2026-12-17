//! Bound a busy account to one snapshot being written and one replacement.
//! A shutdown observer owns only a weak sender so signing out releases the
//! store and the account claim without waiting for application shutdown.
use super::Workspace;
use event_listener::{Event, Listener};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

#[derive(Default)]
struct Completion {
    closed: AtomicBool,
    event: Event,
}

// Notify both asynchronous quit handlers and the final process wait, even if a
// worker panics. Completion indicates termination, not a successful disk write.
struct Notify(Arc<Completion>);
impl Drop for Notify {
    fn drop(&mut self) {
        self.0.closed.store(true, Ordering::Release);
        self.0.event.notify(usize::MAX);
    }
}

pub struct Writer<T = Workspace> {
    sender: async_channel::Sender<Box<T>>,
    finished: Arc<Completion>,
}

#[derive(Clone)]
pub struct Drain {
    close: Arc<dyn Fn() + Send + Sync>,
    finished: Arc<Completion>,
}

impl<T: Send + 'static> Writer<T> {
    /// Serialize writes on a dedicated worker with just one newer snapshot
    /// waiting. Keep the drain alive for shutdown even after the UI is gone.
    #[must_use]
    pub fn new(mut save: impl FnMut(&T) + Send + 'static) -> Self {
        let (sender, queue) = async_channel::bounded::<Box<T>>(1);
        let finished = Arc::new(Completion::default());
        let done = Notify(finished.clone());
        std::thread::spawn(move || {
            while let Ok(state) = queue.recv_blocking() {
                save(&state);
            }
            drop(save);
            drop(done);
        });
        Self { sender, finished }
    }

    pub fn submit(&self, snapshot: T) {
        let _ = self.sender.force_send(Box::new(snapshot));
    }

    #[must_use]
    pub fn drain(&self) -> Drain {
        let sender = self.sender.downgrade();
        Drain {
            close: Arc::new(move || {
                if let Some(tx) = sender.upgrade() {
                    tx.close();
                }
            }),
            finished: self.finished.clone(),
        }
    }
}

impl Drain {
    /// Stop accepting work. Already submitted snapshots still reach the writer.
    pub fn close(&self) {
        (self.close)();
    }

    #[must_use]
    pub fn done(&self) -> bool {
        self.finished.closed.load(Ordering::Acquire)
    }

    /// Register the listener before checking completion so an immediate finish
    /// cannot be lost between the condition and the wait.
    pub async fn finish(&self) {
        self.close();
        let listener = self.finished.event.listen();
        if !self.done() {
            listener.await;
        }
    }

    /// Final bounded wait after the GUI event loop has returned.
    #[must_use]
    pub fn wait_until(&self, deadline: Instant) -> bool {
        self.close();
        let listener = self.finished.event.listen();
        self.done() || listener.wait_deadline(deadline).is_some()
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
        assert!(!drain.done());
        assert!(!drain.wait_until(Instant::now()));
        release.send(())?;
        assert_eq!(records.recv_timeout(Duration::from_secs(3))?, "199");
        assert!(drain.wait_until(Instant::now() + Duration::from_secs(3)));
        assert!(drain.done());
        futures_lite::future::block_on(drain.finish());
        assert!(records.try_recv().is_err());
        Ok(())
    }

    #[test]
    fn retaining_a_shutdown_observer_does_not_keep_an_account_alive() {
        let (sender, receiver) = mpsc::channel();
        let writer = Writer::new(move |s: &String| {
            let _ = sender.send(s.len());
        });
        let drain = writer.drain();
        drop(writer);
        assert_eq!(
            receiver.recv_timeout(Duration::from_secs(3)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(drain.wait_until(Instant::now() + Duration::from_secs(3)));
        assert!(drain.wait_until(Instant::now()));
    }
}
