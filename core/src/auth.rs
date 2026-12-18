//! Public sign-in metadata, one-time actions and session validation.
//! Never forward credentials through a redirect or display an API error body.
mod failure;
pub use failure::{Attempt, Failure};
mod access;
pub(crate) use access::{email, rejected};
mod browser;
mod password;
pub(crate) use password::Rules;
#[cfg(test)]
mod tests;

pub use crate::accounts::WRONG_USER;
use crate::{Login, Result, field};
mod server;
pub use access::{Action, Outcome, Topic};
pub use browser::{Browser, Provider};
use reqwest::{
    Url,
    blocking::{Client, Response},
};
use serde_json::Value;
pub use server::{HttpServer, address, approved_address};
pub(crate) use server::{origin, remote_http, saved_address};
use std::{
    io::Read,
    time::{Duration, Instant},
};

const INVALID: &str = "The server returned an invalid response";
const RATE: &str = "Too many attempts. Wait a moment and try again.";
const LOGIN_FAILED: &str = "Check your sign-in details and try again.";
const OFFLINE: &str = "Cannot reach this server. Check your connection or VPN.";
pub const EXPIRED: &str = "Your session expired. Sign in again to continue.";
pub const INTERRUPTED: &str =
    "Cannot verify this session right now. Check the server or VPN, then retry.";
pub const VERIFY: &str = "Verify your email address before signing in.";
pub const MASKED_LOGIN: &str = "Check your username, email or password.";
pub const MFA: &str = "Enter a current authentication code to continue.";

pub(super) fn client() -> Result<Client> {
    crate::tls::http()?
        .default_headers(crate::transport::profile())
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| OFFLINE)
}
pub(crate) fn read(reply: Response) -> Result<Value> {
    let mut body = zeroize::Zeroizing::new(Vec::new());
    reply
        .take(131_073)
        .read_to_end(&mut body)
        .map_err(|_| OFFLINE)?;
    if body.len() > 131_072 {
        return Err(INVALID);
    }
    serde_json::from_slice(&body).map_err(|_| INVALID)
}
pub(crate) fn flag(config: &Value, key: &str, default: bool) -> bool {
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
    signing_key: Option<Vec<u8>>,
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
        let directory = || label(config, "LdapLoginFieldName", "LDAP login");
        let hint = match (ldap, email, user) {
            (true, true, true) => format!("Email, username or {}", directory()),
            (true, true, false) => format!("Email or {}", directory()),
            (true, false, true) => format!("Username or {}", directory()),
            (true, false, false) => directory(),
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
        Self {
            server,
            name: label(config, "SiteName", "Mattermost"),
            hint,
            providers: Provider::list(config),
            signing_key: config["AsymmetricSigningPublicKey"]
                .as_str()
                .filter(|s| s.len() <= 512)
                .and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()),
            password: email || user || ldap,
            signup,
            reset: flag(config, "PasswordEnableForgotLink", true),
            reset_url: link(config, "ForgotPasswordLink"),
            magic: flag(config, "EnableGuestAccounts", false)
                && flag(config, "EnableGuestMagicLink", false),
            password_hint: Rules::parse(config).hint(),
            terms: link(config, "TermsOfServiceLink"),
            privacy: link(config, "PrivacyPolicyLink"),
        }
    }

    /// Probe only public config. Follow up to three same-origin redirects.
    ///
    /// # Errors
    /// Invalid addresses, unsafe redirects, network and configuration failures.
    pub fn discover(input: &str) -> Attempt<Self> {
        Self::discover_approved(input, None)
    }

    /// Probe a server with the exception explicitly selected in the form.
    /// Additional browser and account recovery flows require secure transport.
    ///
    /// # Errors
    /// Invalid addresses, unsafe redirects, network and configuration failures.
    pub fn discover_approved(input: &str, confirmed: Option<&HttpServer>) -> Attempt<Self> {
        let server = approved_address(input, confirmed)?;
        let mut at = Url::parse(&format!("{server}/api/v4/config/client?format=old"))
            .map_err(|_| INVALID)?;
        let http = client()?;
        let deadline = Instant::now() + Duration::from_secs(5);
        for _ in 0..4 {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|t| !t.is_zero())
                .ok_or("The server took too long to return sign-in settings.")?;
            let response = http
                .get(at.clone())
                .header("Accept", "application/json")
                .timeout(remaining)
                .send()
                .map_err(Failure::connection)?;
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
                        "This server redirects to a different address. Enter its final URL.".into(),
                    );
                }
                at = next;
                continue;
            }
            if !response.status().is_success() {
                return Err(Failure::response(
                    response,
                    &[],
                    |_| "Unable to read server sign-in settings",
                ));
            }
            let status = response.status();
            let data = read(response).map_err(|_| Failure::invalid(status))?;
            // Some directory-only installations expose just the sign-in
            // flags. Neither a site name nor an email setting is required.
            if ![
                "SiteName",
                "EnableSignInWithEmail",
                "EnableSignInWithUsername",
                "EnableSignInWithLDAP",
                "EnableLdap",
            ]
            .iter()
            .any(|key| data.get(*key).is_some())
                && Provider::list(&data).is_empty()
            {
                return Err(Failure::status(
                    "This address did not return Mattermost settings",
                    status,
                ));
            }
            let mut site = Self::parse(server, &data);
            if remote_http(&at) {
                site.providers.clear();
                site.signing_key = None;
                site.signup = Signup::Disabled;
                site.magic = false;
                site.reset = false;
                site.reset_url = None;
            }
            return Ok(site);
        }
        Err("Too many server redirects".into())
    }
}

