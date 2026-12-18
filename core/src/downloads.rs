//! User-visible downloads and explicit exports. One encrypted catalog owns
//! the shared disk budget. Only the current account's history is returned.
mod catalog;
mod disk;
mod save;
use crate::{
    Event, Result, Session, storage,
    transfer::{Control, Id},
};
use catalog::Library;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MIB: u64 = 1024 * 1024;
const INDEX: &str = "Download history is unavailable. Use Save as to choose a destination.";
const GONE: &str = "The saved file is missing or has changed. Download it again.";
const FILE: &str = "Could not save this file. Check the destination and available space.";
const LARGE: &str = "Storage limit reached. Choose Save as or increase the download limit.";
const DENIED: &str = "Cannot download this file. Check your connection and permissions.";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    pub folder: PathBuf,
    pub ask: bool,
    pub limit_mb: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: dirs::download_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_default()
                .join("Murmur"),
            ask: false,
            limit_mb: 5120,
        }
    }
}

impl Settings {
    pub const MIN_MB: u32 = 16;
    pub const MAX_MB: u32 = 102_400;

    #[must_use]
    pub const fn limit(&self) -> u64 {
        self.limit_mb as u64 * MIB
    }
    fn validate(&self) -> Result<()> {
        if !(Self::MIN_MB..=Self::MAX_MB).contains(&self.limit_mb) {
            return Err("Choose a storage limit from 16 to 102400 MB.");
        }
        if !self.folder.is_absolute() || self.folder.to_str().is_none() {
            return Err("Select a local download folder.");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Managed,
    /// Explicit path from the system Save As prompt.
    Exact(PathBuf),
    /// Batch export to a folder, with automatic collision handling.
    Folder(PathBuf),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Ready,
    Changed,
    Missing,
}
#[derive(Clone, Debug)]
pub struct Saved {
    pub key: Id,
    pub remote: String,
    pub name: String,
    pub path: PathBuf,
    pub managed: bool,
    pub bytes: u64,
    pub state: Availability,
    pub indexed: bool,
}
#[derive(Default)]
pub struct Snapshot {
    pub settings: Settings,
    pub used: u64,
    pub reserved: u64,
    pub files: Vec<Saved>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Reveal,
    Open,
    CopyPath,
}
pub enum Request {
    History,
    Configure(Settings),
    Clear(Option<Id>),
    Locate(Id, Action),
    Save(String, String, Destination),
}
pub enum Reply {
    History(Snapshot),
    Located(Id, Action, PathBuf),
    Saved(Saved, bool),
}

impl Session {
    #[cfg(test)]
    pub(super) fn download(
        &self,
        id: &str,
        path: &std::path::Path,
        control: &Control,
    ) -> Result<()> {
        control.check()?;
        if !crate::quote::safe_id(id) {
            return Err(DENIED);
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("attachment");
        self.save_document(
            None,
            id,
            name,
            &Destination::Exact(path.to_owned()),
            control,
        )
        .map(|_| ())
    }

    pub(crate) fn downloads_event(&self, job: Request, control: &Control) -> Event {
        Event::Downloads(control.id(), self.downloads(job, control).map(Box::new))
    }
    fn downloads(&self, job: Request, control: &Control) -> Result<Reply> {
        control.check()?;
        if matches!(job, Request::History)
            && !storage::account_path("downloads-v1")?
                .try_exists()
                .map_err(|_| INDEX)?
        {
            return Ok(Reply::History(Snapshot::default()));
        }
        let owner = storage::account(&self.base, &self.me);
        let library = Library::open(owner);
        if let Request::Save(remote, name, destination) = job {
            if !crate::quote::safe_id(&remote) {
                return Err(DENIED);
            }
            return self.save_document(
                library.as_ref().ok(),
                &remote,
                &name,
                &destination,
                control,
            );
        }
        let library = library?;
        let snapshot = match job {
            Request::History => library.snapshot()?,
            Request::Clear(key) => library.clear(key)?,
            Request::Configure(settings) => library.configure(settings)?,
            Request::Locate(key, action) => {
                let path = library.locate(key, control)?;
                return Ok(Reply::Located(key, action, path));
            }
            Request::Save(..) => return Err(FILE),
        };
        Ok(Reply::History(snapshot))
    }
}
#[cfg(test)]
pub(crate) mod tests;
