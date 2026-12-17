//! GPUI's quit observers have a shared 200 ms deadline. Keep weak drains
//! outside the application so a slow final sync can outlive that grace period.
use gpui_kit::{App, Global};
use murmur_core::Drain;
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub struct Saves(Rc<RefCell<Vec<Drain>>>);
impl Global for Saves {}

impl Saves {
    pub fn install(self, cx: &mut App) {
        cx.set_global(self);
        cx.on_app_quit(|cx| {
            let pending = cx.global::<Self>().pending();
            async move {
                for drain in pending {
                    drain.finish().await;
                }
            }
        })
        .detach();
    }

    fn register(&self, drain: Drain) {
        let mut jobs = self.0.borrow_mut();
        jobs.retain(|d| !d.done());
        jobs.push(drain);
    }
    fn pending(&self) -> Vec<Drain> {
        let jobs = self.0.borrow();
        for job in &*jobs {
            job.close();
        }
        jobs.iter().filter(|d| !d.done()).cloned().collect()
    }
    fn wait_until(&self, deadline: Instant) -> bool {
        self.pending().iter().all(|d| d.wait_until(deadline))
    }
    pub fn finish(&self) {
        if !self.wait_until(Instant::now() + Duration::from_secs(3)) {
            eprintln!("Murmur timed out waiting for final local changes.");
        }
    }
}
pub fn observe(drain: Drain, cx: &App) {
    cx.global::<Saves>().register(drain);
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::Writer;
    use std::sync::mpsc;

    #[test]
    fn timed_out_gui_can_still_wait_for_the_last_snapshot() -> Result<(), Box<dyn std::error::Error>>
    {
        let outside = Saves::default();
        let gui = outside.clone();
        let (ready, busy) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        let (saved, log) = mpsc::channel();
        let timeout = Duration::from_secs(3);
        let writer = Writer::new(move |n: &u32| {
            if *n == 1 {
                let _ = ready.send(());
                let _ = wait.recv_timeout(timeout);
            }
            let _ = saved.send(*n);
        });
        let ignored = Writer::new(|_: &String| {});
        let previous = ignored.drain();
        gui.register(previous.clone());
        assert!(previous.wait_until(Instant::now() + timeout));
        gui.register(writer.drain());
        assert_eq!(gui.0.borrow().len(), 1);
        writer.submit(1);
        busy.recv_timeout(timeout)?;
        writer.submit(2);
        writer.submit(3);
        assert!(!gui.wait_until(Instant::now()));
        writer.submit(4);
        drop(gui);
        drop(writer);
        resume.send(())?;
        assert!(outside.wait_until(Instant::now() + timeout));
        assert_eq!(log.try_iter().collect::<Vec<_>>(), [1, 3]);
        assert!(outside.pending().is_empty());
        Ok(())
    }
}
