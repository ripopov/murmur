use super::{
    Availability, Control, DENIED, Destination, FILE, INDEX, Id, LARGE, Reply, Result, Saved,
    Session,
    catalog::{Catalog, Library, Pending, Record},
    disk,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

const CHOOSE: &str = "Cannot save here. Choose a new filename.";
const EXISTS: &str = "This file is already downloading.";
const UNKNOWN: &str = "The server did not report the file size. Use Save as.";

pub(super) struct Slot {
    pub temp: NamedTempFile,
    pub path: PathBuf,
    pub key: Id,
}

fn pending(dir: &Path) -> Result<NamedTempFile> {
    let file = tempfile::Builder::new()
        .prefix(".murmur-")
        .suffix(".part")
        .tempfile_in(dir)
        .map_err(|_| FILE)?;
    file.as_file().try_lock().map_err(|_| FILE)?;
    Ok(file)
}

impl Catalog {
    fn destination(&self, dest: &Destination, name: &str) -> Result<PathBuf> {
        let busy = |path: &Path| self.pending.iter().any(|r| r.entry.path == path);
        let folder = match dest {
            Destination::Managed => {
                self.settings.validate()?;
                fs::create_dir_all(&self.settings.folder).map_err(|_| FILE)?;
                &self.settings.folder
            }
            Destination::Exact(path) => {
                if !path.is_absolute() || busy(path) || path.try_exists().map_err(|_| CHOOSE)? {
                    return Err(CHOOSE);
                }
                return Ok(path.clone());
            }
            Destination::Folder(folder) => folder,
        };
        if !folder.is_absolute() || !folder.is_dir() {
            return Err(FILE);
        }
        disk::unique(folder, name, busy)
    }

    fn reserve(
        &mut self,
        owner: &str,
        remote: &str,
        name: &str,
        bytes: Option<u64>,
        dest: &Destination,
    ) -> Result<Slot> {
        let managed = matches!(dest, Destination::Managed);
        if managed {
            if self
                .pending
                .iter()
                .any(|p| p.entry.owner == owner && p.entry.remote == remote)
            {
                return Err(EXISTS);
            }
            let (used, reserved) = self.usage();
            let available = self
                .settings
                .limit()
                .saturating_sub(used)
                .saturating_sub(reserved);
            if bytes.ok_or(UNKNOWN)? > available {
                return Err(LARGE);
            }
        }
        let path = self.destination(dest, name)?;
        let temp = pending(path.parent().ok_or(FILE)?)?;
        let key = Id::new_v4();
        self.pending.push(Pending {
            temp: temp.path().to_owned(),
            ready: false,
            entry: Record {
                key,
                owner: owner.to_owned(),
                remote: remote.to_owned(),
                name: crate::files::safe_name(name),
                bytes: bytes.unwrap_or_default(),
                identity: disk::Identity::capture(temp.path())?,
                path: path.clone(),
                digest: [0; 32],
                hidden: false,
                managed,
            },
        });
        Ok(Slot { temp, path, key })
    }
}
impl Library {
    pub fn reserve(
        &self,
        remote: &str,
        name: &str,
        bytes: Option<u64>,
        dest: &Destination,
    ) -> Result<Slot> {
        self.transaction(true, |idx| {
            idx.reserve(&self.owner, remote, name, bytes, dest)
        })
    }
    pub fn reuse_as(&self, mut entry: Record, remote: &str, control: &Control) -> Result<Reply> {
        control.commit()?;
        if entry.remote != remote {
            entry.key = Id::new_v4();
            remote.clone_into(&mut entry.remote);
        }
        entry.hidden = false;
        self.transaction(true, |idx| {
            let saved = entry.saved();
            idx.insert(entry);
            Ok(Reply::Saved(saved, true))
        })
    }

    pub fn publish(
        &self,
        slot: Slot,
        bytes: u64,
        sha: [u8; 32],
        control: &Control,
    ) -> Result<Reply> {
        if let Some(record) = self.transaction(true, |idx| {
            let pending = idx
                .pending
                .iter_mut()
                .find(|p| p.entry.key == slot.key && p.entry.owner == self.owner)
                .ok_or(INDEX)?;
            let entry = &mut pending.entry;
            if entry.path != slot.path
                || !entry.identity.matches(slot.temp.path())
                || entry.managed && bytes != entry.bytes
            {
                return Err(FILE);
            }
            entry.bytes = bytes;
            entry.digest = sha;
            pending.ready = true;
            Ok(entry
                .managed
                .then(|| (entry.remote.clone(), entry.name.clone())))
        })? && let Some(same) = self.reuse(&record.0, bytes, Some((&record.1, &sha)), control)?
        {
            drop(slot);
            return self.reuse_as(same, &record.0, control);
        }
        control.commit()?;
        // Never allow a racing download or another application to be overwritten.
        let file = slot
            .temp
            .persist_noclobber(&slot.path)
            .map_err(|_| CHOOSE)?;
        let result = self.transaction(true, |idx| {
            let index = idx.pending.iter().position(|p| p.entry.key == slot.key);
            if let Some(i) = index {
                let row = idx.pending.remove(i);
                idx.insert(row.entry);
            }
            let saved = idx
                .records
                .iter()
                .find(|r| r.key == slot.key)
                .ok_or(INDEX)?
                .saved();
            Ok(Reply::Saved(saved, false))
        });
        drop(file);
        result
    }
}

impl Session {
    pub(super) fn save_document(
        &self,
        library: Option<&Library>,
        remote: &str,
        name: &str,
        dest: &Destination,
        control: &Control,
    ) -> Result<Reply> {
        control.connecting()?;
        let mut name = crate::files::safe_name(name);
        let expected = if *dest == Destination::Managed {
            let library = library.ok_or(INDEX)?;
            let info = crate::response(self.get(&format!("files/{remote}/info")))?;
            let file = crate::Attachment::from_result(&info)
                .filter(|f| f.id == remote)
                .ok_or(DENIED)?;
            let len = info["size"].as_u64().ok_or(UNKNOWN)?;
            name = file.name;
            if let Some(record) = library.reuse(remote, len, None, control)? {
                return library.reuse_as(record, remote, control);
            }
            Some(len)
        } else {
            None
        };
        control.check()?;
        let response = self
            .get(&format!("files/{remote}"))
            .timeout(Duration::from_secs(300))
            .send()
            .map_err(|_| DENIED)?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(DENIED);
        }
        if expected
            .zip(response.content_length())
            .is_some_and(|(a, b)| a != b)
        {
            return Err(FILE);
        }
        let total = expected.or_else(|| response.content_length());
        control.check()?;
        let slot = library
            .map(|lib| lib.reserve(remote, &name, total, dest))
            .transpose();
        let (mut slot, record) = match slot {
            Ok(Some(s)) => (s, library),
            Err(INDEX) | Ok(None) if *dest != Destination::Managed => {
                let path = Catalog::default().destination(dest, &name)?;
                let temp = pending(path.parent().ok_or(FILE)?)?;
                (
                    Slot {
                        temp,
                        path,
                        key: Id::new_v4(),
                    },
                    None,
                )
            }
            Err(msg) => return Err(msg),
            Ok(None) => return Err(INDEX),
        };
        let input = control.reader(response, total, 0, 1);
        let (bytes, sha) = disk::write(input, slot.temp.as_file_mut(), total, control)?;
        if let Some(library) = record {
            return library.publish(slot, bytes, sha, control);
        }
        control.commit()?;
        slot.temp
            .persist_noclobber(&slot.path)
            .map_err(|_| CHOOSE)?;
        Ok(Reply::Saved(
            Saved {
                key: slot.key,
                remote: remote.to_owned(),
                name,
                path: slot.path,
                managed: false,
                bytes,
                state: Availability::Ready,
                indexed: false,
            },
            false,
        ))
    }
}
