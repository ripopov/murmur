//! Only the already-authorized handle crosses the process boundary. Neither
//! `FFmpeg` process gets a URL, a pathname from the server or permission to
//! follow playlists, remote protocols or local file references.
use super::{INVALID, Result};
use ffmpeg_sidecar::{command::FfmpegCommand, paths::ffmpeg_path};
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek},
    path::PathBuf,
    process::{Child, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

const MISSING: &str = "Install FFmpeg and ffprobe 6.1 or later for this format, or use Save as.";
const LIMIT: &str = "This video exceeds the inline playback limit. Use Save as.";
const GUARDS: [&str; 14] = [
    "-v",
    "quiet",
    "-max_alloc",
    "67108864",
    "-max_streams",
    "12",
    "-probesize",
    "8388608",
    "-analyzeduration",
    "5000000",
    "-protocol_whitelist",
    "fd",
    "-format_whitelist",
    "mov,matroska,webm,ogg,avi,mpeg,mp3,flac,wav,aiff,asf,aac",
];
pub(super) const FPS: u32 = 24;
pub(super) const WIDTH: u32 = 768;
pub(super) const HEIGHT: u32 = 432;
pub(super) struct Process(pub Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(super) struct Probe {
    binary: PathBuf,
    pub duration: Option<Duration>,
    pub audio: bool,
    pub video: bool,
}

fn inspect(bytes: &[u8], binary: PathBuf) -> Result<Probe> {
    let meta: Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let streams = meta["streams"].as_array().ok_or(INVALID)?;
    let mut video = false;
    let mut audio = false;
    for stream in streams {
        if stream["codec_type"] == "audio" {
            audio = true;
        }
        if stream["codec_type"] == "video" && stream["disposition"]["attached_pic"] != 1 {
            let w = stream["width"].as_u64().ok_or(INVALID)?;
            let h = stream["height"].as_u64().ok_or(INVALID)?;
            if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > 16_777_216 {
                return Err(LIMIT);
            }
            video = true;
        }
    }
    if !video && !audio {
        return Err(INVALID);
    }
    let duration = meta["format"]["duration"]
        .as_str()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| *v > 0.)
        .and_then(|time| Duration::try_from_secs_f64(time).ok());
    Ok(Probe {
        binary,
        duration,
        audio,
        video,
    })
}

impl Probe {
    pub fn read(file: &mut File) -> Result<Self> {
        let binary = which::which(ffmpeg_path()).map_err(|_| MISSING)?;
        let probe = binary.with_file_name(if cfg!(windows) {
            "ffprobe.exe"
        } else {
            "ffprobe"
        });
        file.rewind().map_err(|_| INVALID)?;
        let mut command = FfmpegCommand::new_with_path(probe);
        command
            .args(GUARDS)
            .args([
                "-show_entries",
                "stream=codec_type,width,height:stream_disposition=attached_pic:format=duration",
                "-of",
                "json",
            ])
            .input("fd:");
        let mut proc = Process(
            command
                .as_inner_mut()
                .stdin(file.try_clone().map_err(|_| INVALID)?)
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| MISSING)?,
        );
        if !proc
            .0
            .wait_timeout(Duration::from_secs(5))
            .map_err(|_| INVALID)?
            .is_some_and(|s| s.success())
        {
            return Err(INVALID);
        }
        let mut bytes = Vec::new();
        proc.0
            .stdout
            .take()
            .ok_or(INVALID)?
            .take(16384)
            .read_to_end(&mut bytes)
            .map_err(|_| INVALID)?;
        inspect(&bytes, binary)
    }
    pub fn decode(&self, file: &mut File, offset: Duration, still: bool) -> Result<Process> {
        file.rewind().map_err(|_| INVALID)?;
        let mut command = FfmpegCommand::new_with_path(&self.binary);
        command.hide_banner().args(GUARDS).args([
            "-nostdin",
            "-threads",
            "2",
            "-filter_threads",
            "1",
        ]);
        if !offset.is_zero() {
            command.seek(format!("{:.6}", offset.as_secs_f64()));
        }
        command.input("fd:");
        if self.video {
            let filter = format!(
                "fps={FPS}:start_time=0,scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=decrease,pad={WIDTH}:{HEIGHT}:(ow-iw)/2:(oh-ih)/2,setsar=1"
            );
            command
                .map("0:V:0")
                .args(["-vf", &filter])
                .pix_fmt("bgra")
                .format("rawvideo")
                .args(["-threads", "1"]);
            if still {
                command.frames(1);
            }
            command.output("pipe:1");
        }
        if self.audio && !still {
            command
                .map("0:a:0")
                .args([
                    "-af",
                    "aresample=async=1:first_pts=0",
                    "-ac",
                    "2",
                    "-ar",
                    "48000",
                ])
                .format("f32le")
                .output("pipe:2");
        }
        // FfmpegChild requires a piped stdin. The native builder accepts an
        // inherited seekable file, essential for MP4s with the index at EOF.
        command
            .as_inner_mut()
            .stdin(file.try_clone().map_err(|_| INVALID)?)
            .spawn()
            .map(Process)
            .map_err(|_| MISSING)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_rejects_empty_and_oversized_tracks() -> Result<()> {
        let parse = |bytes: &[u8]| inspect(bytes, PathBuf::new());
        assert!(parse(b"invalid").is_err());
        assert!(parse(br#"{"streams":[]}"#).is_err());
        assert!(matches!(
            parse(br#"{"streams":[{"codec_type":"video","width":9000,"height":1200}]}"#),
            Err(LIMIT)
        ));
        let audio=parse(br#"{"streams":[{"codec_type":"audio"},{"codec_type":"video","disposition":{"attached_pic":1}}],"format":{"duration":"NaN"}}"#)?;
        assert!(audio.audio && !audio.video && audio.duration.is_none());
        Ok(())
    }
}
