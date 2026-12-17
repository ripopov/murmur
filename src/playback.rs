//! One inline player per account. A fresh transfer ID prevents a cancelled
//! download, old decoder or closed window from reviving a player.
mod audio;
mod view;

use crate::Murmur;
use gpui_kit::{
    Entity, Window,
    component::slider::{SliderEvent, SliderState, SliderValue},
    prelude::*,
};
use murmur_core::{
    Attachment, Command, Event,
    transfer::{Control, Id, Progress, Update},
};
use std::{
    fs::File,
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, Default)]
struct Position {
    elapsed: Duration,
    duration: Option<Duration>,
    playing: bool,
    ended: bool,
}

#[derive(Clone, Copy)]
enum Action {
    Toggle,
    Seek(Duration),
    Volume(f32),
    Speed(f32),
}
#[derive(Clone, Copy)]
enum UpdateView {
    Tick(Position),
    Warning(&'static str),
    Error(&'static str),
}

fn run(file: File, inbox: &Receiver<Action>, tx: &async_channel::Sender<UpdateView>) -> Result<()> {
    if tx.is_closed() {
        return Ok(());
    }
    let mut track = audio::Audio::new(file)?;
    loop {
        let position = track.position();
        if tx.send_blocking(UpdateView::Tick(position)).is_err() {
            break;
        }
        let timeout = if position.playing {
            Duration::from_millis(150)
        } else {
            Duration::from_millis(500)
        };
        let action = match inbox.recv_timeout(timeout) {
            Ok(action) => action,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) if position.playing => continue,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Leave time for the last device buffer to drain before idling.
                track.suspend();
                let Ok(action) = inbox.recv() else { break };
                action
            }
        };
        if let Err(message) = track.apply(action) {
            let _ = tx.send_blocking(UpdateView::Warning(message));
        }
    }
    Ok(())
}

pub struct Player {
    file: String,
    post: String,
    control: Control,
    view: Entity<Deck>,
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.control.cancel();
    }
}

struct Deck {
    status: Option<&'static str>,
    progress: Progress,
    position: Option<Position>,
    scrubbing: bool,
    speed: usize,
    volume: f32,
    muted: bool,
    seek: Entity<SliderState>,
    level: Entity<SliderState>,
    controls: Option<SyncSender<Action>>,
}

impl Deck {
    fn new(cx: &mut Context<Self>) -> Self {
        let seek = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.1));
        let level = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(1.)
                .step(0.01)
                .default_value(1.)
        });
        cx.subscribe(&seek, |v, _, event, cx| {
            match event {
                SliderEvent::Change(_) => v.scrubbing = true,
                SliderEvent::Release(SliderValue::Single(value)) => {
                    v.scrubbing = false;
                    if let Ok(position) = Duration::try_from_secs_f32(*value) {
                        v.command(Action::Seek(position));
                    }
                }
                SliderEvent::Release(_) => {}
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&level, |v, _, event, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = event {
                v.muted = false;
                v.volume = *value;
                v.command(Action::Volume(*value));
                cx.notify();
            }
        })
        .detach();
        Self {
            status: None,
            progress: Progress::Queued,
            position: None,
            scrubbing: false,
            speed: 0,
            volume: 1.,
            muted: false,
            seek,
            level,
            controls: None,
        }
    }

    fn command(&mut self, action: Action) {
        self.status = None;
        if let Some(sender) = &self.controls
            && sender.try_send(action).is_err()
        {
            self.status = Some("The player is busy. Try again.");
        }
    }
    fn receive(&mut self, event: UpdateView, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            UpdateView::Tick(position) => {
                self.position = Some(position);
                if !self.scrubbing
                    && let Some(duration) = position.duration
                {
                    self.seek.update(cx, |v, cx| {
                        v.set_max(duration.as_secs_f32().max(0.1), w, cx);
                        v.set_value(position.elapsed.min(duration).as_secs_f32(), w, cx);
                    });
                }
            }
            UpdateView::Warning(message) => self.status = Some(message),
            UpdateView::Error(message) => {
                self.controls = None;
                self.position = None;
                self.status = Some(message);
            }
        }
        cx.notify();
    }
    fn start(&mut self, file: Result<File>, w: &mut Window, cx: &mut Context<Self>) {
        let file = match file {
            Ok(file) => file,
            Err(e) => {
                self.receive(UpdateView::Error(e), w, cx);
                return;
            }
        };
        let (control, inbox) = mpsc::sync_channel(16);
        let (tx, rx) = async_channel::bounded(2);
        if std::thread::Builder::new()
            .name("murmur-playback".into())
            .spawn(move || {
                if let Err(e) = run(file, &inbox, &tx) {
                    let _ = tx.send_blocking(UpdateView::Error(e));
                }
            })
            .is_err()
        {
            self.receive(UpdateView::Error("Cannot start the player."), w, cx);
            return;
        }
        self.controls = Some(control);
        cx.spawn_in(w, async move |deck, cx| {
            while let Ok(event) = rx.recv().await {
                if deck
                    .update_in(cx, |v, w, cx| v.receive(event, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
}

impl Murmur {
    pub fn observe_playback(&mut self, e: &Event, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        match e {
            Event::Transfer(Update::Progress(id, progress)) if player.control.id() == *id => {
                player.view.update(cx, |v, cx| {
                    v.progress = *progress;
                    cx.notify();
                });
            }
            Event::Deleted(p) if player.post == p.id => self.stop_playback(),
            Event::Changed(p, _) | Event::LiveEdit(p)
                if player.post == p.id && !p.files.iter().any(|file| file.id == player.file) =>
            {
                self.stop_playback();
            }
            _ => {}
        }
    }
    pub fn media_ready(&self, id: Id, file: Result<File>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(player) = &self.player
            && player.control.id() == id
        {
            player.view.update(cx, |v, cx| v.start(file, w, cx));
        }
    }
    pub fn stop_playback(&mut self) {
        if self.player.take().is_some() {
            self.scroll.invalidate();
            self.tools.result_list.invalidate();
        }
    }
    fn toggle_media(&mut self, file: &Attachment, post: &str, cx: &mut Context<Self>) {
        let close = self.playing(&file.id, post).is_some();
        self.stop_playback();
        if !close {
            self.preview_id.clear();
            self.preview = None;
            let control = Control::default();
            self.request(Command::Playback(file.id.clone(), control.clone()));
            self.player = Some(Player {
                file: file.id.clone(),
                post: post.into(),
                control,
                view: cx.new(Deck::new),
            });
            self.scroll.invalidate();
            self.tools.result_list.invalidate();
        }
        cx.notify();
    }
    fn playing(&self, file: &str, post: &str) -> Option<&Entity<Deck>> {
        self.player
            .as_ref()
            .filter(|p| p.file == file && p.post == post)
            .map(|p| &p.view)
    }
}
