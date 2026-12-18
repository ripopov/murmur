use super::{
    Attempt, Failure, INVALID, RATE, address,
    browser::{self, Grant},
    client, login_error, read, session_token,
};
use crate::{Login, Result};
use reqwest::Url;
use serde_json::{Value, json};

const LINK: &str = "Paste the complete link or 64-character code from your email.";
const PASSWORD: &str = "Enter a new password that meets the server requirements.";
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    Password,
    Email,
    Guest,
}
impl Topic {
    fn code(self, server: &str, raw: &str) -> Result<String> {
        let raw = raw.trim();
        if raw.len() == 64 && raw.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return Ok(raw.into());
        }
        let path = match self {
            Self::Password => "reset_password_complete",
            Self::Email => "do_verify_email",
            Self::Guest => "landing",
        };
        let url = browser::checked(server, raw, path).map_err(|_| LINK)?;
        if self == Self::Guest {
            let hash = url
                .fragment()
                .and_then(|f| f.strip_prefix("/login/one_time_link?"))
                .ok_or(LINK)?;
            let link = Url::parse(&format!("{server}/?{hash}")).map_err(|_| LINK)?;
            return browser::token(&link, "t").ok_or(LINK);
        }
        if url.fragment().is_some() {
            return Err(LINK);
        }
        browser::token(&url, "token").ok_or(LINK)
    }
}
/// Request payloads may contain secrets. Never serialize them to a profile.
pub enum Action {
    Request(Topic, String),
    Confirm(Topic, String, String),
    Create {
        username: String,
        email: String,
        password: String,
        invite: String,
    },
    Desktop(Grant),
}
pub enum Outcome {
    Sent(Topic),
    PasswordChanged,
    Verified,
    Created(String),
    UsePassword,
    Signed(Box<Login>),
}
pub fn email(value: &str) -> Result<&str> {
    let value = value.trim();
    if value.contains(char::is_whitespace)
        || !value.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.is_empty() && !domain.contains('@')
        })
    {
        return Err("Enter a valid email address.");
    }
    Ok(value)
}
pub fn rejected(error: &Value) -> &'static str {
    let id = error["id"].as_str().unwrap_or_default();
    if id.contains("username_exists") || id.contains("username_taken") {
        "That username is already in use."
    } else if id.contains("email_exists") || id.contains("email_taken") {
        "This email already has an account. Sign in or reset your password."
    } else if id.contains("invalid_email")
        || id.contains("not_allowed_domain")
        || id.contains("restricted_domain")
    {
        "Check the email address and the domains allowed by this server."
    } else if id.contains("password") && !id.contains("token") {
        PASSWORD
    } else if id.contains("token") || id.contains("bad_link") || id.contains("invite") {
        "This link is invalid or has expired. Request a new one."
    } else if id.contains("username") {
        "Use a different username."
    } else if id.contains("open_server") || id.contains("signup_disabled") {
        "Account creation is restricted on this server."
    } else {
        "The server rejected this request. Check the details and try again."
    }
}

impl Action {
    fn payload(&self, server: &str) -> Result<(String, Value)> {
        let (path, body) = match self {
            Self::Request(Topic::Email, to) => {
                ("users/email/verify/send", json!({"email":email(to)?}))
            }
            Self::Request(Topic::Password, to) => {
                ("users/password/reset/send", json!({"email":email(to)?}))
            }
            Self::Request(Topic::Guest, to) => ("users/login/type", json!({"login_id":email(to)?})),
            Self::Confirm(topic, raw, password) => {
                let code = topic.code(server, raw)?;
                match topic {
                    Topic::Email => ("users/email/verify", json!({"token":code})),
                    Topic::Guest => ("users/login", json!({"magic_link_token":code})),
                    Topic::Password if password.is_empty() => return Err(PASSWORD),
                    Topic::Password => (
                        "users/password/reset",
                        json!({"token":code,"new_password":password}),
                    ),
                }
            }
            Self::Desktop(grant) => {
                if grant.server != server {
                    return Err(LINK);
                }
                ("users/login/desktop_token", json!({"token":grant.code}))
            }
            Self::Create {
                username,
                email: to,
                password,
                invite,
            } => {
                let name = username.trim();
                if name.is_empty() || name.contains(char::is_whitespace) {
                    return Err("Enter a username without spaces.");
                }
                if password.is_empty() {
                    return Err(PASSWORD);
                }
                let body = json!({"email":email(to)?,"password":password,"username":name});
                let route = if invite.trim().is_empty() {
                    "users".to_owned()
                } else {
                    let (key, value) = crate::teams::registration(server, invite)?;
                    format!("users?{key}={value}")
                };
                return Ok((route, body));
            }
        };
        Ok((path.into(), body))
    }
    /// Run on a worker. All links are resolved against the entered server.
    ///
    /// # Errors
    /// Invalid or expired links, incomplete fields, network failure or rejected requests.
    pub fn run(self, input: &str) -> Attempt<Outcome> {
        let server = address(input)?;
        let (path, body) = self.payload(&server)?;
        let reply = client()?
            .post(format!("{server}/api/v4/{path}"))
            .json(&body)
            .send()
            .map_err(Failure::connection)?;
        let status = reply.status();
        let sign_in = matches!(self, Self::Desktop(_) | Self::Confirm(Topic::Guest, ..));
        if !status.is_success() {
            let secrets = body
                .as_object()
                .into_iter()
                .flat_map(|o| o.values())
                .filter_map(Value::as_str)
                .chain(path.split_once('=').map(|p| p.1))
                .collect::<Vec<_>>();
            return Err(Failure::response(reply, &secrets, |data| {
                match status.as_u16() {
                    429 => RATE,
                    401 if sign_in => "Sign-in link rejected or expired. Start a new sign-in.",
                    _ if sign_in => login_error(data),
                    _ => rejected(data),
                }
            }));
        }
        if sign_in {
            let (secret, cookies, _) = session_token(reply, &[])?;
            return Ok(Outcome::Signed(Box::new(Login {
                server,
                secret,
                cookies: Some(Box::new(cookies)),
                user: String::new(),
                code: String::new(),
                managed: true,
                ..Login::default()
            })));
        }
        let data = read(reply).map_err(|_| Failure::invalid(status))?;
        match self {
            Self::Request(Topic::Guest, _) if data["is_deactivated"] == true => {
                Err(login_error(&json!({"id":"api.user.login.inactive.app_error"})).into())
            }
            Self::Request(Topic::Guest, _) if data["auth_service"] != "magic_link" => {
                Ok(Outcome::UsePassword)
            }
            Self::Request(Topic::Guest, _) => Ok(Outcome::Sent(Topic::Guest)),
            Self::Create { username, .. }
                if data["id"].as_str().is_some_and(crate::quote::safe_id) =>
            {
                Ok(Outcome::Created(username.trim().to_owned()))
            }
            _ if data["status"] != "OK" => Err(INVALID.into()),
            Self::Request(topic, _) => Ok(Outcome::Sent(topic)),
            Self::Confirm(Topic::Password, ..) => Ok(Outcome::PasswordChanged),
            Self::Confirm(Topic::Email, ..) => Ok(Outcome::Verified),
            _ => Err(INVALID.into()),
        }
    }
}
