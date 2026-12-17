//! Single-use IPC. Neither filenames nor file contents are passed on the
//! command line. The parent never reads an unbounded stream from a decoder.
use super::{
    Failure, INPUT_LIMIT, Kind, MAX_IMAGE, MAX_PAGES, MAX_PIXELS, Page, Request, Result, decode,
};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

pub const SWITCH: &str = "--murmur-document-worker";
const MEMORY: u64 = 1024 * 1024 * 1024;
const MAX_HEADER: usize = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(18);
const STEP: Duration = Duration::from_millis(45);

#[cfg(target_os = "linux")]
fn limits() -> io::Result<()> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    for (resource, bound) in [
        (Resource::Core, 0),
        (Resource::As, MEMORY),
        (Resource::Cpu, TIMEOUT.as_secs()),
    ] {
        let prior = getrlimit(resource);
        let limit = Some(bound.min(prior.current.unwrap_or(bound)));
        setrlimit(
            resource,
            Rlimit {
                current: limit,
                maximum: limit,
            },
        )?;
    }
    Ok(())
}

fn read_request(mut reader: impl BufRead) -> Result<Page> {
    let mut header = Vec::new();
    reader
        .by_ref()
        .take(129)
        .read_until(b'\n', &mut header)
        .map_err(|_| Failure::Invalid)?;
    if header.len() > 128 || !header.ends_with(b"\n") {
        return Err(Failure::Invalid);
    }
    let request = serde_json::from_slice::<Request>(&header).map_err(|_| Failure::Invalid)?;
    let mut body = Vec::new();
    reader
        .take(INPUT_LIMIT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| Failure::Invalid)?;
    decode(request, body)
}

fn respond(output: Result<Page>, mut writer: impl Write) -> io::Result<()> {
    let header = serde_json::to_vec(&output)?;
    if header.len() > MAX_HEADER {
        serde_json::to_writer(&mut writer, &Result::<Page>::Err(Failure::Limit))?;
        return writer.write_all(b"\n");
    }
    writer.write_all(&header)?;
    writer.write_all(b"\n")?;
    if let Ok(page) = output {
        writer.write_all(&page.png)?;
    }
    writer.flush()
}

/// Run only in a freshly started renderer, before any application initialization.
///
/// # Errors
/// Unable to set process limits or send the result to the desktop.
pub fn worker() -> io::Result<()> {
    #[cfg(target_os = "linux")]
    limits()?;
    respond(read_request(io::stdin().lock()), io::stdout().lock())
}

fn output(mut reader: impl BufRead, index: usize) -> Result<Page> {
    let mut line = Vec::new();
    reader
        .by_ref()
        .take(MAX_HEADER as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| Failure::Unavailable)?;
    if !line.ends_with(b"\n") {
        return Err(Failure::Unavailable);
    }
    let mut page =
        serde_json::from_slice::<Result<Page>>(&line).map_err(|_| Failure::Unavailable)??;
    if index != page.index || index >= page.total || page.total > MAX_PAGES {
        return Err(Failure::Range);
    }
    reader
        .take(MAX_IMAGE as u64 + 1)
        .read_to_end(&mut page.png)
        .map_err(|_| Failure::Unavailable)?;
    if !page.png.is_empty() || page.width != 0 || page.height != 0 {
        let width = u32::from(page.width);
        let height = u32::from(page.height);
        if width == 0
            || height == 0
            || usize::from(page.width) * usize::from(page.height) > MAX_PIXELS
            || page.png.len() > MAX_IMAGE
            || image::ImageReader::with_format(io::Cursor::new(&page.png), image::ImageFormat::Png)
                .into_dimensions()
                .ok()
                != Some((width, height))
        {
            return Err(Failure::Invalid);
        }
    }
    Ok(page)
}
fn wait(child: &mut Child, canceled: &AtomicBool) -> Result<()> {
    let start = Instant::now();
    loop {
        if canceled.load(Ordering::Acquire) {
            return Err(Failure::Canceled);
        }
        if start.elapsed() > TIMEOUT {
            return Err(Failure::Timeout);
        }
        if let Some(status) = child.wait_timeout(STEP).map_err(|_| Failure::Unavailable)? {
            return if status.success() {
                Ok(())
            } else {
                Err(Failure::Unavailable)
            };
        }
    }
}
/// Render one section of an already authenticated attachment on a background
/// thread. The memory limit is active before the first byte reaches the parser.
///
/// # Errors
/// The page is inaccessible, parsing failed, or the job timed out or was canceled.
pub fn render(
    executable: &Path,
    kind: Kind,
    index: usize,
    bytes: &[u8],
    canceled: &AtomicBool,
) -> Result<Page> {
    if canceled.load(Ordering::Acquire) {
        return Err(Failure::Canceled);
    }
    if bytes.len() > INPUT_LIMIT {
        return Err(Failure::Limit);
    }
    let mut command = Command::new(executable);
    command
        .env_clear()
        .arg(SWITCH)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    #[cfg(target_os = "windows")]
    let (mut child, _guard) = job_limits::Limits::new()
        .process_memory(MEMORY)
        .spawn(&mut command)
        .map_err(|_| Failure::Unavailable)?;
    #[cfg(not(target_os = "windows"))]
    let mut child = command.spawn().map_err(|_| Failure::Unavailable)?;
    let input = child.stdin.take();
    let result = child.stdout.take();
    thread::scope(|scope| {
        let io = scope.spawn(move || {
            let mut pipe = input.ok_or(Failure::Unavailable)?;
            serde_json::to_writer(&mut pipe, &Request { kind, index })
                .map_err(|_| Failure::Unavailable)?;
            pipe.write_all(b"\n")
                .and_then(|()| pipe.write_all(bytes))
                .map_err(|_| Failure::Unavailable)?;
            drop(pipe);
            output(BufReader::new(result.ok_or(Failure::Unavailable)?), index)
        });
        let status = wait(&mut child, canceled);
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let page = io.join().map_err(|_| Failure::Unavailable)?;
        status.and(page)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    #[test]
    fn rejects_spurious_images_and_late_or_partial_replies() -> Result<()> {
        let mut valid = Vec::new();
        let mut page = Page::new(Format::Text, 0, 1)?;
        page.push("one\nline");
        respond(Ok(page), &mut valid).map_err(|_| Failure::Invalid)?;
        assert_eq!(output(&*valid, 0)?.text, "one\nline");
        assert!(matches!(output(&*valid, 1), Err(Failure::Range)));
        assert!(matches!(
            output(&valid[..valid.len() - 1], 0),
            Err(Failure::Unavailable)
        ));
        valid.extend(b"extra");
        assert!(matches!(output(&*valid, 0), Err(Failure::Invalid)));
        let mut page = Page::new(Format::Pdf, 0, 1)?;
        page.image(20, 20, b"not png".to_vec())?;
        let mut broken = Vec::new();
        respond(Ok(page), &mut broken).map_err(|_| Failure::Invalid)?;
        assert!(matches!(output(&*broken, 0), Err(Failure::Invalid)));
        Ok(())
    }

    #[test]
    fn rejects_invalid_and_oversized_headers() {
        for input in [vec![b'a'; 130], b"bad\nexample".to_vec(), b"{}".to_vec()] {
            assert!(matches!(read_request(&*input), Err(Failure::Invalid)));
        }
        let oversized = vec![b'a'; MAX_HEADER + 1];
        assert!(matches!(output(&*oversized, 0), Err(Failure::Unavailable)));
    }
}
