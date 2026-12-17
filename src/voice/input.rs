//! The CPAL callback only converts and queues samples. Hound, storage and
//! UI messages run on a worker that can be cancelled even if a device stalls.
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use hound::{WavSpec, WavWriter};
use murmur_core::voice::{self, Recording};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    io::BufWriter,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};

const DEVICE: &str = "Microphone unavailable. Check your input device and microphone permissions.";
const LOST: &str = "Microphone interrupted. Check the device and record again.";
const FORMAT: &str = "Unsupported microphone format. Choose another input device.";
const HEADER: u64 = 44;
type Result<T> = std::result::Result<T, &'static str>;

pub enum Update {
    Meter(Duration, u16),
    Finished(Result<Recording>),
}
pub struct Session {
    pub stop: SyncSender<()>,
    pub updates: async_channel::Receiver<Update>,
}

fn connect<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    mut tx: Producer<i16>,
    lost: Arc<AtomicBool>,
) -> Result<cpal::Stream>
where
    f32: FromSample<T>,
{
    let channels = config.channels;
    let rate = u128::from(config.sample_rate);
    let began = Instant::now();
    let mut accepted = 0u128;
    let fail = lost.clone();
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                // Some virtual sources deliver unclocked samples. Bound the number
                // accepted in a burst while allowing for device buffer latency.
                let budget = rate * (began.elapsed().as_millis() + 200) / 1000;
                for frame in data.chunks_exact(usize::from(channels)) {
                    if accepted >= budget {
                        return;
                    }
                    let mixed = frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>()
                        / f32::from(channels);
                    let mono = i16::from_sample(mixed.clamp(-1., 1.));
                    if tx.push(mono).is_err() {
                        lost.store(true, Ordering::Relaxed);
                        return;
                    }
                    accepted += 1;
                }
            },
            move |err| {
                if err.kind() != cpal::ErrorKind::RealtimeDenied {
                    fail.store(true, Ordering::Relaxed);
                }
            },
            Some(Duration::from_secs(3)),
        )
        .map_err(|_| DEVICE)
}
struct Input {
    samples: Consumer<i16>,
    rate: u32,
    lost: Arc<AtomicBool>,
    _stream: cpal::Stream,
}
impl Input {
    fn open() -> Result<Self> {
        let device = cpal::default_host().default_input_device().ok_or(DEVICE)?;
        let config = device.default_input_config().map_err(|_| DEVICE)?;
        let rate = config.sample_rate();
        if !(8000..=192_000).contains(&rate) || !(1..=16).contains(&config.channels()) {
            return Err(FORMAT);
        }
        let lost = Arc::new(AtomicBool::new(false));
        let (tx, samples) = RingBuffer::<i16>::new(usize::try_from(rate).map_err(|_| FORMAT)?);
        let stream = match config.sample_format() {
            SampleFormat::I16 => connect::<i16>(&device, config.into(), tx, lost.clone()),
            SampleFormat::I32 => connect::<i32>(&device, config.into(), tx, lost.clone()),
            SampleFormat::I8 => connect::<i8>(&device, config.into(), tx, lost.clone()),
            SampleFormat::U16 => connect::<u16>(&device, config.into(), tx, lost.clone()),
            SampleFormat::U8 => connect::<u8>(&device, config.into(), tx, lost.clone()),
            SampleFormat::F32 => connect::<f32>(&device, config.into(), tx, lost.clone()),
            SampleFormat::F64 => connect::<f64>(&device, config.into(), tx, lost.clone()),
            _ => Err(FORMAT),
        }?;
        stream.play().map_err(|_| DEVICE)?;
        Ok(Self {
            samples,
            rate,
            lost,
            _stream: stream,
        })
    }
}

