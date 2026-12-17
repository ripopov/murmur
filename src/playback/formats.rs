//! Use installed codecs to encode synthetic examples before handing each
//! anonymous file to exactly the same worker as the desktop.
use super::{Kind, UpdateView, run};
use std::{
    fs::File,
    io::{self, Seek},
    process::Command,
    sync::mpsc,
    time::{Duration, Instant},
};

type Test<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn clip(kind: Kind, ext: &str) -> Test<File> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(format!("sample.{ext}"));
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args([
        "-nostdin",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=523",
    ]);
    if kind == Kind::Video {
        ffmpeg.args(["-f", "lavfi", "-i", "testsrc2=size=128x72:rate=25"]);
    }
    let status = ffmpeg
        .args(["-t", "0.6", "-threads", "1"])
        .arg(&path)
        .status()?;
    assert!(status.success(), "Could not generate {ext}");
    let mut file = tempfile::tempfile()?;
    io::copy(&mut File::open(path)?, &mut file)?;
    file.rewind()?;
    Ok(file)
}

fn check(kind: Kind, ext: &str) -> Test<()> {
    let file = clip(kind, ext)?;
    let (control, commands) = mpsc::channel();
    let (tx, rx) = async_channel::bounded(2);
    let worker = std::thread::spawn(move || run(kind, file, &commands, &tx));
    let now = Instant::now();
    let mut frames = 0;
    let mut complete = false;
    while now.elapsed() < Duration::from_secs(8) {
        match rx.try_recv() {
            Ok(UpdateView::Tick(p)) if p.ended => {
                complete = true;
                break;
            }
            Ok(UpdateView::Tick(_)) => {}
            Ok(UpdateView::Frame(image)) => {
                assert!(
                    image
                        .as_bytes(0)
                        .is_some_and(|bytes| bytes.windows(2).any(|p| p[0] != p[1]))
                );
                frames += 1;
            }
            Ok(UpdateView::Warning(e) | UpdateView::Error(e)) => return Err(e.into()),
            Err(async_channel::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(8)),
            Err(async_channel::TryRecvError::Closed) => break,
        }
    }
    drop(control);
    drop(rx);
    worker.join().map_err(|_| "Worker panic")??;
    assert!(complete, "{ext} failed to complete");
    assert_eq!(frames > 1, kind == Kind::Video, "Frame check for {ext}");
    Ok(())
}

#[test]
#[ignore = "Requires FFmpeg and scripts/isolated-test"]
fn isolated_media_formats() -> Test<()> {
    assert_eq!(
        std::env::var("MURMUR_TEST_KEYRING").as_deref(),
        Ok("isolated")
    );
    let path = std::env::var_os("ALSA_CONFIG_PATH").ok_or("missing ALSA config")?;
    assert!(std::fs::read_to_string(path)?.contains("type null"));
    for (kind, formats) in [
        (
            Kind::Audio,
            &["mp3", "m4a", "aac", "flac", "ogg", "wav", "wma", "opus"][..],
        ),
        (
            Kind::Video,
            &["mp4", "avi", "mkv", "mov", "mpg", "webm", "wmv"][..],
        ),
    ] {
        for ext in formats {
            check(kind, ext).map_err(|err| format!("{ext} failed. {err}"))?;
        }
    }
    Ok(())
}
