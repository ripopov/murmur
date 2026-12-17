//! Use `RustCrypto` STREAM for long recordings. Each 64 KiB chunk is
//! authenticated before it can enter the multipart upload. The final block
//! has its own end marker, including when its length is exactly one chunk.
use super::{Blob, filename};
use crate::{Result, voice};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305,
    aead::{
        OsRng,
        rand_core::RngCore,
        stream::{DecryptorBE32, EncryptorBE32},
    },
};
use std::{
    fs::{self, File},
    io::{self, Cursor, Read, Seek, Write},
    path::Path,
};
use tempfile::NamedTempFile;
use uuid::Uuid;

const BLOCK: u64 = 65_536;
const TAG: u64 = 16;
const PREFIX: u64 = 19;
const INVALID: &str = "The voice message is unavailable. Record it again.";

impl Blob {
    pub fn recording(dir: &Path, mut source: File, size: u64) -> Result<Self> {
        if !voice::within_limit(size) {
            return Err(voice::LARGE);
        }
        source.rewind().map_err(|_| voice::FAILED)?;
        let key = XChaCha20Poly1305::generate_key(&mut OsRng);
        let mut nonce = [0u8; 19];
        OsRng.fill_bytes(&mut nonce);
        let mut cipher = EncryptorBE32::<XChaCha20Poly1305>::new(&key, (&nonce).into());
        fs::create_dir_all(dir).map_err(|_| voice::FAILED)?;
        let mut temp = NamedTempFile::new_in(dir).map_err(|_| voice::FAILED)?;
        temp.write_all(&nonce).map_err(|_| voice::FAILED)?;
        let mut left = size;
        loop {
            let mut chunk = vec![0; usize::try_from(left.min(BLOCK)).map_err(|_| voice::FAILED)?];
            source.read_exact(&mut chunk).map_err(|_| voice::FAILED)?;
            left -= chunk.len() as u64;
            if left == 0 {
                cipher
                    .encrypt_last_in_place(&[], &mut chunk)
                    .map_err(|_| voice::FAILED)?;
                temp.write_all(&chunk).map_err(|_| voice::FAILED)?;
                break;
            }
            cipher
                .encrypt_next_in_place(&[], &mut chunk)
                .map_err(|_| voice::FAILED)?;
            temp.write_all(&chunk).map_err(|_| voice::FAILED)?;
        }
        let id = Uuid::new_v4().simple().to_string();
        temp.as_file().sync_all().map_err(|_| voice::FAILED)?;
        temp.persist_noclobber(dir.join(&id))
            .map_err(|_| voice::FAILED)?;
        Ok(Self {
            id,
            key: key.into(),
            size,
            streamed: true,
        })
    }
    pub fn reader(&self, dir: &Path) -> Result<Box<dyn Read + Send>> {
        if !self.streamed {
            return Ok(Box::new(Cursor::new(self.read(dir)?)));
        }
        if !filename(&self.id) || !voice::within_limit(self.size) {
            return Err(INVALID);
        }
        let mut file = File::open(dir.join(&self.id)).map_err(|_| INVALID)?;
        let expected = PREFIX + self.size + self.size.div_ceil(BLOCK) * TAG;
        if file.metadata().map_err(|_| INVALID)?.len() != expected {
            return Err(INVALID);
        }
        let mut nonce = [0u8; 19];
        file.read_exact(&mut nonce).map_err(|_| INVALID)?;
        let cipher = DecryptorBE32::<XChaCha20Poly1305>::new((&self.key).into(), (&nonce).into());
        Ok(Box::new(Reader {
            file,
            cipher: Some(cipher),
            left: self.size,
            clear: Cursor::default(),
        }))
    }
}
struct Reader {
    file: File,
    cipher: Option<DecryptorBE32<XChaCha20Poly1305>>,
    left: u64,
    clear: Cursor<Vec<u8>>,
}
impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 || buf.is_empty() {
            return Ok(0);
        }
        if self.clear.position() == self.clear.get_ref().len() as u64 {
            let amount = self.left.min(BLOCK);
            let mut chunk = vec![0; usize::try_from(amount + TAG).map_err(io::Error::other)?];
            self.file.read_exact(&mut chunk)?;
            let mut cipher = self
                .cipher
                .take()
                .ok_or_else(|| io::Error::other(INVALID))?;
            if self.left == amount {
                cipher
                    .decrypt_last_in_place(&[], &mut chunk)
                    .map_err(|_| io::Error::other(INVALID))?;
            } else {
                cipher
                    .decrypt_next_in_place(&[], &mut chunk)
                    .map_err(|_| io::Error::other(INVALID))?;
                self.cipher = Some(cipher);
            }
            self.clear = Cursor::new(chunk);
        }
        let n = self.clear.read(buf)?;
        self.left -= n as u64;
        Ok(n)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Test;
    #[test]
    fn encrypted_roundtrip_and_tamper_detection() -> Test {
        let dir = tempfile::tempdir()?;
        for size in [1, 65_536, 65_537, 135_001] {
            let mut file = tempfile::tempfile()?;
            let plain = vec![45u8; size];
            file.write_all(&plain)?;
            let blob = Blob::recording(dir.path(), file, size as u64)?;
            let saved: Blob = serde_json::from_slice(&serde_json::to_vec(&blob)?)?;
            let mut result = Vec::new();
            saved.reader(dir.path())?.read_to_end(&mut result)?;
            assert_eq!(result, plain);
            let path = dir.path().join(&saved.id);
            let mut bytes = fs::read(&path)?;
            assert!(!bytes.windows(24).any(|p| p == [45; 24]));
            assert!(blob.reader(&dir.path().join("other")).is_err());
            bytes[19] ^= 0x40;
            fs::write(&path, &bytes)?;
            assert!(blob.reader(dir.path())?.read_to_end(&mut result).is_err());
            fs::write(&path, &bytes[..bytes.len() - 1])?;
            assert!(blob.reader(dir.path()).is_err());
        }
        assert!(Blob::recording(dir.path(), tempfile::tempfile()?, 0).is_err());
        assert!(Blob::recording(dir.path(), tempfile::tempfile()?, 400).is_err());
        Ok(())
    }
}
