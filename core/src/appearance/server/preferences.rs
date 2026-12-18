use super::{Policy, Theme};
use crate::{Result, Session, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use uuid::Uuid;

const PATH: &str = "users/me/preferences";
const STALE: &str = "Themes changed on another client. Reopen the theme panel before saving.";
const INCOMPLETE: &str = "Some theme changes could not be confirmed. Refresh before trying again.";
const LOCKED: &str = "Your server does not allow this theme change.";
const INVALID: &str = "Could not read the theme preferences. Changes are disabled.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Team(String),
    Inherit(String),
    Everywhere,
}

/// A fresh pair of client policy and per-user settings from the same session.
pub struct Snapshot {
    pub policy: Policy,
    pub themes: Themes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Themes {
    entries: BTreeMap<String, Theme>,
    complete: bool,
}

impl Themes {
    pub(crate) fn read(rows: &Value, user: &str) -> Self {
        let mut themes = Self::default();
        let Some(items) = rows.as_array() else {
            return themes;
        };
        themes.complete = true;
        for row in items {
            if row["user_id"] != user || row["category"] != "theme" {
                continue;
            }
            let team = row["name"].as_str();
            let theme = row["value"].as_str().and_then(|v| Theme::parse(v).ok());
            if let (Some(key), Some(t)) = (team, theme)
                && (key.is_empty() || team_id(key))
                && themes.entries.len() < 1024
                && themes.entries.insert(key.to_owned(), t).is_none()
            {
                continue;
            }
            themes.complete = false;
        }
        themes
    }
    #[must_use]
    pub const fn complete(&self) -> bool {
        self.complete
    }
    #[must_use]
    pub fn has_override(&self, team: &str) -> bool {
        !team.is_empty() && self.entries.contains_key(team)
    }
    #[must_use]
    pub fn overrides(&self) -> usize {
        self.entries.len() - usize::from(self.entries.contains_key(""))
    }
    #[must_use]
    pub fn resolve(&self, team: &str, policy: &Policy) -> &Theme {
        self.entries
            .get(team)
            .or_else(|| self.entries.get(""))
            .unwrap_or(policy.default)
    }
    /// # Errors
    /// Never queue a write from a partial snapshot or for an invalid team.
    pub fn change(&self, user: &str, scope: Scope, theme: Theme) -> Result<Change> {
        if !self.complete || user.is_empty() {
            return Err(INVALID);
        }
        match &scope {
            Scope::Team(t) | Scope::Inherit(t) if !team_id(t) => return Err("Select a team."),
            Scope::Inherit(t) if !self.has_override(t) => {
                return Err("The team already follows the default.");
            }
            _ => {}
        }
        Ok(Change {
            id: Uuid::new_v4(),
            user: user.to_owned(),
            scope,
            theme,
            expected: self.clone(),
        })
    }
}

fn team_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|c| c.is_ascii_alphanumeric())
}

pub struct Change {
    pub id: Uuid,
    user: String,
    scope: Scope,
    theme: Theme,
    expected: Themes,
}

impl Change {
    pub(crate) fn apply(&self, session: &Session) -> Result<Themes> {
        if self.user != session.me {
            return Err(LOCKED);
        }
        let policy = session.theme_policy()?;
        if !policy.enabled
            || (!matches!(self.scope, Scope::Inherit(_)) && !policy.allows(&self.theme))
        {
            return Err(LOCKED);
        }
        let mut snapshot = session.current_themes()?;
        let (target, write, remove) = match &self.scope {
            Scope::Everywhere => (
                "",
                true,
                snapshot
                    .entries
                    .keys()
                    .filter(|t| !t.is_empty())
                    .cloned()
                    .collect(),
            ),
            Scope::Team(t) => (t.as_str(), true, Vec::new()),
            Scope::Inherit(t) => (t.as_str(), false, vec![t.clone()]),
        };
        // A change elsewhere must not invalidate an independent team edit.
        if (target.is_empty() && snapshot != self.expected)
            || snapshot.entries.get(target) != self.expected.entries.get(target)
            || snapshot.entries.get("") != self.expected.entries.get("")
        {
            return Err(STALE);
        }
        let row = |team: &str, theme: &Theme| json!({"user_id":self.user,"category":"theme","name":team,"value":theme.json()});
        if write && snapshot.entries.get(target) != Some(&self.theme) {
            response(
                session
                    .request(Method::PUT, PATH)
                    .json(&[row(target, &self.theme)]),
            )?;
            snapshot
                .entries
                .insert(target.to_owned(), self.theme.clone());
            snapshot = session.verify_themes(&snapshot)?;
        }
        // Mattermost accepts at most 100 deletions at a time. Re-read after
        // every write so a concurrent change prevents subsequent deletions.
        for batch in remove.chunks(100) {
            let rows = batch
                .iter()
                .map(|t| row(t, &snapshot.entries[t]))
                .collect::<Vec<_>>();
            response(
                session
                    .request(Method::POST, "users/me/preferences/delete")
                    .json(&rows),
            )
            .map_err(|_| INCOMPLETE)?;
            for team in batch {
                snapshot.entries.remove(team);
            }
            snapshot = session.verify_themes(&snapshot)?;
        }
        Ok(snapshot)
    }
}

impl Session {
    fn theme_policy(&self) -> Result<Policy> {
        let config = response(self.get("config/client?format=old"))?;
        if !config.is_object() {
            return Err(INVALID);
        }
        Ok(Policy::parse(&config))
    }

    pub(crate) fn theme_snapshot(&self) -> Result<Snapshot> {
        Ok(Snapshot {
            policy: self.theme_policy()?,
            themes: self.current_themes()?,
        })
    }

    fn current_themes(&self) -> Result<Themes> {
        let themes = Themes::read(&response(self.get(PATH))?, &self.me);
        themes.complete.then_some(themes).ok_or(INVALID)
    }
    fn verify_themes(&self, expected: &Themes) -> Result<Themes> {
        self.current_themes()
            .ok()
            .filter(|t| t == expected)
            .ok_or(INCOMPLETE)
    }
}
