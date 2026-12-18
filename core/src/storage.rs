//! Store per-account drafts under independent keys in the OS credential vault.
mod views;
mod writer;
use crate::{Post, Result};
use chacha20poly1305::{
    AeadCore, KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, OsRng},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io::Write, path::PathBuf};
use tempfile::NamedTempFile;
pub use writer::{Drain, Writer};

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct ComposerOptions {
    #[serde(
        alias = "ctrl_enter",
        deserialize_with = "crate::markup::SendKey::load"
    )]
    pub send_key: crate::markup::SendKey,
    pub toolbar: bool,
    pub hide_shortcuts: bool,
    pub pinned: bool,
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Workspace {
    #[serde(default)]
    pub tabs: crate::navigation::Tabs,
    #[serde(default)]
    views: views::Views,
    #[serde(default)]
    pub alerts: crate::alerts::Settings,
    #[serde(default)]
    pub polling: crate::fallback::Intervals,
    #[serde(default)]
    pub sounds: crate::alerts::sounds::Sounds,
    #[serde(default)]
    pub sources: crate::activity::Sources,
    #[serde(default)]
    pub rewound: std::collections::BTreeSet<String>,
    #[serde(default)]
    pub(crate) book: crate::drafts::Book,
    #[serde(default)]
    pub reactions: crate::Ranking,
    #[serde(default)]
    pub emoji: crate::emoji::Preference,
    #[serde(default)]
    pub compose: ComposerOptions,
    #[serde(default)]
    pub spelling: crate::spelling::Settings,
    #[serde(default)]
    pub appearance: crate::appearance::Settings,
    #[serde(default, rename = "light", skip_serializing)]
    legacy_light: bool,
    #[serde(default)]
    pub skip_reveal_warning: bool,
    #[serde(default)]
    pub quit_on_close: bool,
    #[serde(default)]
    pub bubbles: Option<bool>,
    #[serde(default)]
    pub discovery: crate::discover::Options,
    #[serde(default)]
    pub forward_link: Option<bool>,
    #[serde(default)]
    pub searches: crate::Searches,
    #[serde(default)]
    pub anchors: HashMap<String, (String, f32)>,
    pub team: String,
    pub channel: String,
    #[serde(default)]
    pub thread: String,
    #[serde(default)]
    pub priorities: HashMap<String, crate::Priority>,
    #[serde(default)]
    pub quotes: HashMap<String, Box<crate::Quote>>,
    pub drafts: HashMap<String, String>,
    #[serde(default)]
    pub(super) unconfirmed: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub files: HashMap<String, Vec<crate::Attachment>>,
    #[serde(default)]
    pub save_dir: Option<PathBuf>,
    #[serde(default)]
    pending: HashMap<String, Post>,
    // Older snapshots did not retain the server's restrictions. Drop only
    // this replaceable cache on upgrade and refill from authorized history.
    #[serde(default, rename = "recent_v2")]
    recent: Vec<(String, std::sync::Arc<Vec<Post>>)>,
    // Only opened rooms need a team association. Empty means a cross-team DM.
    #[serde(default)]
    owners: HashMap<String, String>,
}

