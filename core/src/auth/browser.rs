use super::{Action, Result, Site, Url, Value, flag, label};
use std::time::{Duration, Instant};

const WRONG: &str = "Use the return link from this sign-in attempt on the same server.";
#[derive(Clone)]
pub struct Provider {
    pub title: String,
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
    pub provider: String,
}

impl Site {
    #[must_use]
    pub fn begin(&self, index: usize) -> Option<Browser> {
        let provider = self.providers.get(index)?;
        let nonce = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        Some(Browser {
            url: format!("{}/{}?desktop_token={nonce}", self.server, provider.route),
            server: self.server.clone(),
            provider: provider.title.clone(),
            nonce,
            started: Instant::now(),
        })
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
