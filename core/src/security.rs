//! Only the signed-in account's own access. Keep server rows out of caches,
//! and carry the originating account through destructive confirmations.
mod activity;
mod admission;
mod mfa;
pub mod tokens;
pub use admission::{Answer, Requirement, Terms};
pub(crate) use admission::{DECLINED, Policy, admit};
pub use mfa::{Activation, Factor, Setup};
mod identity;
pub use identity::{Change, Field, Identity};
#[cfg(test)]
mod tests;

use crate::{Result, Session, field, quote::safe_id, response, storage::account};
pub use activity::{Application, Audit, Device, Page};
use reqwest::blocking::RequestBuilder;
use serde_json::Value;
use zeroize::Zeroizing;

fn take_string(row: &mut Value, key: &str) -> Zeroizing<String> {
    if let Value::String(value) = row.get_mut(key).map_or(Value::Null, Value::take) {
        Zeroizing::new(value)
    } else {
        Zeroizing::default()
    }
}

#[derive(Clone)]
pub struct Target {
    owner: String,
    id: String,
}
impl Target {
    fn parse(s: &Session, row: &Value) -> Result<Self> {
        let id = field(row, "id");
        if !safe_id(&id) {
            return Err("The server returned an invalid identifier");
        }
        Ok(Self {
            owner: account(&s.base, &s.me),
            id,
        })
    }
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
    fn checked<'a>(&'a self, s: &Session) -> Result<&'a str> {
        if self.owner != account(&s.base, &s.me) {
            return Err("This selection belongs to a different account");
        }
        Ok(&self.id)
    }
}

pub enum Request {
    Identity,
    Setup(Factor),
    Activate(Activation),
    RemoveFactor(Factor),
    Change(Change),
    Sessions,
    History(u32),
    Apps(u32),
    Tokens(u32),
    Token(tokens::Action),
    Revoke(Target),
    Disconnect(Target),
}

pub enum Reply {
    Identity(Box<Identity>),
    Setup(Setup),
    Activated,
    Removed { required: bool },
    Changed(Field, &'static str),
    Sessions(Vec<Device>),
    History(Page<Audit>),
    Apps(Page<Application>),
    Tokens(tokens::Tokens),
    Issued(tokens::Issued),
    TokenChanged(tokens::Operation),
    Revoked,
    Disconnected,
}
fn accepted(request: RequestBuilder) -> Result<()> {
    if response(request)?["status"] != "OK" {
        return Err("The server did not confirm the change. Refresh to check.");
    }
    Ok(())
}
impl Request {
    #[must_use]
    pub const fn writing(&self) -> bool {
        matches!(
            self,
            Self::Change(_)
                | Self::Revoke(_)
                | Self::Disconnect(_)
                | Self::Activate(_)
                | Self::Token(_)
                | Self::RemoveFactor(_)
        )
    }
    pub(super) fn execute(&self, s: &Session) -> Result<Reply> {
        match self {
            Self::Setup(current) => current.setup(s).map(Reply::Setup),
            Self::Activate(code) => code.submit(s).map(|()| Reply::Activated),
            Self::RemoveFactor(current) => current
                .remove(s)
                .map(|required| Reply::Removed { required }),
            Self::Identity => identity::load(s).map(Box::new).map(Reply::Identity),
            Self::Change(change) => change.execute(s),
            Self::Tokens(index) => tokens::load(s, *index),
            Self::Token(action) => action.submit(s),
            Self::Sessions => activity::sessions(s).map(Reply::Sessions),
            Self::History(page) => activity::history(s, *page).map(Reply::History),
            Self::Apps(page) => activity::apps(s, *page).map(Reply::Apps),
            Self::Revoke(target) => {
                activity::revoke(s, target)?;
                Ok(Reply::Revoked)
            }
            Self::Disconnect(target) => {
                activity::disconnect(s, target)?;
                Ok(Reply::Disconnected)
            }
        }
    }
}
