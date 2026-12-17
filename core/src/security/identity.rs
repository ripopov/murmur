//! Treat a settings form as a snapshot. Recheck the relevant account fields
//! before writing, and submit only the one attribute the user chose to edit.
use super::{Reply, Request, Result, Session, Target, response};
use crate::{auth, field};
use reqwest::{Method, blocking::RequestBuilder};
use serde::Serialize;
use serde_json::Value;
use zeroize::Zeroizing;

const INCOMPLETE: &str = "Could not confirm the change. Refresh your account before trying again.";
const LOCKED: &str = "This setting is managed by your administrator or sign-in provider.";
const INVALID: &str = "The server returned an invalid account record.";
const STALE: &str = "Your sign-in details changed elsewhere. Refresh your account before editing.";
const PASSWORD: &str = "The current password is incorrect.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Username,
    Email,
    Password,
}

pub struct Identity {
    owner: Target,
    pub username: String,
    pub email: String,
    pub provider: String,
    pub factor: Option<super::Factor>,
    pub verify_email: bool,
    pub last_password: i64,
    locked: bool,
    rules: auth::Rules,
}

pub struct Change {
    owner: Target,
    field: Field,
    prior: String,
    value: Zeroizing<String>,
    password: Zeroizing<String>,
}

pub(super) fn load(s: &Session) -> Result<Identity> {
    let me = response(s.get("users/me"))?;
    if me["id"] != s.me || me["delete_at"].as_i64().unwrap_or_default() != 0 {
        return Err(INVALID);
    }
    let provider = me["auth_service"].as_str().ok_or(INVALID)?;
    let config = response(s.get("config/client?format=old"))?;
    if !config.is_object() {
        return Err(INVALID);
    }
    let locked = provider.is_empty()
        && matches!(
            config["LockProfileFieldsForEmailUsers"].as_str(),
            Some("name_and_username" | "all")
        )
        && !s
            .scope_permissions(None, None)
            .is_some_and(|p| p.contains("edit_other_users"));
    Ok(Identity {
        owner: Target::parse(s, &me)?,
        factor: super::Factor::parse(s, &config, &me)?,
        username: me["username"].as_str().ok_or(INVALID)?.to_owned(),
        email: field(&me, "email"),
        provider: auth::label(
            &me,
            "auth_service",
            if provider.is_empty() { "" } else { "External" },
        ),
        verify_email: auth::flag(&config, "RequireEmailVerification", false),
        last_password: me["last_password_update"].as_i64().unwrap_or_default(),
        locked,
        rules: auth::Rules::parse(&config),
    })
}
fn username(raw: &str) -> Result<&str> {
    let name = raw.trim();
    if !(3..=22).contains(&name.len()) {
        return Err("Use a username between 3 and 22 characters.");
    }
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Err("Start your username with a lowercase letter.");
    }
    if !name
        .bytes()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'_'))
    {
        return Err("Use lowercase letters, digits, periods, hyphens or underscores.");
    }
    if matches!(
        name,
        "valet" | "all" | "channel" | "here" | "matterbot" | "system"
    ) {
        return Err("That username is reserved. Choose another.");
    }
    Ok(name)
}
impl Identity {
    #[must_use]
    pub fn editable(&self, kind: Field) -> bool {
        self.provider.is_empty() && !(kind == Field::Username && self.locked)
    }
    #[must_use]
    pub fn password_hint(&self) -> String {
        self.rules.hint()
    }
    fn prior(&self, kind: Field) -> String {
        match kind {
            Field::Username => self.username.clone(),
            Field::Email => self.email.clone(),
            Field::Password => self.last_password.to_string(),
        }
    }
    /// Validate the local form without retaining its confirmation field.
    ///
    /// # Errors
    /// The provider owns this field, the values do not match, or the new
    /// value fails the server's rules.
    pub fn change(
        &self,
        kind: Field,
        value: &str,
        confirm: &str,
        password: &str,
    ) -> Result<Request> {
        if !self.editable(kind) {
            return Err(LOCKED);
        }
        let needs_password = kind != Field::Username;
        if needs_password && password.is_empty() {
            return Err("Enter your current password.");
        }
        let clean = match kind {
            Field::Username => {
                let name = username(value)?;
                if name == self.username {
                    return Err("Enter a different username.");
                }
                name
            }
            Field::Email => {
                let address = auth::email(value)?;
                if address != confirm.trim() {
                    return Err("The email addresses do not match.");
                }
                if address.eq_ignore_ascii_case(&self.email) {
                    return Err("Enter a different email address.");
                }
                address
            }
            Field::Password => {
                if value != confirm {
                    return Err("The new passwords do not match.");
                }
                self.rules.check(value)?;
                if value == password {
                    return Err("Choose a different password.");
                }
                value
            }
        };
        Ok(Request::Change(Change {
            owner: self.owner.clone(),
            field: kind,
            prior: self.prior(kind),
            value: Zeroizing::new(clean.to_owned()),
            password: Zeroizing::new(if needs_password {
                password.to_owned()
            } else {
                String::new()
            }),
        }))
    }
}

