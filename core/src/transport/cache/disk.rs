//! Encrypted entries are separate from drafts. Bind both the account and
//! the request hash to the ciphertext so renaming a file never substitutes it.
use super::{CachePolicy, Entry, MAX_BODY};
use chacha20poly1305::{
    AeadCore, XChaCha20Poly1305, XNonce,
    aead::{Aead, OsRng, Payload},
};
use lru::LruCache;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use tempfile::NamedTempFile;

const DISK_BUDGET: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;
const MAX_POLICY: usize = 32 * 1024;
const MAX_FILE: u64 = MAX_BODY + MAX_POLICY as u64 + 64;

pub(super) struct Disk {
    folder: PathBuf,
    cipher: XChaCha20Poly1305,
    entries: LruCache<String, u64>,
    pub generation: u64,
}

fn records(folder: &Path) -> Vec<(SystemTime, String, u64)> {
    let mut list = Vec::new();
    if let Ok(files) = fs::read_dir(folder) {
        for file in files.flatten() {
            let Ok(key) = file.file_name().into_string() else {
                continue;
            };
            if key.len() != 64 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            if let Ok(meta) = file.metadata()
                && meta.is_file()
            {
                list.push((
                    meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    key,
                    meta.len(),
                ));
            }
        }
    }
    list
}

pub(super) fn purge(folder: &Path) {
    for (_, key, _) in records(folder) {
        let _ = fs::remove_file(folder.join(key));
    }
}

impl Disk {
    pub fn new(folder: PathBuf, cipher: XChaCha20Poly1305) -> Option<Self> {
        fs::create_dir_all(&folder).ok()?;
        if !fs::symlink_metadata(&folder).ok()?.is_dir() {
            return None;
        }
        let mut disk = Self {
            folder,
            cipher,
            entries: LruCache::unbounded(),
            generation: 0,
        };
        let mut prior = records(&disk.folder);
        prior.sort_unstable();
        for (date, key, size) in prior {
            if size > MAX_FILE
                || !date
                    .elapsed()
                    .is_ok_and(|age| age <= Duration::from_hours(24))
            {
                let _ = fs::remove_file(disk.folder.join(key));
            } else {
                disk.entries.put(key, size);
            }
        }
        disk.prune();
        Some(disk)
    }

    fn prune(&mut self) {
        let mut used = self.entries.iter().map(|(_, n)| n).sum::<u64>();
        while used > DISK_BUDGET || self.entries.len() > MAX_ENTRIES {
            let Some((key, size)) = self.entries.pop_lru() else {
                break;
            };
            let _ = fs::remove_file(self.folder.join(key));
            used -= size;
        }
    }

    pub fn discard(&mut self, key: &str) {
        if self.entries.pop(key).is_some() {
            let _ = fs::remove_file(self.folder.join(key));
        }
    }

    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        while let Some((key, _)) = self.entries.pop_lru() {
            let _ = fs::remove_file(self.folder.join(key));
        }
    }

    pub fn get(&mut self, key: &str) -> Option<Entry> {
        let size = *self.entries.get(key)?;
        let mut file = Vec::new();
        fs::File::open(self.folder.join(key))
            .ok()?
            .take(MAX_FILE + 1)
            .read_to_end(&mut file)
            .ok()?;
        if file.len() as u64 != size {
            return None;
        }
        let (nonce, data) = file.split_at_checked(24)?;
        let mut raw = self
            .cipher
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: data,
                    aad: key.as_bytes(),
                },
            )
            .ok()?;
        let prefix = raw.iter().take(MAX_POLICY + 1).position(|v| *v == 0)?;
        let policy = serde_json::from_slice(&raw[..prefix]).ok()?;
        raw.drain(..=prefix);
        (!raw.is_empty() && raw.len() as u64 <= MAX_BODY).then_some(Entry { policy, bytes: raw })
    }

    pub fn put(&mut self, key: &str, policy: &CachePolicy, data: &[u8]) -> Option<()> {
        let mut raw = serde_json::to_vec(policy).ok()?;
        if raw.len() > MAX_POLICY || data.is_empty() || data.len() as u64 > MAX_BODY {
            return None;
        }
        raw.push(0);
        raw.extend_from_slice(data);
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let sealed = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: &raw,
                    aad: key.as_bytes(),
                },
            )
            .ok()?;
        let mut file = NamedTempFile::new_in(&self.folder).ok()?;
        file.write_all(&nonce).ok()?;
        file.write_all(&sealed).ok()?;
        file.persist(self.folder.join(key)).ok()?;
        self.entries
            .put(key.to_owned(), (nonce.len() + sealed.len()) as u64);
        self.prune();
        Some(())
    }
}
