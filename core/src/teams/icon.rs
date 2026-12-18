//! Team image requests are always relative to the signed-in server.
//! Bind a preview to the bytes the user saw, even when the file changes.
use crate::{
    Result, Session, field,
    media::{self, Raster},
    quote::safe_id,
    response,
};
use reqwest::{Method, multipart};
use serde_json::Value;
use std::{fs, path::Path, sync::Arc};

const INVALID: &str = "The team is no longer available";
const DENIED: &str = "Cannot load this team icon";
const CONFLICT: &str = "The team icon changed. Reload with F5 before replacing it.";
const FILE: &str = "Choose a readable PNG, JPG or BMP image.";
const LIMIT: &str = "The image exceeds the upload limit";
const MAX: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Stamp {
    pub team: String,
    pub updated: i64,
}

pub(crate) fn version(row: &Value) -> i64 {
    row["last_team_icon_update"]
        .as_i64()
        .unwrap_or_default()
        .max(0)
}

pub(crate) fn versions(rows: &Value) -> Vec<Stamp> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let updated = version(row);
            let team = field(row, "id");
            (updated > 0 && safe_id(&team) && row["delete_at"].as_i64().unwrap_or_default() == 0)
                .then_some(Stamp { team, updated })
        })
        .collect()
}

#[derive(Clone)]
pub struct Prepared(Arc<[u8]>);

impl Prepared {
    /// Runs on the background executor. The image is upright and center
    /// cropped the same way as the image displayed by Mattermost.
    ///
    /// # Errors
    /// Returns a user-readable error for unreadable or oversized images.
    pub fn read(path: &Path, max: u64) -> Result<Self> {
        let metadata = fs::metadata(path).map_err(|_| FILE)?;
        if !metadata.is_file() {
            return Err(FILE);
        }
        let limit = max.min(MAX);
        if metadata.len() > limit {
            return Err(LIMIT);
        }
        let data = fs::File::open(path).map_err(|_| FILE)?;
        let image = media::team_icon(data, limit)?;
        if image.bytes.len() as u64 > max {
            return Err(LIMIT);
        }
        Ok(Self(image.bytes.into()))
    }

    #[must_use]
    pub fn preview(&self) -> Raster {
        Raster {
            width: 128,
            height: 128,
            format: media::Format::Png,
            bytes: self.0.to_vec(),
            preview: true,
        }
    }
}

impl Session {
    pub(crate) fn team_icon_event(&self, stamp: Stamp) -> crate::Event {
        let image = self.team_icon(&stamp);
        crate::Event::TeamIcon(stamp, image)
    }

    pub(crate) fn team_icon(&self, stamp: &Stamp) -> Result<Raster> {
        if stamp.updated <= 0 || !safe_id(&stamp.team) {
            return Err(INVALID);
        }
        let image = self
            .get(&format!("teams/{}/image", stamp.team))
            .query(&[("_", stamp.updated)])
            .asset()
            .and_then(|reply| reply.error_for_status().map_err(|_| "Request failed"))
            .map_err(|_| DENIED)?;
        media::team_icon(image, 1024 * 1024)
    }

    fn team_icon_version(&self, path: &str, team: &str) -> Result<i64> {
        let row = response(self.get(path))?;
        if row["id"] != team || row["delete_at"].as_i64().unwrap_or_default() != 0 {
            return Err(INVALID);
        }
        Ok(version(&row))
    }

    pub(crate) fn change_team_icon(
        &self,
        path: &str,
        team: &str,
        expected: i64,
        icon: Option<&Prepared>,
    ) -> Result<i64> {
        if self.team_icon_version(path, team)? != expected {
            return Err(CONFLICT);
        }
        let route = format!("{path}/image");
        let request = if let Some(icon) = icon {
            if icon.0.len() as u64 > self.config.max_file_size {
                return Err(LIMIT);
            }
            let part = multipart::Part::bytes(icon.0.to_vec())
                .file_name("team.png")
                .mime_str("image/png")
                .map_err(|_| FILE)?;
            self.request(Method::POST, &route)
                .multipart(multipart::Form::new().part("image", part))
        } else {
            if expected == 0 {
                return Err("This team has no icon to remove");
            }
            self.request(Method::DELETE, &route)
        };
        let row = response(request)?;
        if row["status"] != "OK" {
            return Err("Could not confirm the icon change. Reload with F5.");
        }
        self.team_icon_version(path, team)
    }
}

#[cfg(test)]
pub(crate) mod tests;
