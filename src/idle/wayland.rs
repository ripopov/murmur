//! A new watch is inconclusive until the compositor has acknowledged it and
//! we have either observed a resume or outlasted two notification deadlines.
use super::{Duration, Instant, Probe};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat},
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{Event, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
const THRESHOLD: u32 = 1000;
const TIMEOUT: Duration = Duration::from_millis(1000);
#[derive(Default)]
struct Evidence {
    confirmed: Option<Instant>,
    idle: Option<Instant>,
    observed: bool,
    removed: bool,
}
impl Evidence {
    const fn observe(&mut self, event: &Event, now: Instant) {
        match event {
            Event::Idled => self.idle = Some(now),
            Event::Resumed => {
                self.idle = None;
                self.observed = true;
            }
            _ => {}
        }
    }
    fn last(&mut self, now: Instant) -> Option<Instant> {
        let confirmed = self.confirmed?;
        if self.removed || now < confirmed {
            return None;
        }
        if let Some(at) = self.idle {
            return if self.observed && at <= now {
                at.checked_sub(TIMEOUT)
            } else {
                None
            };
        }
        if !self.observed && now.duration_since(confirmed) < 2 * TIMEOUT {
            return None;
        }
        self.observed = true;
        Some(now)
    }
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Evidence {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        globals: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::GlobalRemove { .. } = e {
            state.removed = !globals.with_list(|g| {
                g.iter().any(|entry| entry.interface == "wl_seat")
                    && g.iter()
                        .any(|entry| entry.interface == "ext_idle_notifier_v1")
            });
        }
    }
}
delegate_noop!(Evidence: ignore wl_seat::WlSeat);
delegate_noop!(Evidence: ignore ExtIdleNotifierV1);
impl Dispatch<ExtIdleNotificationV1, ()> for Evidence {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        e: Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.observe(&e, Instant::now());
    }
}

pub(super) fn watch() -> Option<Probe> {
    let conn = Connection::connect_to_env().ok()?;
    let (registry, mut queue) = registry_queue_init::<Evidence>(&conn).ok()?;
    let handle = queue.handle();
    let seat: wl_seat::WlSeat = registry.bind(&handle, 1..=1, ()).ok()?;
    let notifier: ExtIdleNotifierV1 = registry.bind(&handle, 1..=2, ()).ok()?;
    let mut state = Evidence::default();
    let _notification = if notifier.version() >= 2 {
        notifier.get_input_idle_notification(THRESHOLD, &seat, &handle, ())
    } else {
        notifier.get_idle_notification(THRESHOLD, &seat, &handle, ())
    };
    queue.roundtrip(&mut state).ok()?;
    state.confirmed = Some(Instant::now());
    Some(Box::new(move || {
        queue.roundtrip(&mut state).ok()?;
        state.last(Instant::now())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_compositor_watch_does_not_invent_input() {
        let mut state = Evidence::default();
        let start = Instant::now();
        assert!(state.last(start + 4 * TIMEOUT).is_none());
        state.confirmed = Some(start);
        assert!(state.last(start + TIMEOUT).is_none());
        state.observe(&Event::Idled, start + TIMEOUT);
        assert!(state.last(start + 5 * TIMEOUT).is_none());
        state.observe(&Event::Resumed, start + 6 * TIMEOUT);
        assert_eq!(state.last(start + 6 * TIMEOUT), Some(start + 6 * TIMEOUT));
        state.observe(&Event::Idled, start + 7 * TIMEOUT);
        assert_eq!(state.last(start + 68 * TIMEOUT), Some(start + 6 * TIMEOUT));
    }
    #[test]
    fn continuous_input_elsewhere_qualifies_after_two_intervals() {
        let start = Instant::now();
        let mut state = Evidence {
            confirmed: Some(start),
            ..Evidence::default()
        };
        assert_eq!(state.last(start + 2 * TIMEOUT), Some(start + 2 * TIMEOUT));
        state.removed = true;
        assert!(state.last(start + 3 * TIMEOUT).is_none());
    }
}
