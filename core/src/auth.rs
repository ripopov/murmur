//! Public sign-in metadata, one-time actions and session validation.
//! Never forward credentials through a redirect or display an API error body.
mod access;
pub(crate) use access::email;
mod browser;
#[cfg(test)]
mod tests;

pub use crate::accounts::WRONG_USER;
use crate::{Login, Result, field, origin};
pub use access::{Action, Outcome, Topic};
pub use browser::{Browser, Provider};
use reqwest::{
    Url,
    blocking::{Client, Response},
};
use serde_json::Value;
use std::{io::Read, time::Duration};

const INVALID: &str = "The server returned an invalid response";
const RATE: &str = "Too many attempts. Wait a moment and try again.";
const LOGIN_FAILED: &str = "Check your sign-in details and try again.";
const OFFLINE: &str = "Cannot reach this server. Check your connection or VPN.";
pub const EXPIRED: &str = "Your session expired. Sign in again to continue.";
pub const INTERRUPTED: &str =
    "Cannot verify this session right now. Check the server or VPN, then retry.";
pub const VERIFY: &str = "Verify your email address before signing in.";
pub const MFA: &str = "Enter a current authentication code to continue.";

/// Accept a hostname or a full server URL, preserving installation subpaths.
///
/// # Errors
/// Invalid addresses, credentials, query strings and insecure remote schemes are rejected.
pub fn address(input: &str) -> Result<String> {
    let value = input.trim();
    if value.is_empty()
        || value.starts_with('/')
        || value.contains(['\\', '?', '#', '@'])
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Enter a server address without credentials or a query");
    }
    if value.contains("://") {
        origin(value)
    } else {
        origin(&format!("https://{value}"))
    }
}
pub(super) fn client() -> Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| OFFLINE)
}
fn network(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "The server took too long to respond. Try again."
    } else if error.is_connect() {
        "Connection failed. Check the server address, certificate and VPN."
    } else {
        OFFLINE
    }
}
fn read(reply: Response) -> Result<Value> {
    let mut body = vec![];
    reply
        .take(131_073)
        .read_to_end(&mut body)
        .map_err(|_| OFFLINE)?;
    if body.len() > 131_072 {
        return Err(INVALID);
    }
    serde_json::from_slice(&body).map_err(|_| INVALID)
}
fn flag(config: &Value, key: &str, default: bool) -> bool {
    match &config[key] {
        Value::Bool(v) => *v,
        Value::String(s) => s.eq_ignore_ascii_case("true"),
        _ => default,
    }
}
pub(crate) fn label(config: &Value, key: &str, default: &str) -> String {
    let name = field(config, key)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let text: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(80)
        .collect();
    if text.is_empty() {
        default.to_owned()
    } else {
        text
    }
}
fn link(config: &Value, key: &str) -> Option<String> {
    let text = config[key].as_str()?;
    let url = Url::parse(text).ok()?;
    (url.scheme() == "https" && url.username().is_empty() && url.password().is_none())
        .then(|| url.to_string())
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Signup {
    #[default]
    Disabled,
    Invitation,
    Open,
}
#[derive(Clone)]
pub struct Site {
    pub server: String,
    pub name: String,
    pub hint: String,
    pub providers: Vec<Provider>,
    pub password: bool,
    pub signup: Signup,
    pub reset: bool,
    pub reset_url: Option<String>,
    pub magic: bool,
    pub password_hint: String,
    pub terms: Option<String>,
    pub privacy: Option<String>,
}
impl Site {
    fn parse(server: String, config: &Value) -> Self {
        let ldap = flag(config, "EnableSignInWithLDAP", false) || flag(config, "EnableLdap", false);
        let email = flag(config, "EnableSignInWithEmail", !ldap);
        let user = flag(config, "EnableSignInWithUsername", !ldap);
        let hint = match (ldap, email, user) {
            (true, false, false) => label(config, "LdapLoginFieldName", "LDAP login"),
            (false, true, false) => "Email".into(),
            (false, false, true) => "Username".into(),
            _ => "Username or email".into(),
        };
        let signup = if !flag(config, "EnableUserCreation", false)
            || !flag(config, "EnableSignUpWithEmail", false)
        {
            Signup::Disabled
        } else if flag(config, "EnableOpenServer", false) {
            Signup::Open
        } else {
            Signup::Invitation
        };
        let minimum = config["PasswordMinimumLength"]
            .as_u64()
            .or_else(|| config["PasswordMinimumLength"].as_str()?.parse().ok())
            .unwrap_or(8);
        let mut rules = vec![format!("At least {minimum} characters")];
        for (setting, rule) in [
            ("Lowercase", "lowercase"),
            ("Uppercase", "uppercase"),
            ("Number", "a number"),
            ("Symbol", "a symbol"),
        ] {
            if flag(config, &format!("PasswordRequire{setting}"), false) {
                rules.push(rule.to_owned());
            }
        }
        Self {
            server,
            name: label(config, "SiteName", "Mattermost"),
            hint,
            providers: Provider::list(config),
            password: email || user || ldap,
            signup,
            reset: flag(config, "PasswordEnableForgotLink", true),
            reset_url: link(config, "ForgotPasswordLink"),
            magic: flag(config, "EnableGuestAccounts", false)
                && flag(config, "EnableGuestMagicLink", false),
            password_hint: rules.join(", "),
            terms: link(config, "TermsOfServiceLink"),
            privacy: link(config, "PrivacyPolicyLink"),
        }
    }

    /// Probe only public config. Follow up to three same-origin redirects.
    ///
    /// # Errors
    /// Invalid addresses, unsafe redirects, network and configuration failures.
    pub fn discover(input: &str) -> Result<Self> {
        let server = address(input)?;
        let mut at = Url::parse(&format!("{server}/api/v4/config/client?format=old"))
            .map_err(|_| INVALID)?;
        let http = client()?;
        for _ in 0..4 {
            let response = http
                .get(at.clone())
                .header("Accept", "application/json")
                .timeout(Duration::from_secs(5))
                .send()
                .map_err(|e| network(&e))?;
            if response.status().is_redirection() {
                let next = response
                    .headers()
                    .get("Location")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| at.join(v).ok())
                    .ok_or(INVALID)?;
                if next.origin() != at.origin()
                    || !next.username().is_empty()
                    || next.password().is_some()
                    || next.fragment().is_some()
                {
                    return Err(
                        "This server redirects to a different address. Enter its final URL.",
                    );
                }
                at = next;
                continue;
            }
            if !response.status().is_success() {
                return Err("Unable to read server sign-in settings");
            }
            let data = read(response)?;
            if !data.is_object()
                || data.get("SiteName").is_none() && data.get("EnableSignInWithEmail").is_none()
            {
                return Err("This address did not return Mattermost settings");
            }
            return Ok(Self::parse(server, &data));
        }
        Err("Too many server redirects")
    }
}