pub(super) fn login_error(error: &Value) -> &'static str {
    match error["id"].as_str().unwrap_or_default() {
        "api.user.login.inactive.app_error" => {
            "This account is deactivated. Contact your administrator."
        }
        "api.user.login.not_verified.app_error" => VERIFY,
        "api.user.check_user_login_attempts.too_many.app_error" => {
            "Account locked. Reset your password or contact your administrator."
        }
        "api.user.check_user_login_attempts.too_many_ldap.app_error" => {
            "Account locked. Contact your directory administrator."
        }
        "api.user.login.use_auth_service.app_error" => {
            "Use the sign-in method required for this account."
        }
        // A server with SSO enabled may mask several different errors with
        // this ID. It does not tell us which method an account requires.
        "api.user.login.invalid_credentials_sso" => MASKED_LOGIN,
        "api.user.login.invalid_credentials_email" => "Check your email address and password.",
        "api.user.login.invalid_credentials_username" => "Check your username and password.",
        "api.user.login_ldap.not_available.app_error"
        | "ent.ldap.do_login.unable_to_connect.app_error"
        | "ent.ldap.do_login.search_ldap_server.app_error" => {
            "Directory sign-in is unavailable. Contact your administrator."
        }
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
fn session_token(reply: Response, secrets: &[&str]) -> Attempt<(String, crate::Cookies, Response)> {
    let status = reply.status();
    if !status.is_success() {
        return Err(Failure::response(reply, secrets, |data| {
            match status.as_u16() {
                429 => RATE,
                500.. => "The server could not complete sign-in.",
                403 if login_error(data) == LOGIN_FAILED => "Access denied.",
                _ => login_error(data),
            }
        }));
    }
    let cookies = crate::Cookies::from_response(reply.url(), reply.headers());
    let token = reply
        .headers()
        .get("Token")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty());
    let secret = token
        .or_else(|| cookies.token())
        .ok_or_else(|| Failure::status("The server did not issue a session token.", status))?;
    if cookies.token().is_some_and(|t| t != secret) {
        return Err(Failure::invalid(status));
    }
    Ok((secret.to_owned(), cookies, reply))
}
pub(super) fn sign_in(
    http: &Client,
    server: &str,
    input: &Login,
) -> Attempt<(String, crate::Cookies, String)> {
    if input.user.trim().is_empty() || input.secret.is_empty() {
        return Err(LOGIN_FAILED.into());
    }
    let res = http
        .post(format!("{server}/api/v4/users/login"))
        .json(&input.password_request())
        .send()
        .map_err(Failure::connection)?;
    let (secret, cookies, reply) = session_token(res, &[&input.secret, input.code.trim()])?;
    // A successful password response identifies the authenticated user. Pin
    // the subsequent session check to it before opening any account storage.
    let (id, _) = who(reply, &[]).map_err(|e| e.context(INVALID))?;
    Ok((secret, cookies, id))
}
pub(super) fn who(reply: Response, secrets: &[&str]) -> Attempt<(String, String)> {
    let status = reply.status();
    if !status.is_success() {
        return Err(Failure::response(reply, secrets, |data| {
            if status.as_u16() == 401
                && data["status_code"] == 401
                && data["id"].as_str().is_some_and(|id| id.starts_with("api."))
            {
                EXPIRED
            } else {
                INTERRUPTED
            }
        }));
    }
    let data = read(reply).map_err(|_| Failure::status(INTERRUPTED, status))?;
    let id = field(&data, "id");
    if !crate::quote::safe_id(&id) {
        return Err(Failure::status(INTERRUPTED, status));
    }
    let username = label(&data, "username", "");
    Ok((id, username))
}
