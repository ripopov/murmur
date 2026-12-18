//! Credentials and account index live in the same operating system vault.
//! Bind restored and reauthenticated sessions to a verified server and user ID.
mod binding;
use super::{Login, Result, Session, storage::account};
pub use binding::Binding;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
const ERROR: &str = "Could not access the account vault";
pub const WRONG_USER: &str =
    "This is a different account. Sign in as the saved user or add a new account.";
pub const DUPLICATE: &str = "That account is already open. Select its tab to continue.";

fn entry(id: &str) -> Result<keyring::Entry> {
    keyring::Entry::new("murmur-session", id).map_err(|_| ERROR)
}
fn index() -> Result<Vec<String>> {
    match entry("accounts")?.get_password() {
        Ok(raw) => {
            let keys: Vec<String> = serde_json::from_str(&raw).map_err(|_| ERROR)?;
            let mut unique = std::collections::BTreeSet::new();
            if keys.iter().any(|key| {
                key.len() != 64
                    || !key.bytes().all(|b| b.is_ascii_hexdigit())
                    || !unique.insert(key)
            }) {
                return Err(ERROR);
            }
            Ok(keys)
        }
        Err(keyring::Error::NoEntry) => Ok(Vec::new()),
        Err(_) => Err(ERROR),
    }
}
fn update(keys: &[String]) -> Result<()> {
    entry("accounts")?
        .set_password(&serde_json::to_string(keys).map_err(|_| ERROR)?)
        .map_err(|_| ERROR)
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    version: u8,
    #[serde(default)]
    user_id: String,
    #[serde(default)]
    login_id: String,
    #[serde(default)]
    home: String,
    #[serde(default)]
    paused: bool,
    server: String,
    username: String,
    secret: String,
    managed: bool,
}

