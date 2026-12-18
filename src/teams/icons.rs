//! Resolve team pictures as they become visible. Keep server URLs and
//! credentials in the session worker and release unused GPUI images.
use crate::{Murmur, gallery::temporary};
use gpui_kit::{Context, Entity, Image};
use lru::LruCache;
use murmur_core::{Command, media::Raster, teams::icon::Stamp};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    num::NonZeroUsize,
    sync::Arc,
};

struct Pictures {
    ready: LruCache<Stamp, Entity<Arc<Image>>>,
    pending: HashSet<Stamp>,
    attempted: LruCache<Stamp, ()>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            ready: LruCache::new(NonZeroUsize::new(64).unwrap_or(NonZeroUsize::MIN)),
            pending: HashSet::new(),
            attempted: LruCache::new(NonZeroUsize::new(512).unwrap_or(NonZeroUsize::MIN)),
        }
    }
}

#[derive(Default)]
pub struct Icons {
    versions: HashMap<String, i64>,
    pictures: RefCell<Pictures>,
}

impl Icons {
    pub fn version(&self, id: &str) -> i64 {
        self.versions.get(id).copied().unwrap_or_default()
    }
    pub fn retry(&mut self, team: &str) {
        let version = self.version(team);
        self.pictures.get_mut().attempted.pop(&Stamp {
            team: team.to_owned(),
            updated: version,
        });
    }
    pub fn replace(&mut self, current: Vec<Stamp>) {
        let latest: HashMap<_, _> = current.into_iter().map(|s| (s.team, s.updated)).collect();
        let revoked: Vec<_> = self
            .versions
            .keys()
            .filter(|team| self.versions.get(*team) != latest.get(*team))
            .cloned()
            .collect();
        for team in revoked {
            self.forget(&team);
        }
        self.versions = latest;
    }
    pub fn forget(&mut self, team: &str) {
        self.versions.remove(team);
        let pics = self.pictures.get_mut();
        pics.pending.retain(|s| s.team != team);
        let keys: Vec<_> = pics
            .attempted
            .iter()
            .filter(|(s, ())| s.team == team)
            .map(|(s, ())| s.clone())
            .collect();
        for key in keys {
            pics.attempted.pop(&key);
        }
        let stale: Vec<_> = pics
            .ready
            .iter()
            .filter(|(s, _)| s.team == team)
            .map(|(s, _)| s.clone())
            .collect();
        for s in stale {
            pics.ready.pop(&s);
        }
    }
    pub fn changed(&mut self, team: &str, version: i64) {
        self.forget(team);
        if version > 0 {
            self.versions.insert(team.to_owned(), version);
        }
    }
    pub fn receive(
        &mut self,
        stamp: Stamp,
        result: Result<Raster, &'static str>,
        cx: &mut Context<Murmur>,
    ) {
        let pics = self.pictures.get_mut();
        if pics.pending.remove(&stamp)
            && let Ok(image) = result
        {
            pics.ready.put(stamp, temporary(image, cx));
        }
    }
}

impl Murmur {
    pub fn team_image(&self, team: &str, version: i64, cx: &Context<Self>) -> Option<Arc<Image>> {
        if version <= 0 || self.commands.is_none() {
            return None;
        }
        let key = Stamp {
            team: team.to_owned(),
            updated: version,
        };
        let mut pics = self.team_icons.pictures.borrow_mut();
        if let Some(icon) = pics.ready.get(&key) {
            return Some(icon.read(cx).clone());
        }
        // With more rendered rows than cache slots, never issue a request
        // loop. The active team can always reacquire an evicted picture.
        if pics.pending.len() < 4 && !pics.attempted.contains(&key) {
            pics.attempted.put(key.clone(), ());
            pics.pending.insert(key.clone());
            self.request(Command::TeamIcon(key));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn membership_and_version_changes_discard_late_images() {
        let mut icons = Icons::default();
        let key = |updated| Stamp {
            team: "design".into(),
            updated,
        };
        icons.replace(vec![key(1)]);
        let request = |icons: &mut Icons, version| {
            let pics = icons.pictures.get_mut();
            pics.pending.insert(key(version));
            pics.attempted.put(key(version), ());
        };
        request(&mut icons, 1);
        icons.replace(vec![key(1)]);
        assert!(icons.pictures.get_mut().pending.contains(&key(1)));
        icons.replace(vec![key(2)]);
        assert_eq!(icons.version("design"), 2);
        assert!(icons.pictures.get_mut().pending.is_empty());
        assert!(icons.pictures.get_mut().attempted.is_empty());
        request(&mut icons, 2);
        icons.replace(Vec::new());
        assert_eq!(icons.version("design"), 0);
        assert!(icons.pictures.get_mut().pending.is_empty());
        icons.changed("design", 3);
        request(&mut icons, 3);
        icons.retry("design");
        assert!(!icons.pictures.get_mut().attempted.contains(&key(3)));
    }
}
