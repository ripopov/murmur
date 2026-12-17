//! Hand new invocations to the running desktop window. The socket lives in a
//! private user directory. Authentication links never go into a queue on disk.
use async_channel::{Receiver, Sender};
#[cfg(unix)]
use std::os::unix::{
    fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
    net::{UnixListener, UnixStream},
};
use std::{
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    path::Path,
    thread,
    time::Duration,
};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

const LIMIT: usize = 8192;
const TIMEOUT: Option<Duration> = Some(Duration::from_secs(2));

pub enum Launch {
    Window(Receiver<String>),
    Delivered,
}

fn private_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(path)?;
    let entry = fs::symlink_metadata(path)?;
    if !entry.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(unix)]
    if entry.permissions().mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

pub fn launch(link: &str) -> io::Result<Launch> {
    let parent = dirs::runtime_dir()
        .or_else(dirs::data_local_dir)
        .ok_or(io::ErrorKind::NotFound)?;
    start(&parent.join("murmur-ipc"), link)
}

fn start(path: &Path, link: &str) -> io::Result<Launch> {
    if !valid(link) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    private_directory(path)?;
    let socket = path.join("app.sock");
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.join("app.lock"))?;
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => {
            forward(&socket, link).map_err(|_| io::ErrorKind::WouldBlock)?;
            return Ok(Launch::Delivered);
        }
        Err(TryLockError::Error(e)) => return Err(e),
        Ok(()) => {}
    }
    if let Ok(stale) = fs::symlink_metadata(&socket) {
        #[cfg(unix)]
        if !stale.file_type().is_socket() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        #[cfg(windows)]
        if stale.is_dir() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::remove_file(&socket)?;
    }
    let listener = UnixListener::bind(&socket)?;
    let (sender, inbox) = async_channel::bounded(32);
    if !link.is_empty() {
        sender
            .try_send(link.to_owned())
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
    }
    thread::Builder::new()
        .name("desktop-links".into())
        .spawn(move || {
            let _lock = file;
            for stream in listener.incoming().map_while(Result::ok) {
                let _ = deliver(stream, &sender);
                if sender.is_closed() {
                    break;
                }
            }
        })?;
    Ok(Launch::Window(inbox))
}

fn valid(link: &str) -> bool {
    link.is_empty()
        || (link.len() <= LIMIT
            && link.starts_with("mattermost://")
            && !link
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '\\'))
}

fn forward(path: &Path, link: &str) -> io::Result<()> {
    // The first window may have acquired its lock just before binding.
    let mut retries = 20;
    let mut stream = loop {
        match UnixStream::connect(path) {
            Ok(stream) => break stream,
            Err(e) if retries == 0 => return Err(e),
            Err(_) => {
                thread::sleep(Duration::from_millis(25));
                retries -= 1;
            }
        }
    };
    stream.set_write_timeout(TIMEOUT)?;
    stream.set_read_timeout(TIMEOUT)?;
    let count = u16::try_from(link.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    stream.write_all(&count.to_be_bytes())?;
    stream.write_all(link.as_bytes())?;
    let mut ack = [0];
    stream.read_exact(&mut ack)?;
    if ack != [1] {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn read(reader: &mut impl Read) -> io::Result<String> {
    let mut size = [0; 2];
    reader.read_exact(&mut size)?;
    let count = usize::from(u16::from_be_bytes(size));
    if count > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; count];
    reader.read_exact(&mut data)?;
    let link = String::from_utf8(data).map_err(|_| io::ErrorKind::InvalidData)?;
    if valid(&link) {
        Ok(link)
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn deliver(mut stream: UnixStream, sender: &Sender<String>) -> io::Result<()> {
    stream.set_read_timeout(TIMEOUT)?;
    stream.set_write_timeout(TIMEOUT)?;
    sender
        .try_send(read(&mut stream)?)
        .map_err(|_| io::ErrorKind::WouldBlock)?;
    stream.write_all(&[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framing_rejects_foreign_commands_and_truncation() {
        for input in [
            &b"\x00\x03bad"[..],
            b"\x00\x01\x80",
            b"\x00\x02x",
            b"\xff\xff",
        ] {
            assert!(read(&mut &input[..]).is_err());
        }
        for link in [
            "file:///tmp",
            "mattermost://host/\n",
            "mattermost://user\\room",
        ] {
            assert!(!valid(link));
        }
    }
    #[test]
    fn forward_and_activate_only_in_running_window() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("ipc");
        let initial = "mattermost://host/t/channels/design";
        let Launch::Window(inbox) = start(&path, initial)? else {
            panic!("no first window")
        };
        assert_eq!(inbox.try_recv().as_deref(), Ok(initial));
        let next = "mattermost://host/login/desktop?server_token=test";
        assert!(matches!(start(&path, next)?, Launch::Delivered));
        assert_eq!(inbox.try_recv().as_deref(), Ok(next));
        assert!(matches!(start(&path, "")?, Launch::Delivered));
        assert_eq!(inbox.try_recv().as_deref(), Ok(""));
        drop(inbox);
        let _ = UnixStream::connect(path.join("app.sock"));
        Ok(())
    }
}