// A username can change independently of the stable server and user ID.
// Track whether this particular session has ever reached the OS vault.
#[derive(Default)]
pub struct Label {
    name: Mutex<String>,
    saved: std::sync::atomic::AtomicBool,
}
impl From<&str> for Label {
    fn from(name: &str) -> Self {
        Self {
            name: Mutex::new(name.to_owned()),
            ..Self::default()
        }
    }
}
impl Label {
    fn current(&self) -> String {
        self.name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

/// Non-secret account identity. Check the observed vault generation before
/// forgetting a session so a late logout cannot remove its replacement.
#[derive(Clone)]
pub struct Account {
    pub server: String,
    pub username: String,
    pub user_id: String,
    pub login_id: String,
    pub paused: bool,
    /// A session explicitly kept in memory cannot overwrite a saved login.
    pub temporary: bool,
    home: String,
    changing: bool,
    key: String,
    generation: [u8; 32],
}

impl Account {
    /// Opaque identifier. The workspace catalog never receives a vault token.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.key
    }
    #[must_use]
    pub fn verified_id(server: &str, user: &str) -> String {
        account(server.trim_end_matches('/'), user)
    }
    pub(super) fn matches(&self, base: &str, user: &str) -> bool {
        self.server == base
            && self.key == account(&self.home, user)
            && (self.user_id.is_empty() || self.user_id == user)
    }
    /// Run off the UI thread after explicit sign-out or local removal.
    ///
    /// # Errors
    /// The vault is unavailable, corrupt or write-protected.
    pub fn forget(&self) -> Result<()> {
        if self.temporary {
            return Ok(());
        }
        let _guard = LOCK.lock().map_err(|_| ERROR)?;
        let mut keys = index()?;
        let item = entry(&self.key)?;
        match item.get_password() {
            Ok(raw) if fingerprint(&raw) == self.generation => {
                item.delete_credential().map_err(|_| ERROR)?;
            }
            Ok(_) => return Ok(()),
            Err(keyring::Error::NoEntry) => {}
            Err(_) => return Err(ERROR),
        }
        crate::transport::cache::forget(&self.key);
        keys.retain(|key| key != &self.key);
        update(&keys)
    }
}
fn fingerprint(value: &str) -> [u8; 32] {
    // A rename must not invalidate an already queued sign-out. A replacement
    // login with a different token must still survive it.
    if let Ok(stored) = serde_json::from_str::<Stored>(value) {
        return Sha256::new()
            .chain_update(stored.server.as_bytes())
            .chain_update([0])
            .chain_update(stored.secret.as_bytes())
            .chain_update([u8::from(stored.managed)])
            .finalize()
            .into();
    }
    Sha256::digest(value.as_bytes()).into()
}

fn login(raw: &str, key: Option<&str>) -> Option<Login> {
    let stored = if let Some((base, token)) = raw.split_once('\n') {
        Stored {
            server: base.into(),
            username: String::new(),
            secret: token.into(),
            ..Stored::default()
        }
    } else {
        serde_json::from_str(raw).ok()?
    };
    let home = if stored.home.is_empty() {
        stored.server.clone()
    } else {
        stored.home
    };
    if stored.version > 1
        || (stored.version == 1 && key.is_none())
        || (stored.version == 0
            && (home != stored.server
                || stored.paused
                || !stored.user_id.is_empty()
                || !stored.login_id.is_empty()))
        || (stored.version == 1
            && (!crate::quote::safe_id(&stored.user_id)
                || key.is_some_and(|id| id != account(&home, &stored.user_id))))
        || !crate::auth::saved_address(&home, stored.version == 1)
        || stored.secret.is_empty()
        || stored.secret.chars().any(char::is_control)
        || !crate::auth::saved_address(&stored.server, stored.version == 1)
    {
        return None;
    }
    Some(Login {
        expected: key.map(|key| Account {
            server: stored.server.clone(),
            username: stored.username,
            user_id: stored.user_id,
            login_id: stored.login_id,
            paused: stored.paused || crate::auth::HttpServer::from_input(&stored.server).is_some(),
            temporary: false,
            home,
            changing: false,
            key: key.into(),
            generation: fingerprint(raw),
        }),
        server: stored.server,
        secret: stored.secret,
        managed: stored.managed,
        ..Login::default()
    })
}

#[derive(Default)]
pub struct Accounts {
    pub entries: Vec<Login>,
    pub issue: Option<&'static str>,
}

impl Accounts {
    /// Preserve accessible accounts if another vault entry is damaged.
    #[must_use]
    pub fn load() -> Self {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut accounts = Self::default();
        let Ok(keys) = index() else {
            accounts.issue = Some(ERROR);
            return accounts;
        };
        if keys.is_empty() {
            match super::vault().and_then(|e| e.get_password()) {
                Ok(raw) => {
                    if let Some(old) = login(&raw, None) {
                        accounts.entries.push(old);
                    } else {
                        accounts.issue = Some(ERROR);
                    }
                }
                Err(keyring::Error::NoEntry) => {}
                Err(_) => accounts.issue = Some(ERROR),
            }
        }
        for key in keys {
            let value = entry(&key)
                .ok()
                .and_then(|x| x.get_password().ok())
                .and_then(|v| login(&v, Some(&key)));
            if let Some(saved) = value {
                accounts.entries.push(saved);
            } else {
                accounts.issue =
                    Some("Some saved accounts could not be opened. Check your credential vault.");
            }
        }
        accounts
    }
}
#[must_use]
pub fn saved_sessions() -> Vec<Login> {
    Accounts::load().entries
}

// A second independent worker would overwrite drafts and the account token.
// Keep the claim while either the transport or its final snapshot is alive.
static OPEN: Mutex<std::collections::BTreeSet<String>> =
    Mutex::new(std::collections::BTreeSet::new());
pub struct Claim([String; 2]);
impl Drop for Claim {
    fn drop(&mut self) {
        let mut open = OPEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for id in &self.0 {
            open.remove(id);
        }
    }
}
impl Session {
    pub(super) fn claim(&self) -> Result<std::sync::Arc<Claim>> {
        let ids = [self.account_key(), account(&self.base, &self.me)];
        let mut open = OPEN.lock().map_err(|_| ERROR)?;
        if ids.iter().any(|id| open.contains(id)) {
            return Err(DUPLICATE);
        }
        open.extend(ids.iter().cloned());
        drop(open);
        Ok(std::sync::Arc::new(Claim(ids)))
    }
    /// Require a verified server response before hiding the workspace.
    pub(super) fn invalidated(&self) -> bool {
        let Ok(reply) = self
            .get("users/me")
            .timeout(std::time::Duration::from_secs(5))
            .send()
        else {
            return false;
        };
        match crate::auth::who(reply, &[&self.token]) {
            Ok((user, _)) => user != self.me,
            Err(e) => e.summary == crate::auth::EXPIRED,
        }
    }

    fn encoded(&self) -> Result<String> {
        self.encode(false)
    }

    fn encode(&self, paused: bool) -> Result<String> {
        serde_json::to_string(&Stored {
            version: 1,
            user_id: self.me.clone(),
            login_id: self.binding.login_id.clone(),
            home: self.home().to_owned(),
            paused,
            server: self.base.clone(),
            username: self.username.current(),
            secret: self.token.clone(),
            managed: self.managed,
        })
        .map_err(|_| ERROR)
    }

