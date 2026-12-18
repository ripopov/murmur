//! Transactions cover index changes only. File transfers and digest checks
//! run outside the catalog lock, so independent account workers can progress.
use super::{
    Availability, Control, FILE, GONE, INDEX, Id, Result, Saved, Settings, Snapshot, disk::Identity,
};
use crate::storage::{Store, account_path};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File},
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Record {
    pub key: Id,
    pub owner: String,
    pub remote: String,
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub identity: Identity,
    pub digest: [u8; 32],
    pub managed: bool,
    pub hidden: bool,
}

impl Record {
    pub fn saved(&self) -> Saved {
        Saved {
            key: self.key,
            indexed: true,
            remote: self.remote.clone(),
            name: self.name.clone(),
            path: self.path.clone(),
            bytes: self.bytes,
            managed: self.managed,
            state: self.identity.inspect(&self.path, self.bytes).0,
        }
    }

    fn verify(&self, control: &Control) -> Result<()> {
        self.identity
            .verify(&self.path, self.bytes, &self.digest, control)
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Pending {
    pub temp: PathBuf,
    pub entry: Record,
    pub ready: bool,
}

impl Pending {
    /// A named temporary file is locked by its writer. Never scan a folder
    /// looking for likely names or remove a file replaced by another program.
    fn active(&self) -> bool {
        if !self.entry.identity.matches(&self.temp) {
            return false;
        }
        let Ok(file) = File::options().read(true).write(true).open(&self.temp) else {
            return self.temp.exists();
        };
        if file.try_lock().is_err() {
            return true;
        }
        self.entry.identity.matches(&self.temp) && fs::remove_file(&self.temp).is_err()
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Catalog {
    pub settings: Settings,
    pub pending: Vec<Pending>,
    pub records: Vec<Record>,
}

impl Catalog {
    fn recover(&mut self) -> bool {
        let before = self.pending.len();
        for job in std::mem::take(&mut self.pending) {
            if job.active() {
                self.pending.push(job);
            } else if job.ready
                && job
                    .entry
                    .identity
                    .inspect(&job.entry.path, job.entry.bytes)
                    .0
                    == Availability::Ready
            {
                self.insert(job.entry);
            }
        }
        before != self.pending.len()
    }
    pub fn insert(&mut self, entry: Record) {
        self.records.retain(|r| {
            r.key != entry.key
                && (r.path != entry.path || r.remote != entry.remote || r.owner != entry.owner)
        });
        self.records.insert(0, entry);
    }

    pub fn usage(&self) -> (u64, u64) {
        let mut counted = HashSet::new();
        let used = self
            .records
            .iter()
            .filter(|r| r.managed)
            .fold(0u64, |sum, r| {
                let (_, size) = r.identity.inspect(&r.path, r.bytes);
                if size > 0 && counted.insert(&r.path) {
                    sum.saturating_add(size)
                } else {
                    sum
                }
            });
        let reserved = self
            .pending
            .iter()
            .filter(|p| p.entry.managed)
            .fold(0u64, |sum, p| sum.saturating_add(p.entry.bytes));
        (used, reserved)
    }

    fn snapshot(&self, scope: &str) -> Snapshot {
        let (used, reserved) = self.usage();
        Snapshot {
            settings: self.settings.clone(),
            used,
            reserved,
            files: self
                .records
                .iter()
                .filter(|r| r.owner == scope && !r.hidden)
                .take(128)
                .map(Record::saved)
                .collect(),
        }
    }
}

pub(super) struct Library {
    pub owner: String,
    pub store: Store,
    pub lock: PathBuf,
}

fn guard(path: &Path) -> Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| INDEX)?;
    file.lock().map_err(|_| INDEX)?;
    Ok(file)
}

impl Library {
    pub fn open(owner: String) -> Result<Self> {
        let lock = account_path("downloads.lock").map_err(|_| INDEX)?;
        let _guard = guard(&lock)?;
        Ok(Self {
            owner,
            lock,
            store: Store::open_named("murmur-downloads", "downloads-v1").map_err(|_| INDEX)?,
        })
    }

    pub fn transaction<T>(
        &self,
        write: bool,
        change: impl FnOnce(&mut Catalog) -> Result<T>,
    ) -> Result<T> {
        let _guard = guard(&self.lock)?;
        let mut catalog: Catalog = self.store.read().map_err(|_| INDEX)?;
        let recovered = catalog.recover();
        let result = change(&mut catalog)?;
        if recovered || write {
            self.store.write(&catalog).map_err(|_| INDEX)?;
        }
        Ok(result)
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        self.transaction(false, |idx| Ok(idx.snapshot(&self.owner)))
    }
    pub fn configure(&self, settings: Settings) -> Result<Snapshot> {
        settings.validate()?;
        fs::create_dir_all(&settings.folder).map_err(|_| FILE)?;
        self.transaction(true, |idx| {
            idx.settings = settings;
            Ok(idx.snapshot(&self.owner))
        })
    }
    pub fn clear(&self, key: Option<Id>) -> Result<Snapshot> {
        self.transaction(true, |idx| {
            for entry in &mut idx.records {
                if entry.owner == self.owner && key.is_none_or(|k| k == entry.key) {
                    entry.hidden = true;
                }
            }
            Ok(idx.snapshot(&self.owner))
        })
    }
    pub fn locate(&self, key: Id, control: &Control) -> Result<PathBuf> {
        let entry = self.transaction(false, |idx| {
            idx.records
                .iter()
                .find(|r| r.owner == self.owner && r.key == key && !r.hidden)
                .cloned()
                .ok_or(GONE)
        })?;
        entry.verify(control)?;
        Ok(entry.path)
    }
    pub fn reuse(
        &self,
        remote: &str,
        bytes: u64,
        duplicate: Option<(&str, &[u8; 32])>,
        control: &Control,
    ) -> Result<Option<Record>> {
        let candidates = self.transaction(false, |idx| {
            Ok(idx
                .records
                .iter()
                .filter(|r| {
                    r.owner == self.owner
                        && r.bytes == bytes
                        && duplicate.map_or_else(
                            || r.remote == remote,
                            |(name, sha)| r.managed && r.name == name && &r.digest == sha,
                        )
                })
                .cloned()
                .collect::<Vec<_>>())
        })?;
        for entry in candidates {
            if entry.verify(control).is_ok() {
                return Ok(Some(entry));
            }
            control.check()?;
        }
        Ok(None)
    }
}
