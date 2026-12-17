//! Native input timestamps only. Probes run off the UI thread, never report
//! keystrokes or windows, and leave GPUI's input clock untouched on failure.
use std::time::{Duration, Instant};
#[cfg(target_os = "linux")]
mod wayland;

pub fn samples() -> async_channel::Receiver<Instant> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new()
        .name("desktop-idle".into())
        .spawn(move || {
            if let Some(mut sample) = probe() {
                while !tx.is_closed() {
                    if let Some(at) = sample()
                        && tx.force_send(at).is_err()
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
        });
    rx
}
type Probe = Box<dyn FnMut() -> Option<Instant>>;

#[cfg(target_os = "windows")]
fn probe() -> Option<Probe> {
    // GetLastInputInfo returns a 32-bit tick count. Treat a wraparound
    // during the two system calls as a missing observation in debug builds.
    std::panic::catch_unwind(user_idle::UserIdle::get_time)
        .ok()?
        .ok()?;
    Some(Box::new(|| {
        let idle = std::panic::catch_unwind(user_idle::UserIdle::get_time)
            .ok()?
            .ok()?
            .duration();
        Instant::now().checked_sub(idle)
    }))
}

#[cfg(target_os = "linux")]
fn probe() -> Option<Probe> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s == "wayland")
    {
        // XWayland can only observe input delivered to X11 windows.
        return wayland::watch();
    }
    x11()
}
#[cfg(target_os = "linux")]
fn x11() -> Option<Probe> {
    use x11rb::{connection::Connection, protocol::screensaver};
    let (conn, index) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(index)?.root;
    Some(Box::new(move || {
        let reply = screensaver::query_info(&conn, root).ok()?.reply().ok()?;
        let millis = u64::from(reply.ms_since_user_input);
        Instant::now().checked_sub(Duration::from_millis(millis))
    }))
}
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const fn probe() -> Option<Probe> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    #[ignore = "requires an isolated X server with MIT-SCREEN-SAVER"]
    fn x11_query_reports_an_input_timestamp() -> Result<(), &'static str> {
        let mut read = super::x11().ok_or("no X11 connection")?;
        let last = read().ok_or("no XScreenSaver response")?;
        assert!(last <= super::Instant::now());
        Ok(())
    }
}

#[cfg(all(test, target_os = "windows"))]
#[test]
fn desktop_input_time_is_local() -> Result<(), &'static str> {
    let mut read = probe().ok_or("no Windows input clock")?;
    let timestamp = read().ok_or("GetLastInputInfo failed")?;
    assert!(timestamp <= Instant::now());
    Ok(())
}