pub(super) fn login_error(error: &Value) -> &'static str {
    match error["id"].as_str().unwrap_or_default() {
        "api.user.login.inactive.app_error" => {
            "This account is deactivated. Contact your administrator."
        }
        "api.user.login.not_verified.app_error" => VERIFY,
        "api.user.check_user_login_attempts.too_many.app_error" => RATE,
        "api.user.login.client_side_cert.certificate.app_error" => {
            "This server requires a client certificate."
        }
        "api.user.login.blank_pwd.app_error" => "Enter a password.",
        id if id
            .split('.')
            .any(|p| p.starts_with("mfa") || p.contains("_mfa")) =>
        {
            MFA
        }
        _ => LOGIN_FAILED,
    }
}
fn session_token(reply: Response) -> Result<String> {
    let status = reply.status();
    if status.as_u16() == 429 {
        return Err(RATE);
    }
    if status.is_server_error() {
        return Err(OFFLINE);
    }
    if !status.is_success() {
        return Err(login_error(&read(reply).unwrap_or_default()));
    }
    reply
        .headers()
        .get("Token")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .ok_or(INVALID)
}
// Let the server identify the desktop platform in the user's session list.
// Do not send a machine name, installation identifier or OS build number.
fn login_agent() -> String {
    let platform = match std::env::consts::OS {
        "linux" => "X11; Linux",
        "windows" => "Windows",
        other => other,
    };
    format!("Murmur/{} ({platform})", env!("CARGO_PKG_VERSION"))
}
pub(super) fn sign_in(http: &Client, server: &str, input: &Login) -> Result<String> {
    if input.user.trim().is_empty() || input.secret.is_empty() {
        return Err(LOGIN_FAILED);
    }
    let res = http
        .post(format!("{server}/api/v4/users/login"))
        .header(reqwest::header::USER_AGENT, login_agent())
        .json(&input.password_request())
        .send()
        .map_err(|e| network(&e))?;
    session_token(res)
}
pub(super) fn who(reply: Response) -> Result<(String, String)> {
    let status = reply.status();
    let data = read(reply).map_err(|_| INTERRUPTED)?;
    if status.as_u16() == 401
        && data["status_code"] == 401
        && data["id"].as_str().is_some_and(|id| {
            id.starts_with("api.context.") || id.starts_with("api.user.get_user.")
        })
    {
        return Err(EXPIRED);
    }
    if !status.is_success() {
        return Err(INTERRUPTED);
    }
    let id = field(&data, "id");
    if !crate::quote::safe_id(&id) {
        return Err(INTERRUPTED);
    }
    let username = label(&data, "username", "");
    Ok((id, username))
}
