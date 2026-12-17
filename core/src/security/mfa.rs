//! Mattermost owns both the enrollment secret and verification. Keep the
//! enrollment material transient and bind its use to the signed-in account.
use super::{Result, Session, Target, response};
use crate::{auth, media};
use data_encoding::{BASE32_NOPAD, BASE64};
use reqwest::Method;
use serde::Serialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

const CLOSED: &str = "Two-factor authentication settings have changed. Refresh and retry.";
const MISSING: &str = "Could not load an authenticator key. Try again.";
const CODE: &str = "Enter the current six-digit code from your authenticator.";
const PENDING: &str = "The server did not confirm the change. Check your account before retrying.";

#[derive(Clone)]
pub struct Factor {
    owner: Target,
    enabled: bool,
    mandatory: bool,
}

impl Factor {
    pub(super) fn parse(s: &Session, config: &Value, me: &Value) -> Result<Option<Self>> {
        if !auth::flag(config, "EnableMultifactorAuthentication", false) || !eligible(me) {
            return Ok(None);
        }
        Ok(Some(Self::from_row(s, me)?))
    }
    pub(super) fn from_row(s: &Session, me: &Value) -> Result<Self> {
        if me["id"] != s.me || !eligible(me) {
            return Err(CLOSED);
        }
        Ok(Self {
            owner: Target::parse(s, me)?,
            enabled: auth::flag(me, "mfa_active", false),
            mandatory: s.config.admission.enforced(me),
        })
    }
    #[must_use]
    pub const fn active(&self) -> bool {
        self.enabled
    }
    #[must_use]
    pub const fn required(&self) -> bool {
        self.mandatory
    }

    fn current(&self, s: &Session) -> Result<Self> {
        self.owner.checked(s)?;
        Self::from_row(s, &response(s.get("users/me"))?)
    }
    pub(super) fn setup(&self, s: &Session) -> Result<Setup> {
        if self.enabled || self.current(s)?.enabled {
            return Err(CLOSED);
        }
        let reply = s
            .request(Method::POST, "users/me/mfa/generate")
            .send()
            .map_err(|_| MISSING)?;
        if !reply.status().is_success() {
            return Err(MISSING);
        }
        Setup::parse(self.owner.clone(), auth::read(reply)?)
    }
    pub(super) fn remove(&self, s: &Session) -> Result<bool> {
        if !self.enabled || !self.current(s)?.enabled {
            return Err(CLOSED);
        }
        let change = s
            .request(Method::PUT, "users/me/mfa")
            .json(&json!({"activate":false}));
        super::accepted(change)?;
        if self.current(s)?.enabled {
            return Err(PENDING);
        }
        Ok(self.mandatory)
    }
}
pub(super) fn eligible(me: &Value) -> bool {
    me["is_bot"] != true && matches!(me["auth_service"].as_str(), Some("" | "email" | "ldap"))
}

pub struct Setup {
    owner: Target,
    secret: Zeroizing<String>,
    pub qr: Option<media::Raster>,
}
fn take_string(row: &mut Value, key: &str) -> Zeroizing<String> {
    if let Value::String(value) = row.get_mut(key).map_or(Value::Null, Value::take) {
        Zeroizing::new(value)
    } else {
        Zeroizing::default()
    }
}
impl Setup {
    fn parse(owner: Target, mut data: Value) -> Result<Self> {
        let secret = take_string(&mut data, "secret");
        let encoded = take_string(&mut data, "qr_code");
        let raw = secret.trim_end_matches('=');
        if !(16..=128).contains(&secret.len())
            || !BASE32_NOPAD
                .decode(raw.as_bytes())
                .map(Zeroizing::new)
                .is_ok_and(|v| v.len() >= 10)
        {
            return Err(MISSING);
        }
        let qr = BASE64
            .decode(encoded.as_bytes())
            .ok()
            .map(Zeroizing::new)
            .and_then(|bytes| media::enrollment_qr(&bytes).ok());
        Ok(Self { owner, secret, qr })
    }
    #[must_use]
    pub fn secret(&self) -> &str {
        &self.secret
    }
    /// Bind an authenticator code to the account that supplied the key.
    ///
    /// # Errors
    /// The input is not a six-digit code.
    pub fn code(&self, input: &str) -> Result<Activation> {
        let value = input.trim();
        if value.len() != 6 || !value.bytes().all(|c| c.is_ascii_digit()) {
            return Err(CODE);
        }
        Ok(Activation {
            owner: self.owner.clone(),
            code: Zeroizing::new(value.to_owned()),
        })
    }
}
pub struct Activation {
    owner: Target,
    code: Zeroizing<String>,
}
#[derive(Serialize)]
struct Payload<'a> {
    activate: bool,
    code: &'a str,
}
impl Activation {
    pub(super) fn submit(&self, s: &Session) -> Result<()> {
        self.owner.checked(s)?;
        let factor = Factor::from_row(s, &response(s.get("users/me"))?)?;
        if !factor.enabled {
            let reply = s
                .request(Method::PUT, "users/me/mfa")
                .json(&Payload {
                    activate: true,
                    code: &self.code,
                })
                .send()
                .map_err(|_| PENDING)?;
            let ok = reply.status().is_success();
            let data = auth::read(reply)?;
            if !ok {
                return Err(match data["id"].as_str().unwrap_or_default() {
                    "mfa.activate.bad_token.app_error"
                    | "ent.mfa.activate.authenticate.app_error" => CODE,
                    "mfa.mfa_disabled.app_error" => CLOSED,
                    _ => PENDING,
                });
            }
            if data["status"] != "OK" || !factor.current(s)?.enabled {
                return Err(PENDING);
            }
        }
        Ok(())
    }
}
