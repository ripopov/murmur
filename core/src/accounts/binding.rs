//! A verified endpoint can change, but the account's encrypted files and
//! workspace membership stay keyed by its original installation and user.
use super::{
    Account, DUPLICATE, ERROR, LOCK, Login, Result, Session, WRONG_USER, account, entry,
    fingerprint, index, login,
};

const REPLACED: &str = "The saved account changed. Reopen it before trying again.";

#[derive(Default)]
pub struct Binding {
    home: Option<String>,
    pub(super) login_id: String,
    editing: Option<[u8; 32]>,
    temporary: bool,
}

impl Binding {
    pub const fn changing(&self) -> bool {
        self.editing.is_some()
    }
    pub const fn temporary(&self) -> bool {
        self.temporary
    }
    pub fn new(input: &Login) -> Self {
        let expected = input.expected.as_ref();
        let identifier = if !input.user.is_empty() {
            input.user.trim()
        } else if !input.managed {
            input.token_identifier.trim()
        } else {
            ""
        };
        Self {
            home: expected.map(|a| a.home.clone()),
            login_id: if identifier.is_empty() {
                expected.map_or_else(String::new, |a| a.login_id.clone())
            } else {
                identifier.to_owned()
            },
            temporary: expected.map_or(input.temporary, |account| account.temporary),
            editing: expected.filter(|a| a.changing).map(|a| a.generation),
        }
    }
}

impl Account {
    /// Bind a newly entered password, personal token or browser grant to the
    /// existing user. A saved login already has an expected account and cannot
    /// be repurposed as credentials for a different endpoint.
    ///
    /// # Errors
    /// Legacy entries must first prove their identity on the original server.
    pub fn bind_edit(&self, fresh: &mut Login) -> Result<()> {
        if self.temporary || fresh.temporary {
            return Err("Add a saved account before changing the server.");
        }
        if fresh.expected.is_some() || self.user_id.is_empty() || fresh.secret.is_empty() {
            return Err(
                "Connect to the original server before editing and enter fresh credentials.",
            );
        }
        let target = crate::auth::approved_address(&fresh.server, fresh.http.as_ref())?;
        if self.server.starts_with("https://") && !target.starts_with("https://") {
            return Err("An HTTPS account requires a secure server address.");
        }
        let mut edited = self.clone();
        edited.server = target;
        edited.changing = true;
        fresh.expected = Some(edited);
        Ok(())
    }

    #[must_use]
    pub fn identifier(&self) -> &str {
        if self.login_id.is_empty() {
            &self.username
        } else {
            &self.login_id
        }
    }
}

impl Session {
    pub(crate) fn home(&self) -> &str {
        self.binding.home.as_deref().unwrap_or(&self.base)
    }

    pub(crate) fn account_key(&self) -> String {
        account(self.home(), &self.me)
    }

    // Reject a duplicate even when its tab belongs to an inactive profile.
    // Recheck the old token generation under the vault lock before replacement.
    pub(in crate::accounts) fn check_target(&self, keys: &[String]) -> Result<()> {
        let id = self.account_key();
        let endpoint = account(&self.base, &self.me);
        if self.binding.changing() && !keys.contains(&id) {
            return Err(REPLACED);
        }
        for key in keys {
            if key != &id && key == &endpoint {
                return Err(DUPLICATE);
            }
            let raw = match entry(key)?.get_password() {
                Ok(raw) => raw,
                Err(_) if self.binding.changing() || key == &id => return Err(ERROR),
                Err(_) => continue,
            };
            let Some(record) = login(&raw, Some(key)).and_then(|l| l.expected) else {
                if self.binding.changing() || key == &id {
                    return Err(ERROR);
                }
                continue;
            };
            if key == &id {
                if let Some(previous) = self.binding.editing {
                    if record.generation != previous || record.user_id != self.me {
                        return Err(REPLACED);
                    }
                } else if record.server != self.base {
                    return Err(WRONG_USER);
                } else if self.binding.home.is_none() {
                    return Err(DUPLICATE);
                }
            } else if record.server == self.base && record.user_id == self.me {
                return Err(DUPLICATE);
            }
        }
        Ok(())
    }

    pub(crate) fn check_registration(&self) -> Result<()> {
        let _guard = LOCK.lock().map_err(|_| ERROR)?;
        match index() {
            Ok(keys) => self.check_target(&keys),
            Err(_) if !self.binding.changing() => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Keep a verified credential for a later explicit connection. No logout
    /// request is issued, and a delayed write cannot overwrite another login.
    pub(crate) fn pause(&self, persisted: bool) -> Result<Login> {
        let raw = self.encode(true)?;
        let key = self.account_key();
        let mut paused = login(&raw, Some(&key)).ok_or(ERROR)?;
        if self.binding.temporary() {
            paused.expected.as_mut().ok_or(ERROR)?.temporary = true;
            paused.temporary = true;
        } else if persisted {
            let _guard = LOCK.lock().map_err(|_| ERROR)?;
            let item = entry(&key)?;
            let current = item.get_password().map_err(|_| ERROR)?;
            if fingerprint(&current) != self.identity().generation {
                return Err(REPLACED);
            }
            item.set_password(&raw).map_err(|_| ERROR)?;
        }
        Ok(paused)
    }
}
