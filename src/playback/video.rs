//! Fixed-rate video and resampled audio share a clock. Seek, pause and close
//! terminate the old process before the file descriptor can be reused.
mod pipes;
mod probe;
use super::{Action, Position, Result, UpdateView};
use async_channel::Sender;
use pipes::{CHUNK_MS, Pipes};
use probe::{FPS, Probe};
use rodio::{MixerDeviceSink, Player, Source};
use std::{
    fs::File,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

const INVALID: &str = "Unsupported or damaged media. Try Save as.";
const TIMEOUT: Duration = Duration::from_secs(8);
const INTERVAL: Duration = Duration::from_millis(12);

struct Speaker {
    player: Player,
    _device: MixerDeviceSink,
}
impl Speaker {
    fn new(volume: f32) -> Result<Self> {
        let device = crate::sound::output()?;
        let player = Player::connect_new(device.mixer());
        player.set_volume(volume);
        Ok(Self {
            player,
            _device: device,
        })
    }
}
struct Stream {
    pipes: Pipes,
    output: Option<Speaker>,
    offset: Duration,
    started: Option<Instant>,
    last_data: Instant,
    frames: u64,
    chunks: u64,
    eof: Option<Instant>,
}
impl Stream {
    fn elapsed(&self, speed: f32) -> Duration {
        self.started
            .map_or(Duration::ZERO, |start| start.elapsed().mul_f32(speed))
    }
    fn consumed(&mut self) {
        let now = Instant::now();
        self.started.get_or_insert(now);
        self.last_data = now;
    }
    fn feed(&mut self, time: Duration, speed: f32) {
        let ahead = time.as_millis() + 120;
        while u128::from(self.chunks) * u128::from(CHUNK_MS) <= ahead {
            if self.output.as_ref().is_some_and(|s| s.player.len() >= 12) {
                break;
            }
            let Some(chunk) = self.pipes.audio.next() else {
                break;
            };
            self.consumed();
            if let Some(s) = &self.output {
                s.player.append(chunk.speed(speed));
            }
            self.chunks += 1;
        }
    }
    fn paint(&mut self, time: Duration, tx: &Sender<UpdateView>) -> bool {
        let mut frame = None;
        while u128::from(self.frames) * 1000 <= time.as_millis() * u128::from(FPS) {
            let Some(image) = self.pipes.frames.next() else {
                break;
            };
            self.consumed();
            frame = Some(image);
            self.frames += 1;
        }
        frame.is_some_and(|image| tx.send_blocking(UpdateView::Frame(image)).is_ok())
    }
    fn finished(&mut self) -> Result<bool> {
        if self.pipes.finished()? {
            if self.started.is_none() {
                return Err(INVALID);
            }
            // The final samples may still be in the audio device's buffer.
            let eof = self.eof.get_or_insert_with(Instant::now);
            if self.output.as_ref().is_none_or(|s| s.player.empty())
                && eof.elapsed() >= Duration::from_millis(100)
            {
                return Ok(true);
            }
        }
        if self.last_data.elapsed() > TIMEOUT {
            return Err("Media decoding timed out. Try Save as.");
        }
        Ok(false)
    }
}

struct Movie {
    file: File,
    probe: Probe,
    position: Position,
    speed: f32,
    volume: f32,
    active: Option<Stream>,
}
impl Movie {
    fn open(mut file: File) -> Result<Self> {
        let probe = Probe::read(&mut file)?;
        let position = Position {
            duration: probe.duration,
            ..Position::default()
        };
        Ok(Self {
            file,
            probe,
            position,
            speed: 1.,
            volume: 1.,
            active: None,
        })
    }
    fn start(&mut self, offset: Duration, playing: bool, tx: &Sender<UpdateView>) -> Result<()> {
        self.active = None;
        self.position.elapsed = offset;
        self.position.ended = false;
        self.position.playing = playing;
        if !self.probe.video && !playing {
            return Ok(());
        }
        let audio = playing && self.probe.audio;
        let output = if audio {
            match Speaker::new(self.volume) {
                Ok(s) => Some(s),
                Err(message) if self.probe.video => {
                    let _ = tx.send_blocking(UpdateView::Warning(message));
                    None
                }
                Err(message) => return Err(message),
            }
        } else {
            None
        };
        let proc = self.probe.decode(&mut self.file, offset, !playing)?;
        self.active = Some(Stream {
            pipes: Pipes::new(proc, self.probe.video, audio)?,
            output,
            offset,
            started: None,
            last_data: Instant::now(),
            frames: 0,
            chunks: 0,
            eof: None,
        });
        Ok(())
    }
    fn tick(&mut self, tx: &Sender<UpdateView>) -> Result<bool> {
        let Some(stream) = &mut self.active else {
            return Ok(false);
        };
        let time = stream.elapsed(self.speed);
        stream.feed(time, self.speed);
        if stream.paint(time, tx) && !self.position.playing {
            self.active = None;
            return Ok(true);
        }
        if self.position.playing {
            self.position.elapsed = stream.offset.saturating_add(time);
            if let Some(duration) = self.position.duration {
                self.position.elapsed = self.position.elapsed.min(duration);
            }
        }
        if stream.finished()? {
            self.active = None;
            self.position.ended = true;
            self.position.playing = false;
            if let Some(end) = self.position.duration {
                self.position.elapsed = end;
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn apply(&mut self, action: Action, tx: &Sender<UpdateView>) -> Result<()> {
        let p = self.position;
        match action {
            Action::Toggle if p.playing => {
                self.active = None;
                self.position.playing = false;
            }
            Action::Toggle => {
                self.start(if p.ended { Duration::ZERO } else { p.elapsed }, true, tx)?;
            }
            Action::Seek(pos) => {
                let to = p.duration.map_or(pos, |max| {
                    pos.min(max.saturating_sub(Duration::from_millis(75)))
                });
                self.start(to, p.playing, tx)?;
            }
            Action::Volume(volume) => {
                self.volume = volume.clamp(0., 1.);
                if let Some(s) = self.active.as_ref().and_then(|v| v.output.as_ref()) {
                    s.player.set_volume(self.volume);
                }
            }
            Action::Speed(value) => {
                self.speed = value.clamp(0.5, 2.);
                if p.playing {
                    self.start(p.elapsed, true, tx)?;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn run(file: File, inbox: &Receiver<Action>, tx: &Sender<UpdateView>) -> Result<()> {
    let mut movie = Movie::open(file)?;
    if tx.is_closed() {
        return Ok(());
    }
    movie.start(Duration::ZERO, true, tx)?;
    let mut last = None;
    while !tx.is_closed() {
        if movie.tick(tx)? || last.is_none_or(|t: Instant| t.elapsed() > Duration::from_millis(150))
        {
            if tx.send_blocking(UpdateView::Tick(movie.position)).is_err() {
                break;
            }
            last = Some(Instant::now());
        }
        let action = if movie.active.is_some() {
            match inbox.recv_timeout(INTERVAL) {
                Ok(action) => action,
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => continue,
            }
        } else {
            let Ok(action) = inbox.recv() else { break };
            action
        };
        movie.apply(action, tx)?;
        last = None;
    }
    Ok(())
}
