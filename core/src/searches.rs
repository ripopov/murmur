//! Account-local search bookmarks. Use the same preference key and JSON wire
//! format as `MatterLeast` so a rename from either client replaces the same row.
use crate::{Command, Event, Result, Session, field, response};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

const CATEGORY: &str = "matterleast_saved_searches";
const FILES: &str = "murmur_file_searches";
fn category(key: &str) -> &'static str {
    if key.starts_with("f-") {
        FILES
    } else {
        CATEGORY
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedSearch {
    pub name: String,
    pub terms: String,
    #[serde(rename = "teamId")]
    pub team: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<crate::file_search::Kind>,
}

impl SavedSearch {
    fn normalized(mut self) -> Result<Self> {
        self.terms = self.terms.trim().into();
        self.name = self.name.trim().into();
        if self.terms.is_empty() || self.name.is_empty() {
            return Err("Enter a name and a search query");
        }
        if !self.team.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return Err("Invalid team");
        }
        if json!(&self).to_string().encode_utf16().count() > 20_000 {
            return Err("Search is too long to save");
        }
        Ok(self)
    }
    #[must_use]
    pub fn id(&self) -> String {
        if let Some(kind) = self.files {
            let hash = Sha256::digest(json!([self.team, self.terms, kind]).to_string());
            // The preference name must fit Mattermost’s 32-character limit.
            return format!("f-{}", &format!("{hash:x}")[..30]);
        }
        let hash = Sha256::digest(json!([self.team, self.terms]).to_string());
        format!("{hash:x}")[..32].to_owned()
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Searches {
    entries: Vec<SavedSearch>,
    #[serde(default)]
    recent: Vec<SavedSearch>,
    pending: BTreeMap<String, Option<SavedSearch>>,
}

#[derive(Clone)]
pub struct SearchWrite(String, Option<SavedSearch>);

pub struct Preferences {
    pub themes: crate::appearance::server::Themes,
    pub sync_drafts: bool,
    pub direct: crate::direct::Settings,
    searches: Vec<SavedSearch>,
    pub flagged: HashSet<String>,
}

impl Preferences {
    fn parse(rows: &Value, user: &str) -> Result<Self> {
        let mut searches = Vec::new();
        let mut sync_drafts = true;
        let mut direct = crate::direct::Settings::default();
        let mut flagged = HashSet::new();
        for row in rows.as_array().ok_or("Malformed preferences")? {
            if row["user_id"] != user {
                continue;
            }
            let key = field(row, "name");
            direct.record(
                row["category"].as_str().unwrap_or_default(),
                &key,
                row["value"].as_str().unwrap_or_default(),
            );
            match row["category"].as_str() {
                Some("advanced_settings") if key == "sync_drafts" => {
                    sync_drafts = row["value"] == "true";
                }
                Some("flagged_post") if row["value"] == "true" => {
                    flagged.insert(key);
                }
                Some(CATEGORY | FILES) if row["category"] == category(&key) => {
                    let Some(entry) = row["value"]
                        .as_str()
                        .and_then(|s| serde_json::from_str::<SavedSearch>(s).ok())
                        .and_then(|s| s.normalized().ok())
                        .filter(|s| s.id() == key)
                    else {
                        continue;
                    };
                    searches.push(entry);
                }
                _ => {}
            }
        }
        Ok(Self {
            themes: crate::appearance::server::Themes::read(rows, user),
            sync_drafts,
            direct,
            searches,
            flagged,
        })
    }
}
impl Searches {
    #[must_use]
    pub fn recent(&self) -> &[SavedSearch] {
        &self.recent
    }
    pub fn remember(&mut self, mut row: SavedSearch) {
        row.name.clear();
        row.terms = row.terms.trim().into();
        if row.terms.is_empty() || row.terms.len() > 4096 {
            return;
        }
        self.recent.retain(|entry| *entry != row);
        self.recent.insert(0, row);
        self.recent.truncate(20);
    }
    pub fn clear_history(&mut self) {
        self.recent.clear();
    }
    pub fn forget_recent(&mut self, row: &SavedSearch) {
        self.recent.retain(|e| e != row);
    }
    #[must_use]
    pub fn entries(&self) -> &[SavedSearch] {
        &self.entries
    }
    fn replace(&mut self, key: &str, next: Option<SavedSearch>) {
        if let Some(i) = self.entries.iter().position(|row| row.id() == key) {
            if let Some(row) = next {
                self.entries[i] = row;
            } else {
                self.entries.remove(i);
            }
        } else if let Some(row) = next {
            self.entries.push(row);
        }
    }
    /// Insert or rename a query in the local workspace.
    ///
    /// # Errors
    /// Returns an error for blank fields, invalid team IDs or oversized values.
    pub fn save(&mut self, row: SavedSearch) -> Result<Option<Command>> {
        let row = row.normalized()?;
        if self.entries.contains(&row) {
            return Ok(None);
        }
        let key = row.id();
        Ok(Some(self.queue(key, Some(row))))
    }
    pub fn remove(&mut self, row: &SavedSearch) -> Option<Command> {
        self.entries
            .contains(row)
            .then(|| self.queue(row.id(), None))
    }
    fn queue(&mut self, key: String, change: Option<SavedSearch>) -> Command {
        self.replace(&key, change.clone());
        self.pending.insert(key.clone(), change.clone());
        Command::WriteSearch(SearchWrite(key, change))
    }
    pub fn retry(&self) -> impl Iterator<Item = Command> + '_ {
        self.pending
            .iter()
            .map(|(k, v)| Command::WriteSearch(SearchWrite(k.clone(), v.clone())))
    }
    pub fn acknowledge(&mut self, SearchWrite(key, value): SearchWrite) {
        if self.pending.get(&key) == Some(&value) {
            self.pending.remove(&key);
        }
    }
    pub fn refresh(&mut self, preferences: Preferences) -> HashSet<String> {
        self.entries = preferences.searches;
        for (key, value) in self.pending.clone() {
            self.replace(&key, value);
        }
        preferences.flagged
    }
}
impl Session {
    pub(super) fn write_search(&self, write: SearchWrite) -> Result<Event> {
        let (method, path) = if write.1.is_some() {
            (Method::PUT, "users/me/preferences")
        } else {
            (Method::POST, "users/me/preferences/delete")
        };
        let value = write
            .1
            .as_ref()
            .map_or_else(String::new, |row| json!(row).to_string());
        let body =
            json!([{"category":category(&write.0),"user_id":self.me,"name":write.0,"value":value}]);
        response(self.request(method, path).json(&body))
            .map_err(|_| "Search change pending. Retry sync when connected.")?;
        Ok(Event::SearchWritten(write))
    }
    pub(super) fn preferences(&self) -> Result<Event> {
        Ok(Event::Preferences(Preferences::parse(
            &response(self.get("users/me/preferences"))?,
            &self.me,
        )?))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    fn row(name: &str, team: &str) -> SavedSearch {
        SavedSearch {
            name: name.into(),
            files: None,
            terms: "from:user".into(),
            team: team.into(),
        }
    }
    fn snapshot(row: &SavedSearch) -> Result<Preferences> {
        Preferences::parse(
            &json!([
                {"category":CATEGORY,"user_id":"me","name":row.id(),"value":json!(row).to_string()},
                {"category":CATEGORY,"user_id":"me","name":"wrong","value":json!(row).to_string()},
                {"category":CATEGORY,"user_id":"other","name":row.id(),"value":json!(row).to_string()},
                {"category":"flagged_post","user_id":"me","name":"x","value":"true"},
                {"category":"other","user_id":"me"}
            ]),
            "me",
        )
    }
    #[test]
    fn round_trip_and_isolation() -> Result<()> {
        let mut a = Searches::default();
        let mut b = Searches::default();
        let first = row("My posts", "team");
        let mut padded = first.clone();
        padded.terms = "  from:user ".into();
        a.save(padded)?;
        assert!(a.save(first.clone())?.is_none());
        a.save(row("All teams", ""))?;
        a.save(row("Renamed", "team"))?;
        b.save(first.clone())?;
        let restored: Searches = serde_json::from_value(json!(&a)).map_err(|_| "bad search")?;
        assert_eq!(restored.entries().len(), 2);
        assert_eq!(restored.entries()[0].id(), first.id());
        assert_eq!(restored.entries()[0].name, "Renamed");
        assert_eq!(restored.retry().count(), 2);
        assert!(b.remove(&first).is_some());
        assert!(b.remove(&first).is_none());
        assert_eq!(a.entries().len(), 2);
        assert!(a.save(row(" ", "")).is_err());
        assert!(a.save(row("name", "../")).is_err());
        assert!(a.save(row(&"🍓".repeat(10_000), "")).is_err());
        Ok(())
    }
    #[test]
    fn file_filters_and_local_history_do_not_change_matterleast_bookmarks() -> Result<()> {
        let text = row("My posts", "t");
        let mut files = text.clone();
        files.files = Some(crate::file_search::Kind::Documents);
        assert!(json!(text).get("files").is_none());
        assert_ne!(files.id(), text.id());
        assert_eq!(files.id().len(), 32);
        let mut searches = Searches::default();
        for n in 0..30 {
            searches.remember(row("a", &format!("team{n}")));
        }
        searches.remember(files.clone());
        searches.remember(text);
        searches.remember(files.clone());
        assert_eq!(searches.recent().len(), 20);
        assert_eq!(searches.recent()[0].id(), files.id());
        let mut state: Searches = serde_json::from_value(json!(searches)).map_err(|_| "history")?;
        state.refresh(Preferences::parse(&json!([
            {"category":FILES,"user_id":"me","name":files.id(),"value":json!(files).to_string()},
            {"category":CATEGORY,"user_id":"me","name":files.id(),"value":json!(files).to_string()}
        ]),"me")?);
        assert_eq!(state.entries().len(), 1);
        assert_eq!(state.entries()[0].id(), files.id());
        state.forget_recent(&searches.recent()[0]);
        assert_eq!(state.recent().len(), 19);
        state.clear_history();
        assert_eq!(state.recent().len(), 0);
        assert_eq!(state.entries().len(), 1);
        Ok(())
    }
    #[test]
    fn older_ack_and_snapshot_cannot_undo_delete() -> Result<()> {
        let mut state = Searches::default();
        let first = row("Old", "team");
        assert!(state.refresh(snapshot(&first)?).contains("x"));
        assert_eq!(state.entries().len(), 1);
        let new = row("New", "team");
        let Some(Command::WriteSearch(rename)) = state.save(new.clone())? else {
            return Err("rename");
        };
        state.refresh(snapshot(&first)?);
        assert!(state.entries() == [new.clone()]);
        let Some(Command::WriteSearch(delete)) = state.remove(&new) else {
            return Err("delete");
        };
        state.acknowledge(rename);
        state.refresh(snapshot(&first)?);
        assert!(state.entries().is_empty());
        state.acknowledge(delete);
        assert_eq!(state.retry().count(), 0);
        Ok(())
    }
    pub fn exercise(s: &Session, team: &str) -> Result<()> {
        let mut state = Searches::default();
        let mut row = row("My posts", team);
        for kind in [None, Some(crate::file_search::Kind::Documents)] {
            row.files = kind;
            let cmd = state.save(row.clone())?.ok_or("save")?;
            let Event::SearchWritten(ack) = s.execute(cmd)? else {
                return Err("write");
            };
            state.acknowledge(ack);
            let Event::Preferences(data) = s.execute(Command::Preferences)? else {
                return Err("fetch");
            };
            assert!(data.searches.contains(&row));
            s.execute(state.remove(&row).ok_or("delete")?)?;
            let Event::Preferences(data) = s.execute(Command::Preferences)? else {
                return Err("fetch");
            };
            assert!(!data.searches.contains(&row));
        }
        Ok(())
    }
}