    pub(super) fn identity(&self) -> Account {
        Account {
            key: self.account_key(),
            user_id: self.me.clone(),
            login_id: self.binding.login_id.clone(),
            home: self.home().to_owned(),
            paused: false,
            temporary: self.binding.temporary(),
            changing: false,
            server: self.base.clone(),
            username: self.username.current(),
            generation: fingerprint(&self.encoded().unwrap_or_default()),
        }
    }

    pub(super) fn remember(&self) -> Result<()> {
        if self.binding.temporary() {
            return Err("This session is set to stay in memory.");
        }
        let _guard = LOCK.lock().map_err(|_| ERROR)?;
        let mut keys = index()?;
        let id = self.account_key();
        if self.binding.changing() {
            self.check_target(&keys)?;
        }
        let item = entry(&id)?;
        item.set_password(&self.encoded()?).map_err(|_| ERROR)?;
        if !keys.contains(&id) {
            keys.push(id);
            if let Err(e) = update(&keys) {
                let _ = item.delete_credential();
                return Err(e);
            }
        }
        if let Ok(legacy) = super::vault()
            && legacy
                .get_password()
                .as_deref()
                .is_ok_and(|v| v == format!("{}\n{}", self.base, self.token))
        {
            let _ = legacy.delete_credential();
        }
        self.username
            .saved
            .store(true, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    pub(super) fn rename(&self, name: &str) -> Result<()> {
        let _guard = LOCK.lock().map_err(|_| ERROR)?;
        name.clone_into(&mut *self.username.name.lock().map_err(|_| ERROR)?);
        if !self
            .username
            .saved
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Ok(());
        }
        let current = self.identity();
        let item = entry(current.id())?;
        match item.get_password() {
            Ok(raw) if fingerprint(&raw) == current.generation => {
                item.set_password(&self.encoded()?).map_err(|_| ERROR)
            }
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(ERROR),
        }
    }

    pub(super) fn end_login(&self) {
        if self.managed {
            let _ = self
                .request(reqwest::Method::POST, "users/logout")
                .timeout(std::time::Duration::from_secs(5))
                .send();
        }
    }
    pub(super) fn forget(&self) -> Result<()> {
        self.http.clear_cache();
        self.identity().forget()
    }
}
#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::fixture::{self, Exchange};
    use serde_json::json;

    #[test]
    fn legacy_and_damaged_entries() {
        let saved = login("https://chat.invalid\nsecret", Some("key"));
        assert!(saved.is_some_and(|s| !s.managed && s.expected.is_some()));
        for value in [
            "",
            "not-json",
            "https://bad.invalid\n",
            "bad\nsecret",
            "http://bad.invalid\ntoken",
            "https://a.invalid\none\ntwo",
        ] {
            assert!(login(value, None).is_none());
        }
    }

    #[test]
    fn temporary_token_hint_stays_local_and_cannot_replace_saved_logins() -> fixture::Test {
        fixture::run(vec![], |session| {
            let mut input = Login {
                server: session.base.clone(),
                token_identifier: "  Directory.User  ".into(),
                temporary: true,
                secret: "test".into(),
                ..Login::default()
            };
            session.binding = Binding::new(&input);
            assert_eq!(session.identity().identifier(), "Directory.User");
            assert!(session.remember().is_err());
            let mut paused = session.pause(false)?;
            let record = paused.expected.as_ref().ok_or(ERROR)?;
            assert!(paused.temporary && record.paused && record.temporary);
            assert_eq!(record.identifier(), "Directory.User");
            record.forget()?;
            input.temporary = false;
            assert!(record.bind_edit(&mut input).is_err());
            paused.temporary = false;
            assert!(Binding::new(&paused).temporary());
            Ok(())
        })
    }

    #[test]
    fn a_pinned_legacy_address_never_restores_permission_to_connect() -> Result<()> {
        let home = "http://intranet.invalid:8065/team";
        let key = Account::verified_id(home, "same");
        let text = json!({"username":"user","server":home,"secret":"token",
            "managed":true,"version":1,"user_id":"same","paused":false})
        .to_string();
        let saved = login(&text, Some(&key)).ok_or(ERROR)?;
        assert!(saved.http.is_none());
        assert!(saved.expected.as_ref().is_some_and(|a| a.paused));
        assert!(crate::auth::approved_address(&saved.server, saved.http.as_ref()).is_err());
        let secure = "https://intranet.invalid/team";
        let pinned = login(
            &text.replace(home, secure),
            Some(&Account::verified_id(secure, "same")),
        )
        .and_then(|l| l.expected)
        .ok_or(ERROR)?;
        assert!(!pinned.paused);
        let mut downgrade = Login {
            server: home.into(),
            http: crate::auth::HttpServer::from_input(home),
            secret: "entered".into(),
            ..Login::default()
        };
        assert!(pinned.bind_edit(&mut downgrade).is_err());
        Ok(())
    }

