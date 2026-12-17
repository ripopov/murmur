//! Voice recordings share the ordinary encrypted attachment and retry path.
use crate::{Attachment, Feature, Result, Selection, Session};
use std::{fs::File, time::Duration};

pub const MAX: u64 = 100_000_000;
pub const RESERVE: u64 = 5_000_000;
pub const MIN: Duration = Duration::from_millis(350);
pub const SHORT: &str = "Hold the microphone for at least 0.35 seconds to record a message.";
pub const LARGE: &str = "Voice message too large. Record a shorter message.";
pub const FAILED: &str = "Cannot finalize this recording. Check available storage.";

pub struct Recording {
    pub file: File,
    pub duration: Duration,
}

#[must_use]
pub const fn offer(text: &str, attached: bool, editing: bool, sending: bool) -> bool {
    text.is_empty() && !attached && !editing && !sending
}

#[must_use]
pub const fn within_limit(bytes: u64) -> bool {
    bytes > 0 && bytes < MAX
}

#[must_use]
pub const fn should_stop(bytes: u64, server_limit: u64) -> bool {
    bytes >= MAX - RESERVE || bytes >= server_limit
}

pub(crate) fn validate(bytes: u64, duration: Duration, limit: u64) -> Result<()> {
    if duration < MIN {
        return Err(SHORT);
    }
    if !within_limit(bytes) {
        return Err(LARGE);
    }
    if bytes > limit {
        return Err(Selection::LARGE);
    }
    Ok(())
}

/// A label for Murmur's generated filenames. Duration is a display hint
/// only. Playback reads the actual stream metadata.
#[must_use]
pub fn label(name: &str) -> Option<String> {
    let (key, duration) = name
        .strip_prefix("voice-")?
        .strip_suffix("ms.wav")?
        .split_once('-')?;
    if key.len() != 12 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let millis = duration.parse::<u64>().ok()?;
    Some(format!(
        "Voice message · {}",
        crate::media::elapsed(millis.div_ceil(1000))
    ))
}
impl Session {
    pub(crate) fn prepare_voice(&self, recording: Recording) -> Result<Attachment> {
        if !self.config.enabled(Feature::Uploads) {
            return Err(Selection::DISABLED);
        }
        self.voice_attachment(recording)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognize_voice_recordings() {
        assert_eq!(
            label("voice-123abc456def-61950ms.wav").as_deref(),
            Some("Voice message · 01:02")
        );
        for bad in [
            "post.wav",
            "voice-123abc456def-600ms.wav.exe",
            "voice-note-600ms.wav",
            "voice-123abc456def-foo.wav",
        ] {
            assert!(label(bad).is_none());
        }
    }
    #[test]
    fn only_on_an_empty_idle_composer() {
        for n in 0..16 {
            assert_eq!(
                offer(
                    if n & 1 != 0 { " " } else { "" },
                    n & 2 != 0,
                    n & 4 != 0,
                    n & 8 != 0
                ),
                n == 0
            );
        }
    }
    #[test]
    fn decimal_file_limit_server_restrictions_and_minimum() {
        assert!(!within_limit(0));
        assert!(within_limit(1));
        assert!(within_limit(99_999_999));
        assert!(!within_limit(100_000_000));
        assert!(!within_limit(104_857_600));
        assert!(!should_stop(94_999_999, u64::MAX));
        assert!(should_stop(95_000_000, u64::MAX));
        assert!(should_stop(100_000_000, u64::MAX));
        assert!(should_stop(1000, 1000));
        assert_eq!(validate(1, Duration::from_millis(349), 1), Err(SHORT));
        assert_eq!(validate(0, MIN, 1), Err(LARGE));
        assert_eq!(validate(1000, MIN, 999), Err(Selection::LARGE));
        assert_eq!(validate(1000, MIN, 1000), Ok(()));
        assert_eq!(validate(1000, Duration::from_hours(48), 1000), Ok(()));
    }
}