impl Workspace {
    /// Mattermost IDs are alphanumeric, so a colon unambiguously separates
    /// the thread from its channel while preserving pre-thread draft keys.
    #[must_use]
    pub fn slot(channel: &str, root: &str) -> String {
        if root.is_empty() {
            channel.into()
        } else {
            format!("{channel}:{root}")
        }
    }
    #[must_use]
    pub fn has_draft(&self, channel: &str) -> bool {
        self.drafts
            .keys()
            .chain(self.quotes.keys())
            .chain(self.priorities.keys())
            .chain(
                self.files
                    .iter()
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(k, _)| k),
            )
            .any(|key| key == channel || key.split_once(':').is_some_and(|(id, _)| id == channel))
    }
    pub fn cache(&mut self, channel: &str, rows: &[Post]) {
        self.recent.retain(|(id, _)| id != channel);
        let (channel_id, root) = channel.split_once(':').unwrap_or((channel, ""));
        let mut tail: Vec<_> = rows
            .iter()
            .rev()
            .filter(|p| {
                !p.protected()
                    && !p.deleted()
                    && p.channel == channel_id
                    && !p.id.is_empty()
                    && (root.is_empty() || p.root == root)
            })
            .take(100)
            .cloned()
            .collect();
        tail.reverse();
        self.recent
            .insert(0, (channel.to_owned(), std::sync::Arc::new(tail)));
        self.recent.truncate(4);
    }
    #[must_use]
    pub fn cached(&self, channel: &str) -> &[Post] {
        self.recent
            .iter()
            .find(|(id, _)| id == channel)
            .map_or(&[], |(_, rows)| rows.as_slice())
    }
    pub fn remember_room(&mut self, channel: &str, team: &str) {
        self.owners.insert(channel.to_owned(), team.to_owned());
    }
    /// Reconcile directories after reconnect, including a team that was removed
    /// while the user was reading a different team or while Murmur was offline.
    pub fn retain_teams(&mut self, items: &[crate::Item]) {
        let available: std::collections::HashSet<_> = items.iter().map(|t| t.id.as_str()).collect();
        self.retain_targets(|p| p.valid() && available.contains(p.team.as_str()));
        let revoked: Vec<_> = self
            .owners
            .iter()
            .filter(|(_, team)| !team.is_empty() && !available.contains(team.as_str()))
            .map(|(id, _)| id.clone())
            .collect();
        for room in revoked {
            self.evict_room(&room);
        }
        // Legacy snapshots did not record which team granted access. Do not
        // seed the timeline from them without an established association.
        self.recent.retain(|(slot, _)| {
            self.owners
                .contains_key(slot.split(':').next().unwrap_or_default())
        });
    }
    pub fn retain_rooms(&mut self, team: &str, items: &crate::Memberships) {
        self.retain_targets(|p| p.team != team || items.contains_key(&p.channel));
        let revoked: Vec<_> = self
            .owners
            .iter()
            .filter(|(id, owner)| owner.as_str() == team && !items.contains_key(*id))
            .map(|(id, _)| id.clone())
            .collect();
        for room in revoked {
            self.evict_room(&room);
        }
    }
    pub fn evict_team(&mut self, team: &str) {
        self.retain_targets(|p| p.team != team);
        let revoked: Vec<_> = self
            .owners
            .iter()
            .filter(|(_, owner)| owner.as_str() == team)
            .map(|(id, _)| id.clone())
            .collect();
        for room in revoked {
            self.evict_room(&room);
        }
    }
    /// Purge downloaded history and server references after losing access.
    /// Keep a user's own draft text and locally selected attachments.
    pub fn evict_room(&mut self, channel: &str) {
        self.retain_targets(|p| p.channel != channel);
        self.owners.remove(channel);
        let related =
            |s: &str| s == channel || s.split_once(':').is_some_and(|(id, _)| id == channel);
        self.recent.retain(|(slot, _)| !related(slot));
        self.remove_anchors(related);
        self.rewound.remove(channel);
        self.quotes.retain(|slot, _| !related(slot));
    }
    pub fn remove_cached(&mut self, post: &Post) {
        for (_, rows) in &mut self.recent {
            if rows
                .iter()
                .any(|r| r.channel == post.channel && r.id == post.id)
            {
                std::sync::Arc::make_mut(rows).retain(|p| p.id != post.id);
            }
        }
    }
    /// Consume the draft and enqueue the send in the same encrypted snapshot.
    pub fn submit(&mut self, post: &mut Post) {
        let key = Self::slot(&post.channel, &post.root);
        self.drafts.remove(&key);
        post.quote = self.quotes.remove(&key);
        post.priority = self.priorities.remove(&key).unwrap_or_default();
        post.files = self.files.remove(&key).unwrap_or_default();
        self.changed_draft(&key);
        self.enqueue(post);
    }
    pub fn enqueue(&mut self, post: &Post) {
        self.pending.insert(post.pending.clone(), post.clone());
    }
    pub fn reconcile(&mut self, post: &Post) -> bool {
        if self
            .pending
            .get(&post.pending)
            .is_none_or(|p| !p.same_send(post))
        {
            return false;
        }
        if post.id.is_empty() {
            self.enqueue(post);
        } else {
            self.pending.remove(&post.pending);
        }
        true
    }
    pub fn retry_pending(&mut self, key: &str) -> Option<Post> {
        let post = self.pending.get_mut(key).filter(|p| p.failed)?;
        post.failed = false;
        Some(post.clone())
    }
    /// Return a failed post to its original, empty composer.
    ///
    /// # Errors
    /// The post has already gone away, is still sending, belongs to another
    /// composer, or the destination already contains a draft or conflict.
    pub fn restore_pending(&mut self, key: &str, slot: &str) -> Result<()> {
        let missing = "This message is no longer waiting for retry";
        let post = self
            .pending
            .get(key)
            .filter(|p| p.failed && p.original.is_none() && Self::slot(&p.channel, &p.root) == slot)
            .ok_or(missing)?;
        if self.conflict(slot).is_some() || self.draft(slot).is_some() {
            return Err("Finish your current draft before editing the failed message");
        }
        let draft = crate::drafts::Draft {
            body: post.body.clone(),
            quote: post.quote.clone(),
            files: post.files.clone(),
            priority: post.priority,
        };
        self.pending.remove(key);
        self.put_draft(slot, Some(draft));
        self.changed_draft(slot);
        Ok(())
    }
    pub(super) fn pending_mut(&mut self, key: &str) -> Option<&mut Post> {
        self.pending.get_mut(key)
    }
    pub fn pending(&self, channel: &str) -> impl Iterator<Item = &Post> {
        self.pending.values().filter(move |p| p.channel == channel)
    }
    pub fn edit(&mut self, channel: &str, body: String) {
        if channel.is_empty() {
            return;
        }
        if body.is_empty() {
            self.drafts.remove(channel);
        } else {
            self.drafts.insert(channel.to_owned(), body);
        }
    }
}

