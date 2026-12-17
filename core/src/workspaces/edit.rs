//! Mutate a staged copy. Empty intermediate selections are allowed until Save.
use super::{ALL, Group, Layout, Profile};

const fn shift<T>(items: &mut [T], index: usize, up: bool, start: usize) {
    if index < start || index >= items.len() {
        return;
    }
    if up && index > start {
        items.swap(index, index - 1);
    } else if !up && index + 1 < items.len() {
        items.swap(index, index + 1);
    }
}
fn toggle(row: &mut Group, key: &str) {
    if row.contains(key) {
        row.prune(|id| id != key);
    } else {
        row.accounts.push(key.to_owned());
    }
}

impl Layout {
    #[must_use]
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }
    pub(super) fn group_mut(&mut self, id: &str) -> Option<&mut Group> {
        self.profiles
            .iter_mut()
            .flat_map(|p| std::iter::once(&mut p.group).chain(&mut p.views))
            .find(|g| g.id == id)
    }

    pub fn rename(&mut self, id: &str, name: &str) {
        if let Some(row) = self.group_mut(id) {
            name.trim().clone_into(&mut row.name);
        }
    }
    pub fn set_alias(&mut self, key: &str, name: &str) {
        if !self.profiles[0].group.contains(key) {
            return;
        }
        if name.trim().is_empty() {
            self.aliases.remove(key);
        } else {
            self.aliases.insert(key.to_owned(), name.trim().to_owned());
        }
    }
    pub fn add_profile(&mut self, name: &str) -> String {
        let group = Group::new(name, self.keys().to_vec());
        let id = group.id.clone();
        self.profiles.push(Profile::new(group));
        id
    }
    pub fn add_view(&mut self, profile: &str, name: &str) -> Option<String> {
        let row = self.profiles.iter_mut().find(|p| p.group.id == profile)?;
        let view = Group::new(name, row.group.accounts.clone());
        let id = view.id.clone();
        row.views.push(view);
        Some(id)
    }
    pub fn remove(&mut self, id: &str) {
        if id == ALL {
            return;
        }
        self.profiles.retain(|p| p.group.id != id);
        if self.active == id {
            self.active = ALL.into();
        }
        for profile in &mut self.profiles {
            profile.views.retain(|v| v.id != id);
            if profile.view == id {
                profile.view.clone_from(&profile.group.id);
            }
        }
    }
    pub fn toggle_account(&mut self, id: &str, key: &str) {
        if id == ALL || !self.profiles[0].group.contains(key) {
            return;
        }
        for profile in &mut self.profiles {
            if profile.group.id == id {
                toggle(&mut profile.group, key);
                for view in &mut profile.views {
                    view.prune(|k| profile.group.contains(k));
                }
                return;
            }
            if profile.group.contains(key)
                && let Some(view) = profile.views.iter_mut().find(|v| v.id == id)
            {
                toggle(view, key);
                return;
            }
        }
    }
    pub fn move_account(&mut self, id: &str, key: &str, up: bool) {
        if let Some(row) = self.group_mut(id)
            && let Some(index) = row.accounts.iter().position(|k| k == key)
        {
            shift(&mut row.accounts, index, up, 0);
        }
    }
    pub fn move_group(&mut self, id: &str, up: bool) {
        if let Some(index) = self.profiles.iter().position(|p| p.group.id == id) {
            shift(&mut self.profiles, index, up, 1);
        } else {
            for p in &mut self.profiles {
                if let Some(index) = p.views.iter().position(|g| g.id == id) {
                    shift(&mut p.views, index, up, 0);
                    break;
                }
            }
        }
    }
}
