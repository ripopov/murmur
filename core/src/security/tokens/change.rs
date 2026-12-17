use super::{
    Expiry, Operation, Reply, Result, Session, Target, Token, access, auth, expiry, response,
};
use crate::security::{accepted, take_string};
use jiff::Zoned;
use reqwest::{Method, blocking::RequestBuilder};
use serde_json::json;
use zeroize::Zeroizing;

const STALE: &str = "The token changed elsewhere. Refresh your token list before continuing.";
const UNKNOWN: &str =
    "Could not confirm issuance. Refresh and revoke any unexpected token before retrying.";

/// Only the server response to a successful create or rotate contains a secret.
/// Keep it outside the ordinary list, persistence and diagnostic paths.
pub struct Issued {
    pub token: Token,
    pub requested_expiry: i64,
    secret: Zeroizing<String>,
}
impl Issued {
    #[must_use]
    pub fn secret(&self) -> &str {
        &self.secret
    }
}

pub struct Action {
    target: Target,
    change: Change,
}
enum Change {
    New(String, Expiry),
    Rotate(Token, Expiry),
    Edit(Token, Operation),
}

impl Action {
    pub(super) const fn create(target: Target, description: String, expiry: Expiry) -> Self {
        Self {
            target,
            change: Change::New(description, expiry),
        }
    }
    pub(super) fn rotate(token: Token, expiry: Expiry) -> Self {
        Self {
            target: token.target.clone(),
            change: Change::Rotate(token, expiry),
        }
    }
    pub(super) fn change(token: Token, operation: Operation) -> Self {
        Self {
            target: token.target.clone(),
            change: Change::Edit(token, operation),
        }
    }
    pub(in crate::security) fn submit(&self, s: &Session) -> Result<Reply> {
        let id = self.target.checked(s)?;
        let (_, limit) = access(s)?;
        let (expiry, description) = match &self.change {
            Change::New(name, expiry) => (*expiry, Some(name)),
            Change::Rotate(row, expiry) => {
                row.verify(s)?;
                (*expiry, None)
            }
            Change::Edit(row, operation) => {
                row.verify(s)?;
                let action = match operation {
                    Operation::Revoke => "revoke",
                    Operation::Enable if !row.enabled => "enable",
                    Operation::Disable if row.enabled => "disable",
                    _ => return Err(STALE),
                };
                accepted(
                    s.request(Method::POST, &format!("users/tokens/{action}"))
                        .json(&json!({"token_id":id})),
                )?;
                return Ok(Reply::TokenChanged(*operation));
            }
        };
        let expires = limit.resolve(expiry, &Zoned::now())?;
        let (url, mut payload, prior) = description.map_or_else(
            || ("users/tokens/rotate", json!({"token_id":id}), Some(id)),
            |name| ("users/me/tokens", json!({"description":name}), None),
        );
        if expires > 0 {
            payload["expires_at"] = json!(expires);
        }
        issue(
            s,
            s.request(Method::POST, url).json(&payload),
            prior,
            expires,
        )
    }
}
impl Token {
    fn verify(&self, s: &Session) -> Result<()> {
        let id = self.target.checked(s)?;
        let data = response(s.get(&format!("users/tokens/{id}")))?;
        let current = Self::parse(s, &data)?;
        if current.id() != id
            || self.enabled != current.enabled
            || self.description != current.description
            || self.expires != current.expires
        {
            return Err(STALE);
        }
        Ok(())
    }
}

fn issue(s: &Session, request: RequestBuilder, prior: Option<&str>, expires: i64) -> Result<Reply> {
    let reply = request.send().map_err(|_| UNKNOWN)?;
    let status = reply.status();
    let mut row = auth::read(reply).map_err(|_| UNKNOWN)?;
    let secret = take_string(&mut row, "token");
    if !status.is_success() {
        return Err(match row["id"].as_str().unwrap_or_default() {
            "app.user_access_token.expires_at_required.app_error" => expiry::REQUIRED,
            "app.user_access_token.expires_at_in_past.app_error" => expiry::PAST,
            "app.user_access_token.expires_at_too_far.app_error" => expiry::LIMIT,
            "api.user.rotate_user_access_token.disabled_token.app_error" => super::DISABLED,
            _ if status.as_u16() == 403 => super::DENIED,
            _ => UNKNOWN,
        });
    }
    let token = Token::parse(s, &row).map_err(|_| UNKNOWN)?;
    if !token.enabled
        || prior.is_some_and(|id| id != token.id())
        || secret.len() != 26
        || !secret.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(UNKNOWN);
    }
    Ok(Reply::Issued(Issued {
        token,
        secret,
        requested_expiry: expires,
    }))
}
