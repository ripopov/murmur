//! Account-specific appearance choices. Mode changes never overwrite a palette.
mod exchange;
mod rgb;
pub mod server;
mod typography;
pub use rgb::Rgb;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
pub use typography::{Bubble, Face, Layout, Typography};

type Schemes = BTreeMap<String, Scheme>;
static BUILTINS: LazyLock<Schemes> = LazyLock::new(|| {
    serde_json::from_str(include_str!("appearance/schemes.json")).expect("bundled palettes")
});
const DARK: &str = "murmur-dark";
const LIGHT: &str = "murmur-light";
const MAX_CUSTOM: usize = 128;
const MAX_DATA: usize = 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Dark,
    Light,
    System,
}

impl Mode {
    #[must_use]
    pub const fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::Dark => true,
            Self::Light => false,
            Self::System => system_dark,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Colors {
    pub window: Rgb,
    pub surface: Rgb,
    pub header: Rgb,
    pub header_text: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub placeholder: Rgb,
    pub link: Rgb,
    pub accent: Rgb,
    pub accent_text: Rgb,
    pub divider: Rgb,
    pub avatar: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub background: Rgb,
    pub incoming: Rgb,
    pub outgoing: Rgb,
    pub pattern_opacity: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub name: String,
    pub dark: bool,
    pub colors: Colors,
    pub chat: Chat,
}

impl Scheme {
    fn validate(&mut self) -> crate::Result<()> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty()
            || self.name.encode_utf16().count() > 100
            || self.name.chars().any(char::is_control)
        {
            return Err("Choose a palette name between 1 and 100 characters.");
        }
        if !(0.0..=1.0).contains(&self.chat.pattern_opacity) {
            return Err("Pattern opacity must be between 0 and 1.");
        }
        Ok(())
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub follow_server: bool,
    pub workspace: WorkspaceLayout,
    pub typography: Typography,
    pub layout: Layout,
    dark: String,
    light: String,
    custom: Arc<Schemes>,
}

impl Settings {
    /// Resolve by class at paint time. A removed or reclassified palette
    /// must never make the other mode take over.
    #[must_use]
    pub fn selected(&self, dark: bool) -> (&str, &Scheme) {
        let id = if dark { &self.dark } else { &self.light };
        let fallback = if dark { DARK } else { LIGHT };
        self.get(id)
            .filter(|p| p.dark == dark)
            .map_or_else(|| (fallback, &BUILTINS[fallback]), |p| (id.as_str(), p))
    }
    #[must_use]
    pub fn resolve(&self, system_dark: bool) -> (&str, &Scheme) {
        self.selected(self.mode.dark(system_dark))
    }
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Scheme> {
        self.custom.get(id).or_else(|| BUILTINS.get(id))
    }
    #[must_use]
    pub fn choices(&self, dark: bool) -> Vec<(&str, &Scheme)> {
        let mut choices: Vec<_> = BUILTINS
            .keys()
            .chain(self.custom.keys().filter(|id| !BUILTINS.contains_key(*id)))
            .filter_map(|id| {
                self.get(id)
                    .filter(|p| p.dark == dark)
                    .map(|p| (id.as_str(), p))
            })
            .collect();
        choices.sort_by_cached_key(|(id, p)| (!id.starts_with("murmur-"), p.name.to_lowercase()));
        choices
    }
    /// # Errors
    /// Returns an error if the requested palette is missing.
    pub fn select(&mut self, id: &str) -> crate::Result<()> {
        let p = self.get(id).ok_or("That palette is no longer available.")?;
        let slot = if p.dark {
            &mut self.dark
        } else {
            &mut self.light
        };
        id.clone_into(slot);
        Ok(())
    }
    #[must_use]
    pub fn customized(&self, id: &str) -> bool {
        self.custom.contains_key(id)
    }
    /// # Errors
    /// Rejects invalid entries or a full catalog without changing the saved colors.
    pub fn edit(&mut self, id: &str, mut scheme: Scheme) -> crate::Result<()> {
        if !valid_id(id) {
            return Err("Invalid palette identifier.");
        }
        if !self.customized(id) && self.custom.len() >= MAX_CUSTOM {
            return Err("Remove a custom palette before adding another.");
        }
        scheme.validate()?;
        Arc::make_mut(&mut self.custom).insert(id.to_owned(), scheme);
        Ok(())
    }
    pub fn remove(&mut self, id: &str) {
        Arc::make_mut(&mut self.custom).remove(id);
        if self.get(id).is_none() {
            if self.light == id {
                self.light.clear();
            }
            if self.dark == id {
                self.dark.clear();
            }
        }
    }

