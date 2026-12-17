//! The OS vault contains both the account index and separate login secrets.
//! Serialize read-modify-write operations across concurrent session workers.
use super::{Login, Result, Session, storage::account};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
const ERROR: &str = "Could not access the account vault";

fn entry(id: &str) -> Result<keyring::Entry> {
    keyring::Entry::new("murmur-session", id).map_err(|_| ERROR)
}
fn index() -> Result<Vec<String>> {
    match entry("accounts")?.get_password() {
        Ok(raw) => serde_json::from_str(&raw).map_err(|_| ERROR),
        Err(keyring::Error::NoEntry) => Ok(Vec::new()),
        Err(_) => Err(ERROR),
    }
}
fn update(keys: &[String]) -> Result<()> {
    entry("accounts")?
        .set_password(&serde_json::to_string(keys).map_err(|_| ERROR)?)
        .map_err(|_| ERROR)
}
fn login(raw: &str) -> Option<Login> {
    let (base, token) = raw.split_once('\n')?;
    Some(Login {
        server: base.into(),
        user: String::new(),
        code: String::new(),
        secret: token.into(),
    })
}
/// Load sessions on a background worker. Tokens never appear in display labels.
#[must_use]
pub fn saved_sessions() -> Vec<Login> {
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Ok(keys) = index() else { return Vec::new() };
    let mut entries: Vec<_> = keys
        .iter()
        .filter_map(|id| login(&entry(id).ok()?.get_password().ok()?))
        .collect();
    if entries.is_empty()
        && let Ok(raw) = super::vault().and_then(|e| e.get_password())
        && let Some(old) = login(&raw)
    {
        entries.push(old);
    }
    entries
}

impl Session {
    pub(super) fn remember(&self) -> Result<()> {
        let _guard = LOCK.lock().map_err(|_| ERROR)?;
        let mut keys = index()?;
        let id = account(&self.base, &self.me);
        let raw = format!("{}\n{}", self.base, self.token);
        let item = entry(&id)?;
        item.set_password(&raw).map_err(|_| ERROR)?;
        if !keys.contains(&id) {
            keys.push(id);
            if let Err(e) = update(&keys) {
                let _ = item.delete_credential();
                return Err(e);
            }
        }
        if let Ok(legacy) = super::vault()
            && legacy.get_password().as_deref().is_ok_and(|v| v == raw)
        {
            let _ = legacy.delete_credential();
        }
        Ok(())
    }
    pub(super) fn forget(&self) -> Result<()> {
        let _guard = LOCK.lock().map_err(|_| ERROR)?;
        let id = account(&self.base, &self.me);
        let mut keys = index()?;
        let item = entry(&id)?;
        match item.get_password() {
            Ok(raw) if raw == format!("{}\n{}", self.base, self.token) => {
                item.delete_credential().map_err(|_| ERROR)?;
            }
            Ok(_) => return Ok(()),
            Err(keyring::Error::NoEntry) => {}
            Err(_) => return Err(ERROR),
        }
        keys.retain(|key| key != &id);
        update(&keys)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub fn account_isolation() -> Result<()> {
        if std::env::var("MURMUR_TEST_KEYRING").as_deref() != Ok("isolated") {
            return Ok(());
        }
        let make = |host: &str, token: &str| Session {
            immediate: std::sync::Mutex::default(),
            base: host.into(),
            me: "same".into(),
            config: crate::Capabilities::default(),
            token: token.into(),
            http: reqwest::blocking::Client::new(),
        };
        let a = make("https://a.invalid", "one");
        let b = make("https://b.invalid", "two");
        let old = super::super::vault().map_err(|_| ERROR)?;
        old.set_password("https://a.invalid\none")
            .map_err(|_| ERROR)?;
        let legacy = saved_sessions();
        assert_eq!(legacy.len(), 1);
        assert_eq!(legacy[0].server, a.base);
        a.remember()?;
        assert!(matches!(old.get_password(), Err(keyring::Error::NoEntry)));
        b.remember()?;
        let refreshed = make("https://a.invalid", "new");
        refreshed.remember()?;
        a.forget()?;
        let saved = saved_sessions();
        assert!(
            saved
                .iter()
                .any(|l| l.server == a.base && l.secret == "new")
        );
        assert!(
            saved
                .iter()
                .any(|l| l.server == b.base && l.secret == "two")
        );
        refreshed.forget()?;
        b.forget()?;
        Ok(())
    }
}
