//! Device-local sounds. The picker and the delivery path use the same policy.
use super::Sound;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Quiet,
    Minimal,
    System,
    Silent,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Theme,
    Off,
    Inherit,
    File(PathBuf),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Builtin(Sound, Theme),
    System,
    File(PathBuf),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub source: Source,
    pub volume: u8,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Sounds {
    pub theme: Theme,
    pub volume: u8,
    pub modes: BTreeMap<Sound, Mode>,
}
impl Default for Sounds {
    fn default() -> Self {
        Self {
            theme: Theme::Quiet,
            volume: 45,
            modes: BTreeMap::new(),
        }
    }
}
impl Sounds {
    #[must_use]
    pub fn mode(&self, event: Sound) -> &Mode {
        self.modes.get(&event).unwrap_or(match event {
            Sound::Personal => &Mode::Inherit,
            Sound::Sent => &Mode::Off,
            _ => &Mode::Theme,
        })
    }
    #[must_use]
    pub fn cue(&self, event: Sound) -> Option<Cue> {
        let volume = self.volume.min(100);
        if volume == 0 {
            return None;
        }
        let source = match self.mode(event) {
            Mode::File(path) if path.is_absolute() => Source::File(path.clone()),
            Mode::Inherit if event == Sound::Personal => return self.cue(Sound::Mention),
            Mode::Off | Mode::File(_) => return None,
            Mode::Theme | Mode::Inherit => match self.theme {
                Theme::Silent => return None,
                Theme::System if event != Sound::Sent => Source::System,
                Theme::Minimal => Source::Builtin(event, Theme::Minimal),
                Theme::System | Theme::Quiet => Source::Builtin(event, Theme::Quiet),
            },
        };
        Some(Cue { source, volume })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overrides_follow_the_event_not_the_post() -> crate::fixture::Test {
        let mut settings = Sounds::default();
        assert_eq!(settings.cue(Sound::Message).ok_or("no tone")?.volume, 45);
        assert!(settings.cue(Sound::Sent).is_none());
        assert_eq!(settings.cue(Sound::Personal), settings.cue(Sound::Mention));
        settings.modes.insert(Sound::Mention, Mode::Off);
        assert!(settings.cue(Sound::Personal).is_none());
        settings.modes.insert(Sound::Personal, Mode::Theme);
        settings.theme = Theme::Minimal;
        assert_eq!(
            settings.cue(Sound::Personal).ok_or("no mention")?.source,
            Source::Builtin(Sound::Personal, Theme::Minimal)
        );
        settings.theme = Theme::System;
        assert_eq!(
            settings.cue(Sound::Favorite).ok_or("no alert")?.source,
            Source::System
        );
        settings.modes.insert(Sound::Sent, Mode::Theme);
        assert_eq!(
            settings.cue(Sound::Sent).ok_or("no sent tone")?.source,
            Source::Builtin(Sound::Sent, Theme::Quiet)
        );
        settings.theme = Theme::Silent;
        assert!(settings.cue(Sound::Message).is_none());
        settings
            .modes
            .insert(Sound::Message, Mode::File(PathBuf::new()));
        assert!(settings.cue(Sound::Message).is_none());
        let file = std::env::temp_dir().join("custom.wav");
        settings
            .modes
            .insert(Sound::Message, Mode::File(file.clone()));
        settings.volume = 240;
        let saved: Sounds = serde_json::from_slice(&serde_json::to_vec(&settings)?)?;
        assert_eq!(
            saved.cue(Sound::Message),
            Some(Cue {
                source: Source::File(file),
                volume: 100
            })
        );
        settings.volume = 0;
        assert!(settings.cue(Sound::Message).is_none());
        Ok(())
    }
}