#[derive(Serialize)]
struct Password<'a> {
    current_password: &'a str,
    new_password: &'a str,
}
#[derive(Serialize)]
struct Email<'a> {
    email: &'a str,
    password: &'a str,
}
pub(super) fn submit(request: RequestBuilder) -> Result<Value> {
    let res = request.send().map_err(|_| INCOMPLETE)?;
    let status = res.status();
    let data = auth::read(res).map_err(|_| INCOMPLETE)?;
    if status.is_success() {
        return Ok(data);
    }
    if status.is_server_error() {
        return Err(INCOMPLETE);
    }
    Err(match data["id"].as_str().unwrap_or_default() {
        "api.user.check_user_password.invalid.app_error"
        | "api.user.update_password.incorrect.app_error" => PASSWORD,
        "api.user.patch_user.login_provider_attribute_set.app_error"
        | "api.user.patch_user.profile_field_locked.app_error" => LOCKED,
        id if id.contains("email_exists") || id.contains("email_taken") => {
            "That email address is already in use."
        }
        _ if status.as_u16() == 429 => "Too many attempts. Try again later.",
        _ => auth::rejected(&data),
    })
}
impl Change {
    pub(super) fn execute(&self, s: &Session) -> Result<Reply> {
        self.owner.checked(s)?;
        let current = load(s)?;
        if !current.editable(self.field) {
            return Err(LOCKED);
        }
        if current.prior(self.field) != self.prior {
            return Err(STALE);
        }
        let value = self.value.as_str();
        let notice = match self.field {
            Field::Password => {
                current.rules.check(value)?;
                let answer = submit(s.request(Method::PUT, "users/me/password").json(&Password {
                    current_password: &self.password,
                    new_password: value,
                }))?;
                if answer["status"] != "OK" {
                    return Err(INCOMPLETE);
                }
                "Password updated"
            }
            Field::Username => {
                let data = submit(
                    s.request(Method::PUT, "users/me/patch")
                        .json(&serde_json::json!({"username":value})),
                )?;
                if data["id"] != s.me || data["username"] != value {
                    return Err(INCOMPLETE);
                }
                if s.rename(value).is_ok() {
                    "Username updated"
                } else {
                    "Username updated. Could not refresh the label in local credential storage."
                }
            }
            Field::Email => {
                let data = submit(s.request(Method::PUT, "users/me/patch").json(&Email {
                    email: value,
                    password: &self.password,
                }))?;
                if data["id"] != s.me {
                    return Err(INCOMPLETE);
                }
                let changed = field(&data, "email").eq_ignore_ascii_case(value);
                if changed && (!current.verify_email || data["email_verified"] == true) {
                    "Email address updated"
                } else if current.verify_email && (changed || data["email"] == self.prior) {
                    "Check the new email address for a verification link."
                } else {
                    return Err(INCOMPLETE);
                }
            }
        };
        Ok(Reply::Changed(self.field, notice))
    }
}
