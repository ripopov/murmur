//! A cookie jar belongs to one login. Even sibling ports on the same host
//! are separate accounts for the purposes of Mattermost authentication.
use crate::Result;
use cookie_store::{Cookie, CookieStore, RawCookie};
use reqwest::{
    Url,
    header::{AUTHORIZATION, COOKIE, HeaderMap, HeaderValue, SET_COOKIE},
};
use zeroize::Zeroizing;

const TOKEN: &str = "MMAUTHTOKEN";
const CSRF: &str = "MMCSRF";
const CSRF_HEADER: &str = "x-csrf-token";
const INVALID: &str = "The server returned invalid session cookies.";

/// Ephemeral login response, only used between the browser grant and /users/me.
#[derive(Clone, Default)]
pub struct Cookies {
    origin: Option<Url>,
    store: CookieStore,
}

fn sensitive(value: &str) -> Result<HeaderValue> {
    let mut field = HeaderValue::from_str(value).map_err(|_| INVALID)?;
    field.set_sensitive(true);
    Ok(field)
}

fn safe_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 4096
        && token
            .bytes()
            .all(|c| c.is_ascii_graphic() && !matches!(c, b';' | b',' | b'"' | b'\\'))
}

impl Cookies {
    pub(crate) fn from_response(url: &Url, headers: &HeaderMap) -> Self {
        let mut jar = Self {
            origin: Some(url.clone()),
            ..Self::default()
        };
        jar.update(url, headers);
        jar
    }

    fn matches(&self, url: &Url) -> bool {
        self.origin
            .as_ref()
            .is_some_and(|origin| origin.origin() == url.origin())
    }

    fn update(&mut self, url: &Url, headers: &HeaderMap) {
        if !self.matches(url) {
            return;
        }
        for field in headers.get_all(SET_COOKIE) {
            let Ok(text) = field.to_str() else { continue };
            if text.len() > 4096 {
                continue;
            }
            let Ok(mut cookie) = RawCookie::parse(text) else {
                continue;
            };
            if let Some(key) = [TOKEN, CSRF, "MMUSERID"]
                .into_iter()
                .find(|key| cookie.name().eq_ignore_ascii_case(key))
            {
                cookie.set_name(key);
                // Older Mattermost responses omit Path even for the three
                // session cookies shared by /users/login and the WebSocket.
                if cookie.path().is_none() {
                    cookie.set_path("/");
                }
            }
            if cookie.value().is_empty() {
                cookie.make_removal();
            }
            let Ok(parsed) = Cookie::try_from_raw_cookie(&cookie, url) else {
                continue;
            };
            if self.store.iter_any().count() < 128
                || parsed.domain.as_cow().is_some_and(|domain| {
                    self.store
                        .contains_any(&domain, &parsed.path, parsed.name())
                })
            {
                let _ = self.store.insert(parsed.into_owned(), url);
            }
        }
    }

    pub(crate) fn token(&self) -> Option<&str> {
        self.store
            .get_request_values(self.origin.as_ref()?)
            .find_map(|(name, value)| (name == TOKEN && safe_token(value)).then_some(value))
    }
}

pub(super) struct Identity {
    jar: Cookies,
    token: Zeroizing<String>,
}

impl Identity {
    pub(super) fn new(base: &Url, token: &str, mut jar: Cookies) -> Result<Self> {
        if !safe_token(token) || (jar.origin.is_some() && !jar.matches(base)) {
            return Err(INVALID);
        }
        jar.origin = Some(base.clone());
        Ok(Self {
            jar,
            token: Zeroizing::new(token.to_owned()),
        })
    }

    pub(super) fn update(&mut self, url: &Url, headers: &HeaderMap) {
        self.jar.update(url, headers);
    }

    pub(super) fn clear(&mut self) {
        self.jar.store.clear();
        self.token.clear();
    }

    pub(super) fn apply(&self, headers: &mut HeaderMap, url: &Url, mutation: bool) -> Result<()> {
        headers.remove(AUTHORIZATION);
        headers.remove(COOKIE);
        headers.remove(CSRF_HEADER);
        if self.token.is_empty() || !self.jar.matches(url) {
            return Err("The account does not match the request.");
        }
        let mut values = Zeroizing::new(String::new());
        let mut has_token = false;
        for (name, value) in self.jar.store.get_request_values(url) {
            if name == TOKEN {
                if has_token || !safe_token(value) {
                    continue;
                }
                has_token = true;
            }
            if name == CSRF && mutation && !headers.contains_key(CSRF_HEADER) {
                headers.insert(CSRF_HEADER, sensitive(value)?);
            }
            if !values.is_empty() {
                values.push_str("; ");
            }
            values.push_str(name);
            values.push('=');
            values.push_str(value);
        }
        if !has_token {
            if !values.is_empty() {
                values.push_str("; ");
            }
            values.push_str("MMAUTHTOKEN=");
            values.push_str(&self.token);
        }
        headers.insert(COOKIE, sensitive(&values)?);
        Ok(())
    }
}
