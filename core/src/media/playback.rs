//! Fetch only on explicit playback. Use an anonymous seekable file, so a
//! decoder needs neither credentials nor a user-controlled file name.
use super::{Attachment, Result, Session, safe_id};
use crate::transfer::{self, Control};
use std::{
    fs::File,
    io::{self, Read, Seek},
    time::Duration,
};

const MAX: u64 = 512 * 1024 * 1024;
const INVALID: &str = "Unable to load media. Check your connection and file access.";
const LARGE: &str = "Files over 512 MB need to be saved before playback.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Video,
}

impl Attachment {
    #[must_use]
    pub fn playable(&self) -> Option<Kind> {
        if !safe_id(&self.id) {
            return None;
        }
        let (_, ext) = self.name.rsplit_once('.')?;
        match ext.to_ascii_lowercase().as_str() {
            "mp3" | "mp2" | "flac" | "wav" | "ogg" | "oga" | "m4a" | "aac" | "opus" | "aiff"
            | "aif" | "weba" | "wma" => Some(Kind::Audio),
            "m4v" | "mp4" | "webm" | "mov" | "avi" | "mkv" | "mpeg" | "mpg" | "ogv" | "3gp"
            | "wmv" => Some(Kind::Video),
            _ => None,
        }
    }
}

fn spool(data: impl Read, total: Option<u64>, control: &Control, limit: u64) -> Result<File> {
    if total.is_some_and(|n| n > limit) {
        return Err(LARGE);
    }
    let mut file = tempfile::tempfile().map_err(|_| "No temporary storage for playback.")?;
    let mut measured = control.reader(data.take(limit + 1), total, 0, 1);
    let copied = io::copy(&mut measured, &mut file).map_err(|_| {
        if control.cancelled() {
            transfer::CANCELLED
        } else {
            INVALID
        }
    })?;
    if copied > limit {
        return Err(LARGE);
    }
    if copied == 0 || total.is_some_and(|n| n != copied) {
        return Err(INVALID);
    }
    file.rewind().map_err(|_| INVALID)?;
    control.check()?;
    Ok(file)
}

impl Session {
    pub(crate) fn playback(&self, id: &str, control: &Control) -> Result<File> {
        control.check()?;
        if !safe_id(id) {
            return Err(INVALID);
        }
        let response = self
            .get(&format!("files/{id}"))
            .timeout(Duration::from_secs(300))
            .send()
            .and_then(|reply| reply.error_for_status().map_err(|_| "Request failed"))
            .map_err(|_| INVALID)?;
        let total = response.content_length();
        spool(response, total, control, MAX)
    }
}

#[must_use]
pub fn elapsed(seconds: u64) -> String {
    let (minutes, sec) = (seconds / 60, seconds % 60);
    if minutes < 60 {
        format!("{minutes:02}:{sec:02}")
    } else {
        format!("{}:{:02}:{sec:02}", minutes / 60, minutes % 60)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, Exchange};
    use serde_json::json;
    #[test]
    fn recognize_media_after_access_checks() -> fixture::Test {
        for (name, kind) in [
            ("VOICE.WaV", Some(Kind::Audio)),
            ("movie.clip.MP4", Some(Kind::Video)),
            ("m4a.exe", None),
            ("no-ext", None),
        ] {
            let mut file =
                Attachment::from_result(&json!({"id":"abc","name":name})).ok_or("file")?;
            assert_eq!(file.playable(), kind);
            file.id.clear();
            assert!(file.playable().is_none());
        }
        assert_eq!(elapsed(0), "00:00");
        assert_eq!(elapsed(61), "01:01");
        assert_eq!(elapsed(3600), "1:00:00");
        assert_eq!(elapsed(90061), "25:01:01");
        Ok(())
    }
    #[test]
    fn reject_empty_truncated_oversize_and_cancelled() {
        let control = Control::default();
        for (n, total, reason) in [
            (0, None, INVALID),
            (1, Some(3), INVALID),
            (2, Some(5), LARGE),
            (5, None, LARGE),
        ] {
            assert_eq!(
                spool(&b"audio"[..n], total, &control, 4).err(),
                Some(reason)
            );
        }
        assert!(control.cancel());
        assert_eq!(
            spool(b"audio".as_slice(), None, &control, 5).err(),
            Some(transfer::CANCELLED)
        );
    }
    #[test]
    fn media_is_an_authenticated_seekable_copy() -> fixture::Test {
        fixture::run(
            vec![
                Exchange::new("GET", "files/revoked", json!({})).status(403),
                Exchange::new("GET", "files/valid", json!("samples")),
            ],
            |s| {
                let control = Control::default();
                assert!(s.playback("../unsafe", &control).is_err());
                assert!(s.playback("revoked", &control).is_err());
                let mut file = s.playback("valid", &control)?;
                assert_eq!(file.stream_position()?, 0);
                let mut bytes = String::new();
                file.read_to_string(&mut bytes)?;
                assert_eq!(bytes, r#""samples""#);
                assert!(control.cancel());
                assert!(s.playback("valid", &control).is_err());
                Ok(())
            },
        )
    }
}
