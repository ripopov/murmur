use super::{Action, Result, Site, Url, Value, flag, label};
use email_address::{EmailAddress, Options};
use std::time::{Duration, Instant};

mod error;

const WRONG: &str = "Use the return link from this sign-in attempt on the same server.";
#[derive(Clone)]
pub struct Provider {
    pub title: String,
    pub service: &'static str,
    route: &'static str,
}
impl Provider {
    pub(super) fn list(data: &Value) -> Vec<Self> {
        [
            (
                "EnableSignUpWithGitLab",
                "GitLabButtonText",
                "GitLab",
                "oauth/gitlab/login",
            ),
            ("EnableSignUpWithGoogle", "", "Google", "oauth/google/login"),
            (
                "EnableSignUpWithOffice365",
                "",
                "Entra ID",
                "oauth/office365/login",
            ),
            (
                "EnableSignUpWithOpenId",
                "OpenIdButtonText",
                "OpenID",
                "oauth/openid/login",
            ),
            (
                "EnableSaml",
                "SamlLoginButtonText",
                "SAML",
                "login/sso/saml",
            ),
        ]
        .into_iter()
        .filter(|(key, ..)| flag(data, key, false))
        .map(|(_, key, name, route)| Self {
            title: label(data, key, name),
            service: name,
            route,
        })
        .collect()
    }
}

/// One external browser round trip. Neither nonce nor response is persisted.
pub struct Browser {
    server: String,
    nonce: String,
    started: Instant,
    pub url: String,
    pub provider: Provider,
}

impl Site {
    #[must_use]
    pub fn begin(&self, index: usize) -> Option<Browser> {
        let mut browser = Browser {
            url: String::new(),
            server: self.server.clone(),
            provider: self.providers.get(index)?.clone(),
            nonce: String::new(),
            started: Instant::now(),
        };
        browser.restart("").ok()?;
        Some(browser)
    }
}

/// Compare the full origin and installation path, including the port. Never
/// follow the `redirect_to` hint from a browser link during authentication.
pub(super) fn checked(server: &str, raw: &str, path: &str) -> Result<Url> {
    if raw.len() > 8192 || raw.contains('\\') || raw.chars().any(char::is_control) {
        return Err(WRONG);
    }
    let base = Url::parse(server).map_err(|_| WRONG)?;
    let link = raw
        .strip_prefix("mattermost://")
        .map_or_else(
            || Url::parse(raw),
            |rest| Url::parse(&format!("{}://{rest}", base.scheme())),
        )
        .map_err(|_| WRONG)?;
    if link.origin() != base.origin()
        || link.password().is_some()
        || !link.username().is_empty()
        || link.path().trim_end_matches('/')
            != format!("{}/{}", base.path().trim_end_matches('/'), path)
    {
        return Err(WRONG);
    }
    Ok(link)
}
pub(super) fn token(url: &Url, key: &str) -> Option<String> {
    let mut values = url.query_pairs().filter(|(k, _)| k == key);
    let value = values.next()?.1;
    (values.next().is_none()
        && value.len() == 64
        && value.bytes().all(|c| c.is_ascii_alphanumeric()))
    .then(|| value.into_owned())
}

pub struct Grant {
    pub(super) server: String,
    pub(super) code: String,
}
impl Browser {
    #[must_use]
    pub fn supports_hint(&self) -> bool {
        self.provider.route.starts_with("oauth/")
    }

    /// Begin a fresh attempt, invalidating any earlier callback. An OAuth
    /// login hint is opt-in. Never infer it from another form or saved login.
    ///
    /// # Errors
    /// Invalid hints and unsupported providers leave the current attempt intact.
    pub fn restart(&mut self, work_email: &str) -> Result<()> {
        let hint = work_email.trim();
        let rules = Options::default()
            .without_display_text()
            .without_domain_literal();
        if !hint.is_empty()
            && (!self.supports_hint()
                || hint.len() > 254
                || hint.chars().any(|c| c.is_whitespace() || c.is_control())
                || EmailAddress::parse_with_options(hint, rules).is_err())
        {
            return Err("Enter a work email or leave it blank.");
        }
        self.renew(self.provider.route, hint)
    }

    /// The website forwards its query to the user's chosen SSO provider.
    /// Only send a fresh desktop challenge, never the previous login hint.
    ///
    /// # Errors
    /// The server address must be a valid URL.
    pub fn choose_on_website(&mut self) -> Result<()> {
        self.renew("login", "")
    }

    fn renew(&mut self, route: &str, hint: &str) -> Result<()> {
        let mut url = Url::parse(&format!("{}/{route}", self.server)).map_err(|_| WRONG)?;
        let nonce = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        url.query_pairs_mut().append_pair("desktop_token", &nonce);
        if !hint.is_empty() {
            url.query_pairs_mut().append_pair("login_hint", hint);
        }
        self.nonce = nonce;
        self.url = url.into();
        self.started = Instant::now();
        Ok(())
    }

    /// Consume the nonce only after matching the complete browser response.
    ///
    /// # Errors
    /// Foreign, malformed, expired or reused links cannot create a session.
    pub fn accept(&mut self, raw: &str) -> Result<Action> {
        if self.nonce.is_empty() || self.started.elapsed() >= Duration::from_mins(15) {
            return Err("This sign-in attempt is no longer active. Start a new one.");
        }
        let url = checked(&self.server, raw.trim(), "login/desktop")?;
        if url.fragment().is_some() || token(&url, "client_token").as_deref() != Some(&self.nonce) {
            return Err(WRONG);
        }
        let code = token(&url, "server_token").ok_or(WRONG)?;
        self.nonce.clear();
        Ok(Action::Desktop(Grant {
            server: self.server.clone(),
            code,
        }))
    }
}
