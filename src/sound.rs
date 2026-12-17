//! Device access and decoding live on a lazy worker. A burst of messages
//! replaces the short cue in progress instead of stacking audio streams.
use murmur_core::alerts::{
    Sound,
    sounds::{Cue, Source as Origin, Theme},
};
use rodio::{
    Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source,
    source::{self, SineWave},
};
#[cfg(any(test, target_os = "windows"))]
use std::path::PathBuf;
use std::{
    fs::File,
    path::Path,
    sync::{
        OnceLock,
        mpsc::{self, SyncSender},
    },
    time::Duration,
};

type Result<T> = std::result::Result<T, &'static str>;
type Audio = Box<dyn Source + Send>;
const INVALID: &str = "Choose a playable WAV, MP3, M4A, FLAC or Ogg file up to 8 MB.";
const UNAVAILABLE: &str = "Audio output unavailable. Check your sound device.";

fn note(hz: f32, ms: u64) -> impl Source + Send {
    let length = Duration::from_millis(ms);
    SineWave::new(hz)
        .mix(SineWave::new(hz * 2.).amplify(0.06))
        .take_duration(length)
        .fade_in(Duration::from_millis(6))
        .fade_out(length)
        .amplify(0.32)
}
fn tone(event: Sound, theme: Theme) -> Audio {
    let (a, b) = match event {
        Sound::Message => (523.25, 659.26),
        Sound::Favorite => (659.26, 987.77),
        Sound::Mention => (587.33, 880.),
        Sound::Personal => (783.99, 1046.5),
        Sound::Sent => (695., 523.25),
    };
    if theme == Theme::Minimal {
        Box::new(note(b, 138))
    } else {
        Box::new(source::from_iter([note(a, 112), note(b, 248)]))
    }
}
pub fn validate(path: &Path) -> Result<()> {
    file(path)?.next().map(|_| ()).ok_or(INVALID)
}
fn file(path: &Path) -> Result<Audio> {
    let info = path.metadata().map_err(|_| INVALID)?;
    if !info.is_file() || info.len() > 8 * 1024 * 1024 {
        return Err(INVALID);
    }
    let input = File::open(path).map_err(|_| INVALID)?;
    let audio = Decoder::try_from(input).map_err(|_| INVALID)?;
    Ok(Box::new(audio.take_duration(Duration::from_secs(5))))
}
#[cfg(any(test, target_os = "windows"))]
fn windows_sound(root: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let base = PathBuf::from(root?);
    base.is_absolute()
        .then(|| base.join("Media").join("Windows Notify Messaging.wav"))
}
#[cfg(target_os = "windows")]
fn system_sound() -> Option<Audio> {
    file(&windows_sound(std::env::var_os("WINDIR"))?).ok()
}
#[cfg(not(target_os = "windows"))]
fn system_sound() -> Option<Audio> {
    file(Path::new(
        "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
    ))
    .ok()
}
fn decode(cue: &Cue) -> Result<Audio> {
    if cue.volume == 0 {
        return Err("Volume is zero.");
    }
    let audio = match &cue.source {
        Origin::Builtin(event, theme) => tone(*event, *theme),
        Origin::File(path) => file(path)?,
        Origin::System => system_sound().unwrap_or_else(|| tone(Sound::Message, Theme::Quiet)),
    };
    Ok(Box::new(
        audio.amplify(f32::from(cue.volume.min(100)) / 100.),
    ))
}
pub fn output() -> Result<MixerDeviceSink> {
    let mut device = DeviceSinkBuilder::open_default_sink().map_err(|_| UNAVAILABLE)?;
    device.log_on_drop(false);
    Ok(device)
}
struct Request {
    cue: Cue,
    reply: async_channel::Sender<Result<()>>,
}
#[derive(Default)]
struct Output {
    active: Option<Player>,
    device: Option<MixerDeviceSink>,
}
impl Output {
    fn start(&mut self, cue: &Cue) -> Result<()> {
        let audio = decode(cue)?;
        let device = match &mut self.device {
            Some(device) => device,
            None => self.device.insert(output()?),
        };
        let player = Player::connect_new(device.mixer());
        player.append(audio);
        if let Some(old) = self.active.replace(player) {
            old.stop();
        }
        Ok(())
    }
}
fn worker(inbox: &mpsc::Receiver<Request>) {
    let mut output = Output::default();
    loop {
        let request = if output.device.is_some() {
            match inbox.recv_timeout(Duration::from_secs(8)) {
                Ok(item) => item,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    output = Output::default();
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(item) = inbox.recv() else { break };
            item
        };
        let result = output.start(&request.cue);
        let _ = request.reply.try_send(result);
    }
}
pub fn play(cue: Cue) -> Result<async_channel::Receiver<Result<()>>> {
    static PLAYER: OnceLock<Option<SyncSender<Request>>> = OnceLock::new();
    let tx = PLAYER
        .get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel(3);
            std::thread::Builder::new()
                .name("murmur-alerts".into())
                .spawn(move || worker(&rx))
                .ok()?;
            Some(tx)
        })
        .as_ref()
        .ok_or(UNAVAILABLE)?;
    let (reply, rx) = async_channel::bounded(1);
    tx.try_send(Request { cue, reply })
        .map_err(|_| "Audio output is busy. Try again.")?;
    Ok(rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builtins_are_distinct_bounded_and_scale_linearly() -> Result<()> {
        let mut previous = Vec::new();
        for event in [
            Sound::Personal,
            Sound::Mention,
            Sound::Favorite,
            Sound::Message,
            Sound::Sent,
        ] {
            let mut cue = Cue {
                source: Origin::Builtin(event, Theme::Quiet),
                volume: 100,
            };
            let samples: Vec<_> = decode(&cue)?.collect();
            assert!(samples.len() > 8000 && samples.len() < 20000);
            assert!(
                samples.iter().all(|s| s.abs() <= 0.4) && samples.iter().any(|s| s.abs() > 0.1)
            );
            assert_ne!(samples, previous);
            cue.volume = 50;
            assert!(
                decode(&cue)?
                    .zip(&samples)
                    .all(|(soft, loud)| (soft - loud * 0.5).abs() < 0.00001)
            );
            assert!(tone(event, Theme::Minimal).count() < samples.len());
            previous = samples;
        }
        Ok(())
    }
    #[test]
    fn malformed_custom_sounds_are_silent() -> std::io::Result<()> {
        let input = tempfile::NamedTempFile::new()?;
        std::fs::write(input.path(), b"invalid")?;
        assert!(file(input.path()).is_err());
        input.as_file().set_len(10 * 1024 * 1024)?;
        assert!(file(input.path()).is_err());
        assert!(
            decode(&Cue {
                source: Origin::System,
                volume: 0
            })
            .is_err()
        );
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires scripts/isolated-test with a null ALSA device"]
    fn isolated_audio_opens_and_reuses_the_default_sink() -> Result<()> {
        assert_eq!(
            std::env::var("MURMUR_TEST_KEYRING").as_deref(),
            Ok("isolated")
        );
        let path = std::env::var_os("ALSA_CONFIG_PATH").ok_or("missing ALSA config")?;
        assert!(std::fs::read_to_string(path).is_ok_and(|config| config.contains("type null")));
        for event in [Sound::Message, Sound::Sent] {
            play(Cue {
                source: Origin::Builtin(event, Theme::Quiet),
                volume: 25,
            })?
            .recv_blocking()
            .map_err(|_| UNAVAILABLE)??;
        }
        Ok(())
    }
    #[test]
    fn missing_system_folder_never_resolves_against_working_directory() {
        assert_eq!(windows_sound(None), None);
        assert_eq!(windows_sound(Some("relative".into())), None);
        let root = std::env::temp_dir();
        assert_eq!(
            windows_sound(Some(root.clone().into_os_string())),
            Some(root.join("Media/Windows Notify Messaging.wav"))
        );
    }
}
