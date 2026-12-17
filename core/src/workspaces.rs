//! Device-wide connection profiles and named views. Credentials, service
//! addresses and verified user IDs are never editable fields of this model.
//!
//! The first profile covers the vault. Each profile's own row is its built-in
//! view of all members, with optional narrower, overlapping views below it.
mod edit;
mod store;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
pub use store::Device;

pub const ALL: &str = "all";
const INVALID: &str = "This workspace contains an invalid account or view";
const MISSING: &str = "The selected workspace no longer exists";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub accounts: Vec<String>,
    focus: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub group: Group,
    pub views: Vec<Group>,
    view: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Saved")]
pub struct Layout {
    version: u8,
    profiles: Vec<Profile>,
    aliases: BTreeMap<String, String>,
    active: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u8,
    profiles: Vec<Profile>,
    aliases: BTreeMap<String, String>,
    active: String,
}

impl TryFrom<Saved> for Layout {
    type Error = &'static str;
    fn try_from(data: Saved) -> Result<Self> {
        if data.version != 1 {
            return Err("Unsupported workspace layout version");
        }
        let layout = Self {
            version: data.version,
            profiles: data.profiles,
            aliases: data.aliases,
            active: data.active,
        };
        let all = layout.profiles.first().ok_or(INVALID)?;
        layout.validate(&all.group.accounts)?;
        Ok(layout)
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Plan {
    pub disconnect: Vec<String>,
    pub connect: Vec<String>,
    pub keep: Vec<String>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            version: 1,
            profiles: vec![Profile::new(Group {
                id: ALL.into(),
                name: "All accounts".into(),
                accounts: Vec::new(),
                focus: String::new(),
            })],
            aliases: BTreeMap::new(),
            active: ALL.into(),
        }
    }
}

impl Group {
    fn new(name: &str, accounts: Vec<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: name.trim().into(),
            accounts,
            focus: String::new(),
        }
    }
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.accounts.iter().any(|key| key == id)
    }
    #[must_use]
    pub fn focused(&self) -> Option<&str> {
        if self.focus.is_empty() {
            self.accounts.first().map(String::as_str)
        } else {
            Some(&self.focus)
        }
    }
    fn prune(&mut self, keep: impl Fn(&str) -> bool) {
        self.accounts.retain(|id| keep(id));
        if !self.contains(&self.focus) {
            self.focus.clear();
        }
    }
}

impl Profile {
    fn new(group: Group) -> Self {
        Self {
            view: group.id.clone(),
            group,
            views: vec![],
        }
    }

    pub fn groups(&self) -> impl Iterator<Item = &Group> {
        std::iter::once(&self.group).chain(&self.views)
    }

    #[must_use]
    pub fn current(&self) -> &Group {
        self.views
            .iter()
            .find(|row| row.id == self.view)
            .unwrap_or(&self.group)
    }

    fn prune(&mut self, keys: &[String]) {
        self.group.prune(|id| keys.iter().any(|k| k == id));
        for row in &mut self.views {
            row.prune(|id| self.group.contains(id));
        }
        self.views.retain(|v| !v.accounts.is_empty());
        if self.current().id != self.view {
            self.view.clone_from(&self.group.id);
        }
    }
}