    #[test]
    fn probe_can_only_invalidate_on_confirmed_expiry_or_identity_change() -> fixture::Test {
        let get = |status, data| Exchange::new("GET", "users/me", data).status(status);
        fixture::run(
            vec![
                get(401, json!({})),
                get(502, json!({})),
                get(200, json!({"id":"reader"})),
                get(
                    401,
                    json!({"id":"api.context.session_expired.app_error","status_code":401}),
                ),
                get(200, json!({"id":"other"})),
                Exchange::new("POST", "users/logout", json!({"status":"OK"})),
            ],
            |s| {
                for answer in [false, false, false, true, true] {
                    assert_eq!(s.invalidated(), answer);
                }
                s.end_login();
                s.managed = true;
                s.end_login();
                Ok(())
            },
        )
    }

    #[test]
    fn claim_and_reauth_check_precede_private_storage() -> fixture::Test {
        fixture::run(
            vec![Exchange::new("GET", "users/me", json!({"id":"other"}))],
            |s| {
                let first = s.claim()?;
                assert_eq!(s.claim().err(), Some(DUPLICATE));
                drop(first);
                let _next = s.claim()?;
                let saved = login(&s.encoded()?, Some(&account(&s.base, &s.me))).ok_or(ERROR)?;
                let mut foreign = saved.clone();
                foreign.server = "https://other.invalid".into();
                assert_eq!(
                    crate::authenticate(Some(foreign)).err().map(|e| e.summary),
                    Some(WRONG_USER)
                );
                assert_eq!(
                    crate::authenticate(Some(saved)).err().map(|e| e.summary),
                    Some(WRONG_USER)
                );
                Ok(())
            },
        )
    }

    #[test]
    fn versioned_identity_and_migration() -> Result<()> {
        let home = "https://example.invalid/team";
        let key = Account::verified_id(home, "same");
        assert_eq!(key, Account::verified_id(&format!("{home}/"), "same"));
        assert_ne!(key, Account::verified_id("https://example.invalid", "same"));
        assert_ne!(key, Account::verified_id(home, "other"));
        let mut raw = json!({"username":"user","server":home,"secret":"token","managed":true});
        let old = login(&raw.to_string(), Some(&key)).ok_or(ERROR)?;
        let legacy = old.expected.ok_or(ERROR)?;
        assert!(legacy.matches(home, "same") && !legacy.matches(home, "other"));
        let mut entered = Login {
            server: "https://another.invalid".into(),
            secret: "entered".into(),
            ..Login::default()
        };
        assert!(legacy.bind_edit(&mut entered).is_err());
        raw["paused"] = json!(true);
        assert!(login(&raw.to_string(), Some(&key)).is_none());
        raw["version"] = json!(1);
        assert!(login(&raw.to_string(), Some(&key)).is_none());
        raw["user_id"] = json!("same");
        let text = raw.to_string();
        let mut saved = login(&text, Some(&key)).ok_or(ERROR)?;
        let record = saved.expected.clone().ok_or(ERROR)?;
        assert_eq!(record.identifier(), "user");
        assert!(record.paused && record.bind_edit(&mut saved).is_err());
        assert!(login(&text, Some("wrong")).is_none());
        entered.server = "http://127.0.0.1:8000".into();
        assert!(record.bind_edit(&mut entered).is_err());
        entered.server = "new.invalid".into();
        record.bind_edit(&mut entered)?;
        let edit = entered.expected.ok_or(ERROR)?;
        assert_eq!(edit.id(), key);
        assert!(edit.matches("https://new.invalid", "same"));
        assert!(!edit.matches(home, "same") && !edit.matches("https://new.invalid", "other"));
        raw["version"] = json!(2);
        assert!(login(&raw.to_string(), Some(&key)).is_none());
        Ok(())
    }