impl Workspace {
    fn captures(&self) -> std::collections::HashSet<String> {
        self.files
            .values()
            .flatten()
            .chain(self.pending.values().flat_map(|post| &post.files))
            .filter_map(crate::Attachment::capture_id)
            .map(str::to_owned)
            .collect()
    }
}

pub struct Store {
    manifest: crate::files::Manifest,
    path: PathBuf,
    cipher: XChaCha20Poly1305,
}
const UNAVAILABLE: &str = "Secure storage unavailable. Drafts are temporary.";
const CORRUPT: &str = "Cannot open saved drafts. Original file preserved.";
pub fn account(server: &str, user: &str) -> String {
    format!("{:x}", Sha256::digest(format!("{server}\n{user}")))
}
pub fn account_path(id: &str) -> Result<PathBuf> {
    #[cfg(target_os = "android")]
    let parent = DATA_PATH.get().ok_or(UNAVAILABLE)?.join("murmur");
    #[cfg(not(target_os = "android"))]
    let parent = dirs::data_local_dir().ok_or(UNAVAILABLE)?.join("murmur");
    fs::create_dir_all(&parent).map_err(|_| UNAVAILABLE)?;
    Ok(parent.join(id))
}
impl Store {
    #[cfg(test)]
    pub(super) fn for_test(path: PathBuf, key: &[u8; 32]) -> Self {
        Self {
            path,
            cipher: XChaCha20Poly1305::new(key.into()),
            manifest: crate::files::Manifest::default(),
        }
    }
    pub fn open(server: &str, user: &str) -> Result<Self> {
        Self::open_named("murmur-drafts", &account(server, user))
    }
    pub(crate) fn open_named(service: &str, id: &str) -> Result<Self> {
        let path = account_path(id)?;
        let entry = keyring::Entry::new(service, id).map_err(|_| UNAVAILABLE)?;
        let cipher = match entry.get_secret() {
            Ok(key) => XChaCha20Poly1305::new_from_slice(&key).map_err(|_| CORRUPT)?,
            Err(keyring::Error::NoEntry) if !path.exists() => {
                let key = XChaCha20Poly1305::generate_key(&mut OsRng);
                entry.set_secret(&key).map_err(|_| UNAVAILABLE)?;
                XChaCha20Poly1305::new(&key)
            }
            _ => return Err(UNAVAILABLE),
        };
        Ok(Self {
            manifest: crate::files::Manifest::default(),
            path,
            cipher,
        })
    }
    pub(crate) fn read<T: serde::de::DeserializeOwned + Default>(&self) -> Result<T> {
        let bytes = match fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
            Err(_) => return Err(CORRUPT),
        };
        let (nonce, data) = bytes.split_at_checked(24).ok_or(CORRUPT)?;
        let plain = self
            .cipher
            .decrypt(XNonce::from_slice(nonce), data)
            .map_err(|_| CORRUPT)?;
        serde_json::from_slice(&plain).map_err(|_| CORRUPT)
    }
    pub(crate) fn enable_media_cache(&self, http: &crate::transport::Transport) {
        if let Some(id) = self.path.file_name().and_then(|v| v.to_str()) {
            http.enable_cache(id, self.cipher.clone());
        }
    }

    pub fn load(&mut self) -> Result<Workspace> {
        let mut state: Workspace = self.read()?;
        if std::mem::take(&mut state.legacy_light) {
            state.appearance.mode = crate::appearance::Mode::Light;
        }
        // An interrupted POST may already be on the server. Never replay it automatically.
        for post in state.pending.values_mut() {
            post.failed = true;
        }
        self.manifest.loaded(&self.path, state.captures());
        Ok(state)
    }
    pub(crate) fn write<T: Serialize>(&self, state: &T) -> Result<()> {
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let plain = serde_json::to_vec(state).map_err(|_| UNAVAILABLE)?;
        let encrypted = self
            .cipher
            .encrypt(&nonce, plain.as_ref())
            .map_err(|_| UNAVAILABLE)?;
        let mut file = NamedTempFile::new_in(self.path.parent().ok_or(UNAVAILABLE)?)
            .map_err(|_| UNAVAILABLE)?;
        file.write_all(&nonce)
            .and_then(|()| file.write_all(&encrypted))
            .and_then(|()| file.as_file().sync_all())
            .map_err(|_| UNAVAILABLE)?;
        file.persist(&self.path).map_err(|_| UNAVAILABLE)?;
        Ok(())
    }
    pub fn save(&mut self, state: &Workspace) -> Result<()> {
        self.write(state)?;
        self.manifest.saved(&self.path, state.captures());
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypted_workspace_predating_notification_preferences() -> crate::fixture::Test {
        let dir = tempfile::tempdir()?;
        let mut store = Store {
            manifest: crate::files::Manifest::default(),
            path: dir.path().join("old-version"),
            cipher: XChaCha20Poly1305::new(&XChaCha20Poly1305::generate_key(&mut OsRng)),
        };
        // Use the original wire format. Serializing today's Workspace here
        // would hide any newly added fields that forgot a migration default.
        let original = br#"{"team":"work","channel":"design","drafts":{"design":"unfinished","design:thread":"private reply"}}"#;
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut file = nonce.to_vec();
        file.extend(
            store
                .cipher
                .encrypt(&nonce, original.as_slice())
                .map_err(|_| CORRUPT)?,
        );
        std::fs::write(&store.path, &file)?;
        let mut recovered = store.load()?;
        assert_eq!(std::fs::read(&store.path)?, file);
        assert!(recovered.alerts.enabled);
        assert_eq!(recovered.appearance.mode, crate::appearance::Mode::Dark);
        let mut previous: serde_json::Value = serde_json::from_slice(original)?;
        previous["light"] = true.into();
        store.write(&previous)?;
        recovered = store.load()?;
        assert_eq!(recovered.appearance.mode, crate::appearance::Mode::Light);
        recovered.appearance.mode = crate::appearance::Mode::System;
        recovered.appearance.select("nordic")?;
        assert!(!recovered.quit_on_close);
        assert_eq!(recovered.drafts["design"], "unfinished");
        assert_eq!(recovered.drafts["design:thread"], "private reply");
        recovered.alerts.enabled = false;
        recovered.quit_on_close = true;
        store.save(&recovered)?;
        let saved = store.load()?;
        assert_eq!(saved.appearance, recovered.appearance);
        assert!(!saved.alerts.enabled);
        assert!(saved.quit_on_close);
        assert_eq!(saved.drafts, recovered.drafts);
        assert_eq!(saved.channel, "design");
        assert_eq!(saved.team, "work");
        Ok(())
    }
    #[test]
    fn recover_drafts_and_reject_tampering() -> Result<()> {
        let dir = tempfile::tempdir().map_err(|_| UNAVAILABLE)?;
        let path = dir.path().join("data");
        let new_store = || Store {
            manifest: crate::files::Manifest::default(),
            path: path.clone(),
            cipher: XChaCha20Poly1305::new(&XChaCha20Poly1305::generate_key(&mut OsRng)),
        };
        let mut store = new_store();
        let mut state = store.load()?;
        state.enqueue(&crate::outgoing(
            "one".into(),
            "sender".into(),
            "private".into(),
            String::new(),
        ));
        state.edit("one", "unique private draft".into());
        state.edit("two", "different".into());
        store.save(&state)?;
        state.edit("two", String::new());
        store.save(&state)?;
        let loaded = store.load()?;
        assert!(loaded.pending("one").next().is_some_and(|p| p.failed));
        assert_eq!(loaded.drafts.len(), 1);
        assert_eq!(loaded.drafts["one"], "unique private draft");
        assert!(new_store().load().is_err());
        let mut bytes = fs::read(&path).map_err(|_| CORRUPT)?;
        assert!(!String::from_utf8_lossy(&bytes).contains("unique private draft"));
        bytes[25] ^= 1;
        fs::write(&path, bytes).map_err(|_| CORRUPT)?;
        assert!(store.load().is_err());
        fs::write(&path, [0]).map_err(|_| CORRUPT)?;
        assert!(store.load().is_err());
        Ok(())
    }
    #[test]
    fn pending_isolation_and_late_error() {
        let mut state = Workspace::default();
        let mut p = crate::outgoing("a".into(), "sender".into(), "body".into(), String::new());
        state.enqueue(&p);
        assert_eq!(state.pending("b").count(), 0);
        let mut wrong = p.clone();
        wrong.channel = "b".into();
        assert!(!state.reconcile(&wrong));
        p.failed = true;
        assert!(state.reconcile(&p));
        let mut ack = p.clone();
        ack.id = "id".into();
        assert!(state.reconcile(&ack));
        assert!(!state.reconcile(&p));
        assert_eq!(state.pending("a").count(), 0);
    }
    #[test]
    fn submission_consumes_only_its_draft_and_retry_keeps_subsequent_edits() {
        let mut state = Workspace::default();
        let mut reply = crate::outgoing("a".into(), "author".into(), "body".into(), "root".into());
        state.edit("a:root", "body".into());
        state.edit("a", "parent".into());
        state.files.insert(
            "a:root".into(),
            vec![crate::Attachment::local("example".into())],
        );
        state.submit(&mut reply);
        assert_eq!(reply.files.len(), 1);
        assert!(!state.drafts.contains_key("a:root"));
        assert!(!state.files.contains_key("a:root"));
        state.edit("a:root", "later".into());
        state.enqueue(&reply);
        assert_eq!(state.drafts["a:root"], "later");
        assert_eq!(state.drafts["a"], "parent");
        assert_eq!(state.pending("a").count(), 1);
    }
    #[test]
    fn replies_never_cross_drafts_or_cache_slots() {
        let mut state = Workspace::default();
        let mut reply = crate::outgoing("a".into(), "author".into(), "body".into(), "root".into());
        state.enqueue(&reply);
        reply.id = "reply".into();
        let mut other = reply.clone();
        other.root = "other".into();
        other.id = "unrelated".into();
        assert!(!state.reconcile(&other));
        assert!(state.reconcile(&reply));
        for slot in ["a", "a:root", "a:other"] {
            state.cache(slot, &[reply.clone(), other.clone()]);
        }
        assert_eq!(state.cached("a:root").len(), 1);
        assert_eq!(state.cached("a:root")[0].id, "reply");
        state.remove_cached(&reply);
        assert!(state.cached("a:root").is_empty());
        assert_eq!(state.cached("a").len(), 1);
        assert_eq!(state.cached("a:other").len(), 1);
    }
    #[test]
    fn offline_removal_purges_only_the_affected_team() {
        let mut state = Workspace::default();
        for (id, team) in [("design", "A"), ("launch", "B"), ("peer", "")] {
            state.remember_room(id, team);
            state.cache(id, &[]);
        }
        state.cache("legacy", &[]);
        state.retain_teams(&[crate::Item {
            id: "B".into(),
            slug: "b".into(),
            name: "Beta".into(),
        }]);
        assert_eq!(state.recent.len(), 2);
        assert!(state.owners.contains_key("peer") && state.owners.contains_key("launch"));
        state.retain_rooms("B", &crate::Memberships::default());
        assert_eq!(state.recent.len(), 1);
        state.remember_room("design", "A");
        state.evict_team("A");
        assert_eq!(state.owners.len(), 1);
        assert!(state.owners.contains_key("peer"));
    }

    #[test]
    fn lost_membership_invalidates_the_room_and_threads_only() {
        let mut state = Workspace::default();
        for name in ["a", "a:t", "ab"] {
            state.cache(name, &[]);
            state.anchors.insert(name.into(), ("post".into(), 0.));
            state.edit(name, "unsent".into());
        }
        state.rewound.insert("a".into());
        state.evict_room("a");
        assert_eq!(state.recent.len(), 1);
        assert!(state.anchors.contains_key("ab"));
        assert!(!state.anchors.contains_key("a:t"));
        assert!(!state.rewound.contains("a"));
        assert_eq!(state.drafts["a:t"], "unsent");
    }
    #[test]
    fn cache_bounds_and_delete() {
        let mut state = Workspace::default();
        for channel in ["a", "b", "c", "d", "e"] {
            let mut p = crate::outgoing(channel.into(), "u".into(), "m".into(), String::new());
            p.id = "post".into();
            state.cache(channel, &vec![p.clone(); 120]);
            assert_eq!(state.cached(channel).len(), 100);
            if channel == "e" {
                state.remove_cached(&p);
                assert_eq!(state.cached(channel).len(), 0);
            }
        }
        assert_eq!(state.cached("a").len(), 0);
    }
    #[test]
    fn scopes_accounts() {
        assert_ne!(account("a", "u"), account("b", "u"));
        assert_ne!(account("a", "u"), account("a", "v"));
    }
}

