//! Wake the owning account only. The GUI receives a signal with no credentials
//! or access to the underlying session, and no retry can outlive shutdown.
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Eq, PartialEq)]
enum Phase {
    #[default]
    Offline,
    Online,
    Closed,
}

#[derive(Default)]
struct State {
    phase: Phase,
    wake: bool,
    verify: bool,
    retry: Backoff,
    epoch: u64,
    deletes: std::collections::HashMap<String, String>,
}

const PACING: [u64; 6] = [1500, 4000, 15_000, 30_000, 60_000, 120_000];

/// Retry pacing shared by saved-session restoration and live sockets.
/// Each attempt sequence owns a separate instance.
#[derive(Default)]
pub struct Backoff {
    last_hint: Option<Instant>,
    interval: Duration,
    attempts: usize,
}

impl Backoff {
    pub fn schedule(&mut self) -> Duration {
        self.interval = Duration::from_millis(PACING[self.attempts]);
        self.attempts = (self.attempts + 1).min(PACING.len() - 1);
        self.interval
    }

    #[must_use]
    pub const fn interval(&self) -> Duration {
        self.interval
    }

    pub fn hint(&mut self, now: Instant) -> bool {
        if self
            .last_hint
            .is_some_and(|last| now.saturating_duration_since(last) < self.interval)
        {
            return false;
        }
        self.last_hint = Some(now);
        true
    }
}

impl State {
    fn schedule(&mut self) -> Duration {
        if self.phase == Phase::Closed {
            return Duration::ZERO;
        }
        self.phase = Phase::Offline;
        self.wake = false;
        self.retry.schedule()
    }

    fn signal(&mut self, now: Instant, manual: bool) -> bool {
        if self.phase == Phase::Closed || self.wake || (!manual && !self.retry.hint(now)) {
            return false;
        }
        self.wake = true;
        if manual {
            self.retry.last_hint = Some(now);
        }
        true
    }

    fn verified(&mut self) {
        if self.phase == Phase::Closed {
            return;
        }
        self.epoch = self.epoch.wrapping_add(1);
        self.phase = Phase::Online;
        self.wake = false;
        self.retry = Backoff {
            interval: Duration::from_millis(PACING[0]),
            ..Backoff::default()
        };
    }
}

/// Remember only identities, never message bodies. History, polling and live
/// delivery share this bounded account-local window across socket restarts.
struct Deliveries(lru::LruCache<String, ()>);
impl Default for Deliveries {
    fn default() -> Self {
        Self(lru::LruCache::new(
            std::num::NonZeroUsize::new(4096).unwrap_or(std::num::NonZeroUsize::MIN),
        ))
    }
}

#[derive(Default)]
struct Gate {
    state: Mutex<State>,
    signal: Condvar,
    deliveries: Mutex<Deliveries>,
}

#[derive(Default, Clone)]
pub struct Connection(Arc<Gate>);

#[derive(Eq, PartialEq, Debug)]
pub enum Retry {
    Closed,
    Scheduled,
    Immediate,
    Expired,
}

impl Connection {
    pub(crate) fn offline_epoch(&self) -> Option<u64> {
        self.0
            .state
            .lock()
            .ok()
            .and_then(|state| (state.phase == Phase::Offline).then_some(state.epoch))
    }

    // Only the owning account may classify a server echo as a local removal.
    pub(crate) fn mark_delete(&self, channel: &str, id: &str) {
        if let Ok(mut state) = self.0.state.lock()
            && state.phase != Phase::Closed
        {
            state.deletes.insert(id.into(), channel.into());
        }
    }

    pub(crate) fn take_delete(&self, channel: &str, id: &str) -> bool {
        self.0.state.lock().is_ok_and(|mut s| {
            if s.deletes.get(id).is_some_and(|room| room == channel) {
                s.deletes.remove(id);
                true
            } else {
                false
            }
        })
    }

