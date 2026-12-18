use super::{Availability, Control, FILE, GONE, Result};
use file_id::{FileId, get_file_id};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Bind the journal to an ordinary file and its original directory. External
/// replacement by a symlink or an unrelated file must not grant ownership.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Identity {
    file: FileId,
    directory: FileId,
    created: Option<SystemTime>,
}

impl Identity {
    pub fn capture(path: &Path) -> Result<Self> {
        let metadata = path.symlink_metadata().map_err(|_| FILE)?;
        if !metadata.file_type().is_file() {
            return Err(FILE);
        }
        Ok(Self {
            file: get_file_id(path).map_err(|_| FILE)?,
            directory: get_file_id(path.parent().ok_or(FILE)?).map_err(|_| FILE)?,
            created: metadata.created().ok(),
        })
    }
    pub fn inspect(&self, path: &Path, size: u64) -> (Availability, u64) {
        let Ok(meta) = path.symlink_metadata() else {
            return (Availability::Missing, 0);
        };
        if !meta.file_type().is_file()
            || get_file_id(path).ok() != Some(self.file)
            || path.parent().and_then(|p| get_file_id(p).ok()) != Some(self.directory)
            || meta.created().ok() != self.created
        {
            return (Availability::Changed, 0);
        }
        let bytes = meta.len();
        (
            if bytes == size {
                Availability::Ready
            } else {
                Availability::Changed
            },
            bytes,
        )
    }
    pub fn matches(&self, path: &Path) -> bool {
        let Ok(other) = Self::capture(path) else {
            return false;
        };
        other.file == self.file
            && other.directory == self.directory
            && other.created == self.created
    }
    pub fn verify(&self, path: &Path, size: u64, sha: &[u8; 32], control: &Control) -> Result<()> {
        if self.inspect(path, size).0 != Availability::Ready {
            return Err(GONE);
        }
        let file = File::open(path).map_err(|_| GONE)?;
        let mut digest = Sha256::new();
        let mut buffer = vec![0; 64 * 1024];
        let mut reader = file.take(size.saturating_add(1));
        loop {
            control.check()?;
            let n = reader.read(&mut buffer).map_err(|_| GONE)?;
            if n == 0 {
                break;
            }
            digest.update(&buffer[..n]);
        }
        if &<[u8; 32]>::from(digest.finalize()) != sha
            || self.inspect(path, size).0 != Availability::Ready
        {
            return Err(GONE);
        }
        Ok(())
    }
}

pub(super) fn write(
    mut input: impl Read,
    output: &mut File,
    expected: Option<u64>,
    control: &Control,
) -> Result<(u64, [u8; 32])> {
    let mut buffer = vec![0; 64 * 1024];
    let mut sha = Sha256::new();
    let mut size = 0u64;
    loop {
        control.check()?;
        let n = input.read(&mut buffer).map_err(|_| {
            if control.cancelled() {
                crate::transfer::CANCELLED
            } else {
                FILE
            }
        })?;
        if n == 0 {
            break;
        }
        size = size.checked_add(n as u64).ok_or(FILE)?;
        if expected.is_some_and(|max| size > max) {
            return Err(FILE);
        }
        output.write_all(&buffer[..n]).map_err(|_| FILE)?;
        sha.update(&buffer[..n]);
    }
    if expected.is_some_and(|max| size != max) {
        return Err(FILE);
    }
    output.sync_all().map_err(|_| FILE)?;
    Ok((size, sha.finalize().into()))
}

pub(super) fn unique(
    folder: &Path,
    original: &str,
    busy: impl Fn(&Path) -> bool,
) -> Result<PathBuf> {
    let name = crate::files::safe_name(original);
    let (stem, suffix) = name
        .rsplit_once('.')
        .filter(|(_, ext)| ext.len() <= 24)
        .map_or_else(
            || (name.as_str(), String::new()),
            |(stem, ext)| (stem, format!(".{ext}")),
        );
    let stem = &stem[..stem.floor_char_boundary(204)];
    for n in 0..10_000 {
        let path = folder.join(if n == 0 {
            format!("{stem}{suffix}")
        } else {
            format!("{stem} ({n}){suffix}")
        });
        if !busy(&path)
            && fs::symlink_metadata(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Ok(path);
        }
    }
    Err(FILE)
}
