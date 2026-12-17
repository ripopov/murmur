//! Device and decoder operations (including blocking seeks) stay off the UI
//! thread. Replaying a completed file reuses the authenticated temporary copy.
use super::{Action, Position, Result};
use rodio::{Decoder, MixerDeviceSink, Player, Source};
use std::{
    fs::File,
    io::{BufReader, Seek},
    time::Duration,
};

const INVALID: &str = "Unsupported or damaged audio. Try saving this file.";
const NO_SEEK: &str = "This recording does not support seeking.";

fn decoder(file: &File) -> Result<Decoder<BufReader<File>>> {
    let mut input = file.try_clone().map_err(|_| INVALID)?;
    input.rewind().map_err(|_| INVALID)?;
    Decoder::try_from(input).map_err(|_| INVALID)
}

pub(super) fn supported(file: &File) -> bool {
    decoder(file).is_ok()
}

struct Output {
    player: Player,
    _device: MixerDeviceSink,
    start: Duration,
}
pub(super) struct Audio {
    output: Option<Output>,
    file: File,
    position: Position,
    speed: f32,
    volume: f32,
}
impl Audio {
    pub fn new(file: File) -> Result<Self> {
        let mut track = Self {
            output: None,
            file,
            position: Position::default(),
            speed: 1.,
            volume: 1.,
        };
        track.play(Duration::ZERO)?;
        Ok(track)
    }
    fn play(&mut self, start: Duration) -> Result<()> {
        // The decoder clones a file handle with a shared cursor. Shut down the
        // old output before rewinding or seeking the next decoder.
        self.suspend();
        let mut source = decoder(&self.file)?;
        if !start.is_zero() {
            source.try_seek(start).map_err(|_| NO_SEEK)?;
        }
        let device = crate::sound::output()?;
        let player = Player::connect_new(device.mixer());
        player.set_volume(self.volume);
        self.position = Position {
            elapsed: start,
            duration: source.total_duration(),
            playing: true,
            ended: false,
        };
        player.append(source.speed(self.speed));
        self.output = Some(Output {
            player,
            _device: device,
            start,
        });
        Ok(())
    }
    pub fn suspend(&mut self) {
        self.output = None;
        self.position.playing = false;
    }
    pub fn apply(&mut self, action: Action) -> Result<()> {
        let p = self.position();
        match action {
            Action::Toggle if p.playing => self.suspend(),
            Action::Toggle => self.play(if p.ended { Duration::ZERO } else { p.elapsed })?,
            Action::Seek(pos) if p.playing => self.play(pos)?,
            Action::Seek(pos) => {
                self.position.elapsed = pos;
                self.position.ended = false;
            }
            Action::Volume(volume) => {
                self.volume = volume.clamp(0., 1.);
                if let Some(output) = &self.output {
                    output.player.set_volume(self.volume);
                }
            }
            Action::Speed(speed) => {
                self.speed = speed.clamp(0.5, 2.);
                if p.playing {
                    self.play(p.elapsed)?;
                }
            }
        }
        Ok(())
    }
    pub fn position(&mut self) -> Position {
        if let Some(output) = &self.output
            && self.position.playing
        {
            let p = &mut self.position;
            let position = output
                .start
                .saturating_add(output.player.get_pos().mul_f32(self.speed));
            p.ended = output.player.empty();
            p.playing = !p.ended;
            p.elapsed = match p.duration {
                Some(duration) if p.ended => duration,
                Some(duration) => position.min(duration),
                None => position,
            };
        }
        self.position
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn recording() -> std::result::Result<File, Box<dyn std::error::Error>> {
        let mut file = tempfile::tempfile()?;
        let mut wav = hound::WavWriter::new(
            &mut file,
            hound::WavSpec {
                channels: 1,
                sample_rate: 8000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for i in 0..8000i16 {
            wav.write_sample(i)?;
        }
        wav.finalize()?;
        Ok(file)
    }
    #[test]
    fn decoder_handles_real_pcm_seek_and_replay()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let file = recording()?;
        let mut source = decoder(&file)?;
        assert_eq!(source.total_duration(), Some(Duration::from_secs(1)));
        assert_eq!(source.next(), Some(0.));
        source.try_seek(Duration::from_millis(500))?;
        let sample = source.next().ok_or("missing sample")?;
        assert!((sample - 4000. / 32768.).abs() < 0.0001);
        drop(source);
        assert_eq!(decoder(&file)?.count(), 8000);
        assert!(decoder(&tempfile::tempfile()?).is_err());
        Ok(())
    }
}
