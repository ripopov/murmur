//! Manage only the signed-in user's credentials. Listing a token must never
//! give the UI its secret. Issuance is a separate, transient response.
mod change;
mod expiry;
use super::{Page, Reply, Request, Result, Session, Target, activity, response};
use crate::{auth, field};
pub use change::{Action, Issued};
pub use expiry::{Expiry, Lifetime};
use jiff::{Timestamp, Zoned};
use serde_json::Value;

const INVALID: &str = "The server returned an invalid personal access token record.";
const DENIED: &str = "This account cannot manage personal access tokens.";
const DISABLED: &str = "Enable the token before regenerating it.";

pub(crate) fn granted(row: &Value) -> bool {
    row["delete_at"].as_i64().unwrap_or_default() == 0
        && row["is_bot"] != true
        && field(row, "remote_id").is_empty()
        && field(row, "roles")
            .split_ascii_whitespace()
            .any(|r| matches!(r, "system_user_access_token" | "system_admin"))
}

pub struct Tokens {
    owner: Target,
    pub lifetime: Lifetime,
    pub page: Page<Token>,
}

#[derive(Clone)]
pub struct Token {
    target: Target,
    pub description: String,
    pub expires: i64,
    pub enabled: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Expiring,
    Expired,
    Disabled,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Revoke,
    Enable,
    Disable,
}

fn access(s: &Session) -> Result<(Target, Lifetime)> {
    let me = response(s.get("users/me"))?;
    if me["id"] != s.me || !granted(&me) {
        return Err(DENIED);
    }
    let config = response(s.get("config/client?format=old"))?;
    if !auth::flag(&config, "EnableUserAccessTokens", false) {
        return Err(DENIED);
    }
    Ok((Target::parse(s, &me)?, Lifetime::parse(&config)?))
}

pub(super) fn load(s: &Session, index: u32) -> Result<Reply> {
    let (owner, lifetime) = access(s)?;
    let page = activity::page(s, "tokens", index, |row| Token::parse(s, row))?;
    Ok(Reply::Tokens(Tokens {
        owner,
        lifetime,
        page,
    }))
}

impl Token {
    fn parse(s: &Session, row: &Value) -> Result<Self> {
        activity::check_user(s, row)?;
        let expires = match &row["expires_at"] {
            Value::Null => 0,
            value => value
                .as_i64()
                .filter(|n| *n >= 0 && Timestamp::from_millisecond(*n).is_ok())
                .ok_or(INVALID)?,
        };
        Ok(Self {
            target: Target::parse(s, row)?,
            description: auth::label(row, "description", "Personal access token"),
            expires,
            enabled: row["is_active"].as_bool().ok_or(INVALID)?,
        })
    }

    #[must_use]
    pub fn id(&self) -> &str {
        self.target.id()
    }

    #[must_use]
    pub fn status(&self, now: Timestamp) -> Status {
        let at = now.as_millisecond();
        if !self.enabled {
            Status::Disabled
        } else if self.expires == 0 {
            Status::Active
        } else if self.expires <= at {
            Status::Expired
        } else if self.expires.saturating_sub(at) < 7 * expiry::DAY {
            Status::Expiring
        } else {
            Status::Active
        }
    }

    #[must_use]
    pub fn change(&self, operation: Operation) -> Request {
        Request::Token(Action::change(self.clone(), operation))
    }

    /// # Errors
    /// The selection belongs to a different account, is disabled or has an invalid expiry.
    pub fn regenerate(&self, choices: &Tokens, expiry: Expiry) -> Result<Request> {
        if self.target.owner != choices.owner.owner {
            return Err(DENIED);
        }
        if !self.enabled {
            return Err(DISABLED);
        }
        choices.lifetime.resolve(expiry, &Zoned::now())?;
        Ok(Request::Token(Action::rotate(self.clone(), expiry)))
    }
}
impl Tokens {
    /// # Errors
    /// A valid description and expiry selection are required.
    pub fn create(&self, name: &str, expiry: Expiry) -> Result<Request> {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 255
            || name.encode_utf16().count() > 64
            || name.chars().any(char::is_control)
        {
            return Err("Enter a token description of 1 to 64 characters.");
        }
        self.lifetime.resolve(expiry, &Zoned::now())?;
        Ok(Request::Token(Action::create(
            self.owner.clone(),
            name.to_owned(),
            expiry,
        )))
    }
}