    /// Export only the override catalog in `MatterLeast` version 1 format.
    #[must_use]
    pub fn export(&self) -> String {
        serde_json::json!({"version":1,"schemes":self.custom}).to_string()
    }
    /// Validate the complete file before committing any changes to the draft.
    ///
    /// # Errors
    /// Rejects malformed, oversized or incompatible catalogs.
    pub fn import(&mut self, json: &str) -> crate::Result<usize> {
        const INVALID: &str = "Choose a version 1 palette catalog with valid colors.";
        #[derive(Deserialize)]
        struct Catalog {
            version: u8,
            schemes: Schemes,
        }
        if json.len() > MAX_DATA {
            return Err("The palette catalog exceeds 1 MiB.");
        }
        let data: Catalog = serde_json::from_str(json).map_err(|_| INVALID)?;
        if data.version != 1 || data.schemes.is_empty() {
            return Err(INVALID);
        }
        let count = data.schemes.len();
        let mut updated = self.clone();
        for (id, scheme) in data.schemes {
            updated.edit(&id, scheme)?;
        }
        self.custom = updated.custom;
        Ok(count)
    }
}

fn valid_id(id: &str) -> bool {
    (BUILTINS.contains_key(id) && !id.starts_with("murmur-"))
        || id.strip_prefix("custom-").is_some_and(|s| {
            (1..=64).contains(&s.len())
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
}

#[cfg(test)]
mod tests;
/// Density of the desktop workspace, independent of the message layout.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum WorkspaceLayout {
    #[default]
    Auto,
    Standard,
    Compact,
}

impl WorkspaceLayout {
    /// Allow a channel, the sidebar and a 460 px thread to fit side by side
    /// in automatic mode. A manually selected layout still respects the
    /// minimum window size needed for the controls.
    #[must_use]
    pub fn standard(self, width: f32, height: f32) -> bool {
        height >= 600.
            && match self {
                Self::Auto => width >= 1180.,
                Self::Standard => width >= 860.,
                Self::Compact => false,
            }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Standard,
            Self::Standard => Self::Compact,
            Self::Compact => Self::Auto,
        }
    }
}

#[cfg(test)]
mod workspace_tests {
    use super::*;
    #[test]
    fn desktop_layout_respects_the_user_and_available_space() -> crate::fixture::Test {
        let old: Settings = serde_json::from_str("{}")?;
        assert_eq!(old.workspace, WorkspaceLayout::Auto);
        let auto = old.workspace;
        assert!(auto.standard(1280., 800.));
        assert!(!auto.standard(960., 680.));
        assert!(!auto.standard(1366., 590.));
        let mut settings = old;
        settings.workspace = auto.next();
        assert_eq!(settings.workspace, WorkspaceLayout::Standard);
        assert!(settings.workspace.standard(960., 680.));
        assert!(!settings.workspace.standard(640., 700.));
        assert_eq!(
            serde_json::from_str::<Settings>(&serde_json::to_string(&settings)?)?,
            settings
        );
        let dense = settings.workspace.next();
        assert!(!dense.standard(1800., 1000.));
        assert_eq!(dense.next(), auto);
        Ok(())
    }
}