    fn migrate(original: &Session, other: &Session, mut edited: Session) -> Result<()> {
        original.remember()?;
        other.remember()?;
        let original_login = original.pause(true)?;
        assert_eq!(original.check_registration().err(), Some(DUPLICATE));
        let paused = original_login.expected.ok_or(ERROR)?;
        assert!(saved_sessions().iter().any(|l| {
            l.expected
                .as_ref()
                .is_some_and(|a| a.paused && a.id() == paused.id())
        }));
        let mut fresh = Login {
            server: other.base.clone(),
            user: "reader@example.invalid".into(),
            secret: "typed".into(),
            ..Login::default()
        };
        paused.bind_edit(&mut fresh)?;
        edited.binding = Binding::new(&fresh);
        assert_eq!(edited.check_registration().err(), Some(DUPLICATE));
        assert_eq!(edited.remember().err(), Some(DUPLICATE));
        other.forget()?;
        edited.check_registration()?;
        let active = edited.claim()?;
        for duplicate in [original, other] {
            assert_eq!(duplicate.claim().err(), Some(DUPLICATE));
        }
        drop(active);
        edited.remember()?;
        assert_eq!(edited.account_key(), original.account_key());
        assert_eq!(original.check_registration().err(), Some(WRONG_USER));
        assert_eq!(other.check_registration().err(), Some(DUPLICATE));
        assert!(original.pause(true).is_err());
        assert!(
            edited.remember().is_err(),
            "stale edit should not commit twice"
        );
        paused.forget()?;
        let mut records = saved_sessions();
        assert_eq!(records.len(), 1);
        let saved = records.pop().ok_or(ERROR)?;
        assert_eq!(saved.secret, edited.token);
        assert_eq!(saved.server, edited.base);
        let identity = saved.expected.ok_or(ERROR)?;
        assert!(!identity.paused && identity.matches(&edited.base, &edited.me));
        assert_eq!(identity.identifier(), "reader@example.invalid");
        identity.forget()?;
        assert!(saved_sessions().is_empty());
        assert!(edited.check_registration().is_err());
        update(&["../foreign".to_owned()])?;
        assert!(Accounts::load().issue.is_some());
        assert!(edited.check_registration().is_err());
        update(&[])
    }

    pub fn account_isolation() -> Result<()> {
        if std::env::var("MURMUR_TEST_KEYRING").as_deref() != Ok("isolated") {
            return Ok(());
        }
        let make = |host: &str, token: &str| -> Result<Session> {
            Ok(Session {
                binding: crate::accounts::Binding::default(),
                immediate: std::sync::Mutex::default(),
                username: "reader".into(),
                managed: false,
                base: host.into(),
                me: "same".into(),
                config: crate::Capabilities::default(),
                token: token.into(),
                http: crate::transport::Transport::new(host, token, crate::Cookies::default())?,
            })
        };
        let a = make("https://a.invalid", "one")?;
        let b = make("https://b.invalid", "two")?;
        let old = super::super::vault().map_err(|_| ERROR)?;
        old.set_password("incomplete").map_err(|_| ERROR)?;
        let damaged = Accounts::load();
        assert!(damaged.entries.is_empty() && damaged.issue.is_some());
        assert_eq!(old.get_password().map_err(|_| ERROR)?, "incomplete");
        old.set_password("https://a.invalid\none")
            .map_err(|_| ERROR)?;
        let legacy = saved_sessions();
        assert_eq!(legacy.len(), 1);
        assert_eq!(legacy[0].server, a.base);
        a.remember()?;
        let initial = saved_sessions().pop().ok_or(ERROR)?;
        let identity = initial.expected.ok_or(ERROR)?;
        assert!(identity.matches(&a.base, &a.me));
        assert_eq!(identity.username, "reader");
        a.rename("jamie")?;
        assert_eq!(
            saved_sessions()[0].expected.as_ref().ok_or(ERROR)?.username,
            "jamie"
        );
        identity.forget()?;
        a.rename("new-jamie")?;
        assert!(saved_sessions().is_empty());
        a.remember()?;
        assert!(matches!(old.get_password(), Err(keyring::Error::NoEntry)));
        b.remember()?;
        let refreshed = make("https://a.invalid", "new")?;
        refreshed.remember()?;
        a.rename("stale")?;
        identity.forget()?;
        a.forget()?;
        let saved = saved_sessions();
        assert!(saved.iter().any(|l| {
            l.server == a.base
                && l.secret == "new"
                && l.expected
                    .as_ref()
                    .is_some_and(|id| id.username == "reader")
        }));
        assert!(
            saved
                .iter()
                .any(|l| l.server == b.base && l.secret == "two")
        );
        let id = account(&a.base, &a.me);
        entry(&id)?.set_password("corrupt").map_err(|_| ERROR)?;
        let status = Accounts::load();
        assert_eq!(status.entries.len(), 1);
        assert!(status.issue.is_some());
        refreshed.remember()?;
        refreshed.forget()?;
        b.forget()?;
        migrate(&a, &b, make(&b.base, "moved")?)
    }
}
