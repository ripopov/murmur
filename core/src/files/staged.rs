//! Clipboard captures and voice messages are encrypted outside the frequently saved workspace.
//! Each capture has its own secret, carried only inside the encrypted draft or
//! pending post. Never serialize a capture to a server, log it or expose a path.
mod stream;
use crate::Result;
use chacha20poly1305::{
    AeadCore, KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, OsRng},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::Path,
    time::{Duration, SystemTime},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

pub(super) const MAX_BYTES: usize = 32 * 1024 * 1024;
const INVALID: &str = "The pasted file is unavailable. Paste it again.";
const SAVE: &str = "Could not store the pasted file securely";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Blob {
    pub id: String,
    key: [u8; 32],
    pub size: u64,
    #[serde(default)]
    streamed: bool,
}

fn filename(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

impl Blob {
    pub fn write(dir: &Path, data: &[u8]) -> Result<Self> {
        if data.is_empty() || data.len() > MAX_BYTES {
            return Err("Clipboard attachment must be at most 32 MiB");
        }
        let id = Uuid::new_v4().simple().to_string();
        let key = XChaCha20Poly1305::generate_key(&mut OsRng);
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let ciphertext = XChaCha20Poly1305::new(&key)
            .encrypt(&nonce, data)
            .map_err(|_| SAVE)?;
        fs::create_dir_all(dir).map_err(|_| SAVE)?;
        let mut file = NamedTempFile::new_in(dir).map_err(|_| SAVE)?;
        file.write_all(&nonce)
            .and_then(|()| file.write_all(&ciphertext))
            .and_then(|()| file.as_file().sync_all())
            .map_err(|_| SAVE)?;
        file.persist_noclobber(dir.join(&id)).map_err(|_| SAVE)?;
        Ok(Self {
            id,
            key: key.into(),
            size: data.len() as u64,
            streamed: false,
        })
    }
    pub fn read(&self, dir: &Path) -> Result<Vec<u8>> {
        if self.streamed || !filename(&self.id) || self.size > MAX_BYTES as u64 {
            return Err(INVALID);
        }
        let mut buf = Vec::new();
        fs::File::open(dir.join(&self.id))
            .map_err(|_| INVALID)?
            .take(self.size + 41)
            .read_to_end(&mut buf)
            .map_err(|_| INVALID)?;
        if buf.len() as u64 != self.size + 40 {
            return Err(INVALID);
        }
        let (nonce, data) = buf.split_at(24);
        XChaCha20Poly1305::new(&self.key.into())
            .decrypt(XNonce::from_slice(nonce), data)
            .map_err(|_| INVALID)
    }
}

/// Keep old files until the corresponding new account snapshot is durable.
/// A crash between staging and saving may leave ciphertext without a key.
/// A grace period avoids collecting work that's just being handed off.
#[derive(Default)]
pub struct Manifest {
    ids: HashSet<String>,
}
impl Manifest {
    pub fn loaded(&mut self, workspace: &Path, ids: HashSet<String>) {
        self.ids = ids;
        self.expire(&workspace.with_extension("files"), SystemTime::now());
    }
    pub fn saved(&mut self, workspace: &Path, ids: HashSet<String>) {
        for id in self.ids.difference(&ids).filter(|id| filename(id)) {
            let _ = fs::remove_file(workspace.with_extension("files").join(id));
        }
        self.ids = ids;
    }
    fn expire(&self, dir: &Path, now: SystemTime) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for item in entries.flatten() {
            if let Some(id) = item.file_name().to_str()
                && filename(id)
                && !self.ids.contains(id)
                && item.file_type().is_ok_and(|t| t.is_file())
                && let Ok(modified) = item.metadata().and_then(|m| m.modified())
                && now
                    .duration_since(modified)
                    .is_ok_and(|d| d >= Duration::from_hours(24))
            {
                let _ = fs::remove_file(item.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypted_captures_are_account_bound_and_cleaned_after_durable_handoff()
    -> crate::fixture::Test {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("account");
        let store = path.with_extension("files");
        let body = b"Test private screenshot. Neither filenames nor bytes are public.";
        let blob = Blob::write(&store, body)?;
        let other = Blob::write(&store, body)?;
        let file = store.join(&blob.id);
        assert!(blob.read(&dir.path().join("other.files")).is_err());
        let mut bytes = fs::read(&file)?;
        assert!(!bytes.windows(body.len()).any(|part| part == body));
        assert_eq!(blob.read(&store)?, body);
        assert_ne!(bytes, fs::read(store.join(&other.id))?);
        bytes[30] ^= 1;
        fs::write(&file, &bytes)?;
        assert!(blob.read(&store).is_err());
        fs::write(&file, &bytes[..16])?;
        assert!(blob.read(&store).is_err());
        let invalid = Blob {
            id: "../account".into(),
            ..blob
        };
        assert!(invalid.read(&store).is_err());
        assert!(Blob::write(&store, &[]).is_err());
        let mut manifest = Manifest::default();
        manifest.loaded(&path, HashSet::from([blob.id]));
        fs::write(store.join("notes"), body)?;
        assert!(store.join(&other.id).exists());
        manifest.expire(&store, SystemTime::now() + Duration::from_hours(48));
        assert!(!store.join(&other.id).exists() && file.exists());
        manifest.saved(&path, HashSet::new());
        assert!(!file.exists() && store.join("notes").exists());
        Ok(())
    }
}
