//! Single palette exchange files use a distinct envelope from the settings catalog.
use super::{MAX_DATA, Scheme, Settings};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

const INVALID: &str = "Choose a version 1 color scheme file with valid colors.";
const READ: &str = "Could not read the selected palette file.";
const WRITE: &str = "Could not save this palette. Choose a new JSON filename.";
const LIMIT: &str = "Palette files cannot exceed 1 MiB.";

#[derive(Deserialize, Serialize)]
struct File {
    version: u8,
    scheme: Scheme,
}

impl Scheme {
    /// # Errors
    /// Rejects invalid colors, names, versions and oversized files.
    pub fn parse(json: &str) -> Result<Self> {
        if json.len() > MAX_DATA {
            return Err(LIMIT);
        }
        let mut file: File = serde_json::from_str(json).map_err(|_| INVALID)?;
        if file.version != 1 {
            return Err(INVALID);
        }
        file.scheme.validate()?;
        Ok(file.scheme)
    }

    /// # Errors
    /// Returns a safe error for invalid files and I/O failures.
    pub fn read(path: &Path) -> Result<Self> {
        let metadata = fs::metadata(path).map_err(|_| READ)?;
        if !metadata.is_file() {
            return Err(READ);
        }
        if metadata.len() > MAX_DATA as u64 {
            return Err(LIMIT);
        }
        let mut json = String::new();
        fs::File::open(path)
            .map_err(|_| READ)?
            .take(MAX_DATA as u64 + 1)
            .read_to_string(&mut json)
            .map_err(|_| READ)?;
        Self::parse(&json)
    }
    /// # Errors
    /// A preview with an empty name or invalid opacity cannot be exported.
    pub fn json(&self) -> Result<String> {
        let mut scheme = self.clone();
        scheme.validate()?;
        serde_json::to_string(&File { version: 1, scheme }).map_err(|_| WRITE)
    }
    /// # Errors
    /// Rejects invalid previews, existing files and unsuccessful writes.
    pub fn write(&self, path: &Path) -> Result<()> {
        let json = self.json()?;
        let mut stage =
            tempfile::NamedTempFile::new_in(path.parent().ok_or(WRITE)?).map_err(|_| WRITE)?;
        stage
            .write_all(json.as_bytes())
            .and_then(|()| stage.as_file().sync_all())
            .map_err(|_| WRITE)?;
        stage.persist_noclobber(path).map_err(|_| WRITE)?;
        Ok(())
    }
}

impl Settings {
    /// Save a new copy unless the editor explicitly identifies an existing
    /// custom or legacy palette. Keep the two Murmur defaults recoverable.
    ///
    /// # Errors
    /// Rejects invalid previews and stale edit destinations.
    pub fn save_palette(&mut self, replace: Option<&str>, scheme: Scheme) -> Result<()> {
        let id = match replace {
            Some(id) if self.get(id).is_none() => {
                return Err("That palette is no longer available.");
            }
            Some(id) if !id.starts_with("murmur-") => id.to_owned(),
            _ => format!("custom-{}", uuid::Uuid::new_v4()),
        };
        self.edit(&id, scheme)?;
        self.select(&id)
    }
}