#[cfg(target_os = "android")]
static DATA_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "android")]
pub fn set_data_path(path: PathBuf) {
    let _ = DATA_PATH.set(path);
    #[test]
    fn encrypted_capture_survives_draft_restart_and_pending_retry() -> crate::fixture::Test {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("account");
        let files = path.with_extension("files");
        let mut store = Store {
            manifest: crate::files::Manifest::default(),
            path,
            cipher: XChaCha20Poly1305::new(&XChaCha20Poly1305::generate_key(&mut OsRng)),
        };
        let mut state = store.load()?;
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(5, 2).write_to(&mut bytes, image::ImageFormat::Png)?;
        let file = crate::Attachment::capture(&files, bytes.into_inner(), 10_000)?;
        let data = files.join(file.capture_id().ok_or(CORRUPT)?);
        state.files.insert("room:root".into(), vec![file]);
        store.save(&state)?;
        let mut state = store.load()?;
        let mut post = crate::outgoing("room".into(), "me".into(), String::new(), "root".into());
        state.submit(&mut post);
        store.save(&state)?;
        assert!(data.exists());
        let mut state = store.load()?;
        assert!(
            state
                .pending("room")
                .any(|p| p.failed && p.files == post.files)
        );
        post.id = "confirmed".into();
        assert!(state.reconcile(&post));
        assert!(data.exists());
        store.save(&state)?;
        assert!(!data.exists());
        Ok(())
    }
}