impl Layout {
    #[must_use]
    pub fn profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.group.id == self.active)
            .unwrap_or(&self.profiles[0])
    }
    #[must_use]
    pub fn current(&self) -> &Group {
        self.profile().current()
    }
    #[must_use]
    pub fn group(&self, id: &str) -> Option<&Group> {
        self.profiles
            .iter()
            .flat_map(Profile::groups)
            .find(|row| row.id == id)
    }
    #[must_use]
    pub fn alias(&self, key: &str) -> Option<&str> {
        self.aliases.get(key).map(String::as_str)
    }
    #[must_use]
    pub fn keys(&self) -> &[String] {
        &self.profiles[0].group.accounts
    }

    /// Keep a damaged vault entry in its original groups until a complete
    /// read or explicit removal confirms that it really has gone away.
    pub fn reconcile(&mut self, keys: &[String], complete: bool) {
        if complete {
            self.aliases.retain(|key, _| keys.contains(key));
            for p in &mut self.profiles {
                p.prune(keys);
            }
            self.profiles
                .retain(|p| p.group.id == ALL || !p.group.accounts.is_empty());
            if !self.profiles.iter().any(|p| p.group.id == self.active) {
                self.active = ALL.into();
            }
        }
        for key in keys {
            if !self.profiles[0].group.contains(key) {
                self.profiles[0].group.accounts.push(key.clone());
            }
        }
    }

    pub fn register(&mut self, key: &str) {
        if self.profiles[0].group.contains(key) {
            return;
        }
        self.profiles[0].group.accounts.push(key.into());
        if let Some(profile) = self.profiles.iter_mut().find(|p| p.group.id == self.active) {
            if profile.group.id != ALL {
                profile.group.accounts.push(key.into());
            }
            if let Some(view) = profile.views.iter_mut().find(|v| v.id == profile.view) {
                view.accounts.push(key.into());
            }
        }
    }
    pub fn forget(&mut self, key: &str) {
        let keys = self
            .keys()
            .iter()
            .filter(|id| id.as_str() != key)
            .cloned()
            .collect::<Vec<_>>();
        self.reconcile(&keys, true);
    }

    /// Select a view or return to its profile's inclusive view. No credentials
    /// or sessions need to be recreated for a change within one profile.
    ///
    /// # Errors
    /// The view ID is not in this layout.
    pub fn select(&mut self, id: &str) -> Result<()> {
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.groups().any(|g| g.id == id))
            .ok_or(MISSING)?;
        self.active.clone_from(&profile.group.id);
        id.clone_into(&mut profile.view);
        Ok(())
    }
    /// Surface a notification's source even if the current view excludes it.
    /// This operation never activates another connection profile.
    pub fn reveal(&mut self, key: &str) -> bool {
        let Some(profile) = self.profiles.iter_mut().find(|p| p.group.id == self.active) else {
            return false;
        };
        if !profile.group.contains(key) {
            return false;
        }
        if !profile.current().contains(key) {
            profile.view.clone_from(&profile.group.id);
        }
        let row = profile
            .views
            .iter_mut()
            .find(|v| v.id == profile.view)
            .unwrap_or(&mut profile.group);
        if row.id != ALL {
            key.clone_into(&mut row.focus);
        }
        true
    }
    #[must_use]
    pub fn views_for(&self, key: &str) -> Vec<String> {
        self.profiles
            .iter()
            .flat_map(Profile::groups)
            .filter(|g| g.contains(key))
            .map(|g| g.id.clone())
            .collect()
    }
    #[must_use]
    pub fn plan(&self, open: &[String]) -> Plan {
        let group = &self.profile().group;
        let mut plan = Plan::default();
        for id in open {
            if group.contains(id) {
                plan.keep.push(id.clone());
            } else {
                plan.disconnect.push(id.clone());
            }
        }
        plan.connect.extend(
            group
                .accounts
                .iter()
                .filter(|key| !open.contains(key))
                .cloned(),
        );
        plan
    }
}

fn valid_name(name: &str) -> bool {
    name.trim() == name
        && !name.is_empty()
        && name.chars().count() <= 64
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

impl Layout {
    /// Check a staged edit against the known identities before replacing the
    /// live catalog. The only empty group allowed is an entirely empty vault.
    ///
    /// # Errors
    /// A name, parent, account, active selection or membership is invalid.
    pub fn validate(&self, known: &[String]) -> Result<()> {
        if self.profiles.first().is_none_or(|p| p.group.id != ALL)
            || self.keys().len() != known.len()
            || !self.profiles.iter().any(|p| p.group.id == self.active)
        {
            return Err(INVALID);
        }
        let mut ids = HashSet::new();
        for profile in &self.profiles {
            if profile.current().id != profile.view {
                return Err(MISSING);
            }
            for row in profile.groups() {
                if !valid_name(&row.name) {
                    return Err("Use a workspace name of 1 to 64 characters");
                }
                if row.accounts.is_empty() && !(row.id == ALL && known.is_empty()) {
                    return Err("Select at least one account for each profile and view");
                }
                let allowed = if row.id == profile.group.id {
                    known
                } else {
                    &profile.group.accounts
                };
                let mut unique = HashSet::new();
                if row.id.is_empty()
                    || row.id.len() > 64
                    || !row.id.bytes().all(|b| b.is_ascii_alphanumeric())
                    || !ids.insert(&row.id)
                    || row
                        .accounts
                        .iter()
                        .any(|key| !allowed.contains(key) || !unique.insert(key))
                    || (!row.focus.is_empty() && !row.contains(&row.focus))
                {
                    return Err(INVALID);
                }
            }
        }
        if self
            .aliases
            .iter()
            .any(|(key, name)| !known.contains(key) || !valid_name(name))
        {
            return Err("Choose a valid account alias of up to 64 characters");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