fn capture(
    limit: u64,
    stop: &Receiver<()>,
    updates: &async_channel::Sender<Update>,
) -> Result<Recording> {
    let mut input = Input::open()?;
    let rate = input.rate;
    let file = tempfile::tempfile().map_err(|_| voice::FAILED)?;
    let spec = WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = WavWriter::new(BufWriter::new(&file), spec).map_err(|_| voice::FAILED)?;
    let start = Instant::now();
    let mut last = start;
    let mut data = start;
    let mut peak = 0;
    let mut count = 0u64;
    let duration = loop {
        let finish = match stop.recv_timeout(Duration::from_millis(10)) {
            Ok(()) => true,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(LOST),
            Err(mpsc::RecvTimeoutError::Timeout) => false,
        };
        if input.lost.load(Ordering::Relaxed) || data.elapsed() > Duration::from_secs(3) {
            return Err(LOST);
        }
        let goal = u128::from(rate) * start.elapsed().as_millis() / 1000;
        let mut full = false;
        while u128::from(count) < goal {
            if voice::should_stop(HEADER + 2 * count, limit.saturating_sub(1)) {
                full = true;
                break;
            }
            let Ok(sample) = input.samples.pop() else {
                break;
            };
            peak = peak.max(sample.unsigned_abs());
            wav.write_sample(sample).map_err(|_| voice::FAILED)?;
            count += 1;
        }
        let elapsed = Duration::from_millis(count * 1000 / u64::from(rate));
        if start.elapsed().saturating_sub(elapsed) < Duration::from_secs(1) {
            data = Instant::now();
        }
        if full || finish {
            break elapsed;
        }
        if last.elapsed() >= Duration::from_millis(80) {
            let _ = updates.try_send(Update::Meter(elapsed, peak));
            last = Instant::now();
            peak = 0;
        }
    };
    drop(input);
    if duration < voice::MIN {
        return Err(voice::SHORT);
    }
    wav.finalize().map_err(|_| voice::FAILED)?;
    let size = file.metadata().map_err(|_| voice::FAILED)?.len();
    if !voice::within_limit(size) || size > limit {
        return Err(voice::LARGE);
    }
    Ok(Recording { file, duration })
}

pub fn begin(limit: u64) -> Result<Session> {
    let (stop, rx) = mpsc::sync_channel(1);
    let (tx, updates) = async_channel::bounded(3);
    std::thread::Builder::new()
        .name("murmur-voice".into())
        .spawn(move || {
            let result = capture(limit, &rx, &tx);
            let _ = tx.send_blocking(Update::Finished(result));
        })
        .map_err(|_| DEVICE)?;
    Ok(Session { stop, updates })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::io::Seek;
    #[test]
    #[ignore = "Requires scripts/isolated-test with null capture"]
    fn isolated_voice_writes_seekable_pcm_and_discards_short_holds()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            std::env::var("MURMUR_TEST_KEYRING").as_deref(),
            Ok("isolated")
        );
        let path = std::env::var_os("ALSA_CONFIG_PATH").ok_or("missing ALSA config")?;
        assert_eq!(
            std::fs::read_to_string(path)?.trim(),
            "pcm.!default { type null }"
        );
        let (stop, rx) = mpsc::sync_channel(1);
        let (updates, _meter) = async_channel::bounded(3);
        stop.send(())?;
        assert_eq!(capture(voice::MAX, &rx, &updates).err(), Some(voice::SHORT));
        let session = begin(voice::MAX)?;
        let mut clip = loop {
            match session.updates.recv_blocking()? {
                Update::Meter(time, _) if time > Duration::from_millis(450) => {
                    let _ = session.stop.try_send(());
                }
                Update::Meter(..) => {}
                Update::Finished(clip) => break clip?,
            }
        };
        clip.file.rewind()?;
        let wav = hound::WavReader::new(clip.file)?;
        assert_eq!(wav.spec().channels, 1);
        assert_eq!(wav.spec().bits_per_sample, 16);
        assert!(wav.duration() > wav.spec().sample_rate / 3);
        Ok(())
    }
}
