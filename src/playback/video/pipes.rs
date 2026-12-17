//! Bound decoded data independently of file length. Reading the pipes on
//! separate threads lets the controller pause or kill a blocked decoder.
use super::{
    INVALID, Result,
    probe::{HEIGHT, Process, WIDTH},
};
use byteorder::{ByteOrder, LittleEndian};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use rodio::{ChannelCount, SampleRate, buffer::SamplesBuffer};
use std::{
    io::Read,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

const SAMPLES: usize = 1920; // 20 ms of interleaved stereo, 48 kHz
pub const CHUNK_MS: u64 = 20;
pub type Picture = Arc<RenderImage>;

fn frame(input: &mut impl Read) -> Option<Picture> {
    let mut image = RgbaImage::new(WIDTH, HEIGHT);
    input.read_exact(image.as_mut()).ok()?;
    // GPUI consumes BGRA, which was requested directly at the decoder.
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}
fn sound(input: &mut impl Read) -> Option<SamplesBuffer> {
    let mut bytes = [0u8; SAMPLES * 4];
    let mut n = 0;
    while n < bytes.len() {
        let next = input.read(&mut bytes[n..]).ok()?;
        if next == 0 {
            break;
        }
        n += next;
    }
    n -= n % 8;
    if n == 0 {
        return None;
    }
    let mut samples = vec![0.; n / 4];
    LittleEndian::read_f32_into(&bytes[..n], &mut samples);
    for sample in &mut samples {
        *sample = if sample.is_finite() {
            sample.clamp(-1., 1.)
        } else {
            0.
        };
    }
    Some(SamplesBuffer::new(
        ChannelCount::new(2)?,
        SampleRate::new(48000)?,
        samples,
    ))
}

pub struct Pipe<T> {
    channel: Option<Receiver<T>>,
}
impl<T: Send + 'static> Pipe<T> {
    fn read<R: Read + Send + 'static>(
        source: Option<R>,
        depth: usize,
        decode: fn(&mut R) -> Option<T>,
    ) -> Result<Self> {
        let Some(mut input) = source else {
            return Ok(Self { channel: None });
        };
        let (tx, rx) = mpsc::sync_channel(depth);
        thread::Builder::new()
            .name("murmur-decoder".into())
            .spawn(move || {
                while let Some(block) = decode(&mut input) {
                    if tx.send(block).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| INVALID)?;
        Ok(Self { channel: Some(rx) })
    }
    pub const fn ended(&self) -> bool {
        self.channel.is_none()
    }
    pub fn next(&mut self) -> Option<T> {
        match self.channel.as_ref()?.try_recv() {
            Ok(item) => Some(item),
            Err(TryRecvError::Disconnected) => {
                self.channel = None;
                None
            }
            Err(TryRecvError::Empty) => None,
        }
    }
}

pub struct Pipes {
    process: Process,
    pub frames: Pipe<Picture>,
    pub audio: Pipe<SamplesBuffer>,
}
impl Pipes {
    pub fn new(mut process: Process, video: bool, audio: bool) -> Result<Self> {
        let frames = Pipe::read(if video { process.0.stdout.take() } else { None }, 2, frame)?;
        let audio = Pipe::read(
            if audio { process.0.stderr.take() } else { None },
            12,
            sound,
        )?;
        Ok(Self {
            process,
            frames,
            audio,
        })
    }
    pub fn finished(&mut self) -> Result<bool> {
        if self.frames.ended()
            && self.audio.ended()
            && let Some(status) = self.process.0.try_wait().map_err(|_| INVALID)?
        {
            if !status.success() {
                return Err(INVALID);
            }
            return Ok(true);
        }
        Ok(false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_interleaved_samples_and_partial_frames() {
        let mut bytes = Vec::new();
        for f in [0.2f32, -0.1, f32::NAN, 3., 0.4] {
            bytes.extend(f.to_le_bytes());
        }
        let samples = sound(&mut bytes.as_slice())
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        assert_eq!(samples, [0.2, -0.1, 0., 1.]);
        assert!(sound(&mut [].as_slice()).is_none());
        assert!(frame(&mut bytes.as_slice()).is_none());
    }
}