    pub(crate) fn clear_deletes(&self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.deletes.clear();
        }
    }

    pub(crate) fn fresh(&self, id: &str) -> bool {
        !id.is_empty()
            && self
                .0
                .deliveries
                .lock()
                .is_ok_and(|mut seen| seen.0.put(id.to_owned(), ()).is_none())
    }

    pub(crate) fn remember(&self, page: &crate::Page) {
        if let Ok(mut seen) = self.0.deliveries.lock() {
            for p in page
                .posts
                .iter()
                .chain(page.parent.iter())
                .filter(|p| !p.id.is_empty())
            {
                seen.0.put(p.id.clone(), ());
            }
        }
    }

    /// An actual change in interfaces or activation can advance one retry or
    /// ask for a heartbeat. Repeated hints leave the backoff in place.
    pub fn network_changed(&self) {
        self.signal(false);
    }

    /// The user explicitly requested another attempt.
    pub fn retry(&self) {
        self.signal(true);
    }

    fn signal(&self, manual: bool) {
        if let Ok(mut state) = self.0.state.lock()
            && state.signal(Instant::now(), manual)
        {
            self.0.signal.notify_one();
        }
    }

    // Coalesce HTTP authorization failures and wake the same worker even
    // while it is backing off. Do not reset the pool or the retry deadline.
    pub(crate) fn request_verification(&self) {
        if let Ok(mut state) = self.0.state.lock()
            && state.phase != Phase::Closed
            && !state.verify
        {
            state.verify = true;
            self.0.signal.notify_one();
        }
    }

    pub(crate) fn must_verify(&self) -> bool {
        self.0
            .state
            .lock()
            .is_ok_and(|mut state| std::mem::take(&mut state.verify))
    }

    pub(crate) fn close(&self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.phase = Phase::Closed;
            state.deletes.clear();
            drop(state);
            self.0.signal.notify_all();
        }
    }

    #[must_use]
    pub fn online(&self) -> bool {
        self.0.state.lock().is_ok_and(|s| s.phase == Phase::Online)
    }
    pub(crate) fn closed(&self) -> bool {
        self.0
            .state
            .lock()
            .map_or(true, |s| s.phase == Phase::Closed)
    }

    pub(crate) fn verified(&self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.verified();
        }
    }
    pub(crate) fn probe(&self) -> bool {
        self.0
            .state
            .lock()
            .is_ok_and(|mut state| state.phase == Phase::Online && std::mem::take(&mut state.wake))
    }
    pub(crate) fn schedule(&self) -> Duration {
        self.0
            .state
            .lock()
            .map_or(Duration::ZERO, |mut s| s.schedule())
    }
    pub(crate) fn wait(&self, delay: Duration, invalidated: impl Fn() -> bool) -> Retry {
        let start = Instant::now();
        loop {
            let Ok(state) = self.0.state.lock() else {
                return Retry::Closed;
            };
            let Ok((mut state, _)) = self.0.signal.wait_timeout_while(
                state,
                delay.saturating_sub(start.elapsed()),
                |s| s.phase != Phase::Closed && !s.wake && !s.verify,
            ) else {
                return Retry::Closed;
            };
            if state.phase == Phase::Closed {
                return Retry::Closed;
            }
            if std::mem::take(&mut state.verify) {
                drop(state);
                if invalidated() {
                    return Retry::Expired;
                }
            } else if std::mem::take(&mut state.wake) {
                return Retry::Immediate;
            } else {
                return Retry::Scheduled;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_verified_connection_resets_backoff_and_hints_are_throttled() {
        let mut state = State::default();
        let now = Instant::now();
        assert_eq!(state.schedule(), Duration::from_millis(1500));
        assert!(state.signal(now, false));
        assert!(!state.signal(now, false));
        assert_eq!(state.schedule(), Duration::from_secs(4));
        assert!(!state.signal(now + Duration::from_secs(3), false));
        assert!(state.signal(now + Duration::from_secs(4), false));
        for n in [15, 30, 60, 120, 120] {
            assert_eq!(state.schedule(), Duration::from_secs(n));
        }
        assert!(!state.signal(now + Duration::from_secs(11), false));
        assert!(state.signal(now + Duration::from_secs(11), true));
        state.verified();
        assert_eq!(state.schedule(), Duration::from_millis(1500));
    }
    #[test]
    fn account_stop_and_retry_wake_only_their_own_worker() {
        let a = Connection::default();
        let other = Connection::default();
        a.verified();
        assert!(a.online());
        a.network_changed();
        assert!(a.probe());
        assert!(!a.probe());
        let next = a.schedule();
        a.retry();
        assert_eq!(a.wait(next, || false), Retry::Immediate);
        assert_eq!(other.wait(Duration::ZERO, || false), Retry::Scheduled);
        let checks = std::cell::Cell::new(0);
        a.request_verification();
        a.request_verification();
        assert_eq!(
            a.wait(Duration::ZERO, || {
                checks.set(checks.get() + 1);
                false
            }),
            Retry::Scheduled
        );
        assert_eq!(checks.get(), 1);
        a.request_verification();
        assert_eq!(a.wait(Duration::from_secs(120), || true), Retry::Expired);
        let waiter = a.clone();
        let thread = std::thread::spawn(move || waiter.wait(Duration::from_secs(15), || false));
        a.close();
        assert_eq!(thread.join().ok(), Some(Retry::Closed));
        a.verified();
        assert!(!a.online());
        assert!(a.closed());
        assert!(!other.closed());
    }
}
