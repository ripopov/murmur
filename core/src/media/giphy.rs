//! Mattermost's optional GIPHY picker. The API key belongs only to the
//! catalogue request. No account headers, cookies, redirect following,
//! speculative searches or persistent result cache.
use super::{Raster, bounded};
use crate::{Result, auth::flag, field, markup::Edit};
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde_json::Value;
use std::{ops::Range, time::Duration};
use zeroize::Zeroizing;

const NETWORK: &str = "Could not reach GIPHY. Check the connection and retry.";
const INVALID: &str = "GIPHY returned an unreadable result";
const THROTTLED: &str = "Too many GIF requests. Try again later.";
const KEY: &str = "GIPHY rejected the server’s key";
const LIMIT: usize = 10;
pub const QUERY_LIMIT: usize = 50;
pub const TOO_LONG: &str = "Search for up to 50 characters";

/// Read from authenticated client configuration only. No Debug or Serialize.
#[derive(Clone, PartialEq, Eq)]
pub struct Provider {
    key: Zeroizing<String>,
    endpoint: Endpoint,
}

/// Keep media endpoints separate from search. Only the current page can
/// reference these URLs. The draft keeps just the selected Markdown image.
#[derive(Clone)]
pub struct Gif {
    pub title: String,
    full: String,
    small: String,
}
pub struct Page {
    pub items: Vec<Gif>,
    pub next: Option<u16>,
}

// The desktop smoke tests can exercise the entire HTTP path offline.
// Only a synthetic key and an explicitly isolated process may use the
// fixture, and it can never receive a real API key.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Endpoint {
    #[default]
    Direct,
    #[cfg(any(test, debug_assertions))]
    Fixture(u16),
}

impl Endpoint {
    pub(super) fn address(self, url: &str) -> String {
        match self {
            Self::Direct => url.to_owned(),
            #[cfg(any(test, debug_assertions))]
            Self::Fixture(port) => format!(
                "http://127.0.0.1:{port}/{}",
                url.trim_start_matches("https://")
            ),
        }
    }
    fn client(self) -> Result<Client> {
        let builder = crate::tls::http()?
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .redirect(Policy::none());
        let builder = match self {
            Self::Direct => builder.https_only(true),
            #[cfg(any(test, debug_assertions))]
            Self::Fixture(_) => builder.no_proxy(),
        };
        builder.build().map_err(|_| NETWORK)
    }
}

impl Provider {
    pub(crate) fn parse(config: &Value) -> Option<Self> {
        if !flag(config, "EnableEmojiPicker", true) || !flag(config, "EnableGifPicker", false) {
            return None;
        }
        let key = config["GiphySdkKey"].as_str()?.trim();
        if key.is_empty()
            || key.len() > 256
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return None;
        }
        #[cfg(any(test, debug_assertions))]
        let endpoint = if key == "murmur-isolated-gifs"
            && (std::env::var("MURMUR_TEST_KEYRING").as_deref() == Ok("isolated")
                || std::env::var("MURMUR_DESKTOP_RUNNER").as_deref() == Ok("github-hosted"))
        {
            Endpoint::Fixture(std::env::var("MURMUR_GIF_FIXTURE").ok()?.parse().ok()?)
        } else {
            Endpoint::Direct
        };
        #[cfg(not(any(test, debug_assertions)))]
        let endpoint = Endpoint::Direct;
        Some(Self {
            key: Zeroizing::new(key.to_owned()),
            endpoint,
        })
    }

    pub(crate) const fn endpoint(&self) -> Endpoint {
        self.endpoint
    }

    /// # Errors
    /// Invalid queries, rate limits and connection errors carry no raw
    /// provider text, client identifier, search text or API key.
    pub fn search(&self, query: &str, offset: u16) -> Result<(Page, Loader)> {
        let locale = sys_locale::get_locale().unwrap_or_default();
        let lang = locale
            .split(['-', '_'])
            .next()
            .filter(|s| s.len() == 2 && s.bytes().all(|c| c.is_ascii_alphabetic()))
            .unwrap_or("en");
        self.load(query, offset, lang, self.endpoint())
    }
    fn load(
        &self,
        query: &str,
        offset: u16,
        language: &str,
        endpoint: Endpoint,
    ) -> Result<(Page, Loader)> {
        if query.chars().count() > QUERY_LIMIT {
            return Err(TOO_LONG);
        }
        if offset > 499 {
            return Err(INVALID);
        }
        let mut url = Url::parse(if query.is_empty() {
            "https://api.giphy.com/v1/gifs/trending"
        } else {
            "https://api.giphy.com/v1/gifs/search"
        })
        .map_err(|_| INVALID)?;
        url.query_pairs_mut()
            .append_pair("api_key", self.key.as_str())
            .append_pair("rating", "g")
            .append_pair("limit", &LIMIT.to_string())
            .append_pair("offset", &offset.to_string());
        if !query.is_empty() {
            url.query_pairs_mut()
                .append_pair("q", query)
                .append_pair("lang", language);
        }
        let client = endpoint.client()?;
        let reply = client
            .get(endpoint.address(url.as_str()))
            .send()
            .map_err(|_| NETWORK)?;
        match reply.status().as_u16() {
            200 => (),
            401 | 403 => return Err(KEY),
            429 => return Err(THROTTLED),
            _ => return Err(NETWORK),
        }
        let raw = bounded(reply, 2 * 1024 * 1024).map_err(|_| INVALID)?;
        let page = Page::parse(&serde_json::from_slice(&raw).map_err(|_| INVALID)?, offset)?;
        Ok((page, Loader { client, endpoint }))
    }
}

#[derive(Clone)]
pub struct Loader {
    client: Client,
    endpoint: Endpoint,
}
impl Loader {
    /// # Errors
    /// Invalid, excessively large or unavailable preview images are
    /// recoverable. The associated text label still works.
    pub fn preview(&self, gif: &Gif) -> Result<Raster> {
        let reply = self
            .client
            .get(self.endpoint.address(&gif.small))
            .send()
            .map_err(|_| NETWORK)?;
        if !reply.status().is_success() {
            return Err(NETWORK);
        }
        super::inline_raster(bounded(reply, 2 * 1024 * 1024)?, 2_097_152)
    }
}

pub(crate) fn media(url: &str) -> bool {
    url.len() <= 4096
        && url.starts_with("https://")
        && !url.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\\' | '(' | ')')
        })
        && Url::parse(url).is_ok_and(|s| {
            matches!(
                s.host_str(),
                Some(
                    "media.giphy.com"
                        | "media0.giphy.com"
                        | "media1.giphy.com"
                        | "media2.giphy.com"
                        | "media3.giphy.com"
                        | "media4.giphy.com"
                        | "i.giphy.com"
                )
            ) && s.username().is_empty()
                && s.password().is_none()
                && s.port().is_none()
                && s.path().starts_with("/media/")
                && std::path::Path::new(s.path())
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
                && !s
                    .query_pairs()
                    .any(|(key, _)| key.eq_ignore_ascii_case("api_key"))
        })
}

impl Page {
    fn parse(value: &Value, offset: u16) -> Result<Self> {
        let rows = value["data"].as_array().ok_or(INVALID)?;
        if rows.len() > LIMIT {
            return Err(INVALID);
        }
        let items = rows.iter().map(Gif::parse).collect::<Result<Vec<_>>>()?;
        let cursor = offset + u16::try_from(items.len()).map_err(|_| INVALID)?;
        let more = value["pagination"]["total_count"]
            .as_u64()
            .map_or(items.len() == LIMIT, |n| u64::from(cursor) < n);
        Ok(Self {
            next: (more && !items.is_empty() && cursor <= 499).then_some(cursor),
            items,
        })
    }
}
impl Gif {
    fn parse(row: &Value) -> Result<Self> {
        let images = &row["images"];
        let full = field(&images["fixed_height"], "url");
        if !media(&full) {
            return Err(INVALID);
        }
        let small = images["fixed_height_small"]["url"]
            .as_str()
            .filter(|s| media(s))
            .unwrap_or(&full)
            .to_owned();
        let title = field(row, "title")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let title = if title.is_empty() {
            "GIF".into()
        } else {
            title.chars().take(240).collect()
        };
        Ok(Self { title, full, small })
    }
    #[must_use]
    pub fn source(&self) -> &str {
        &self.full
    }

    /// Replace the selected text and keep the composer ready for a caption.
    #[must_use]
    pub fn insert(&self, body: &str, range: Range<usize>) -> Option<Edit> {
        body.get(range.clone())?;
        let lead = if body[..range.start].ends_with(char::is_whitespace) || range.start == 0 {
            ""
        } else {
            " "
        };
        let tail = if body[range.end..].starts_with(char::is_whitespace) {
            ""
        } else {
            " "
        };
        let label = self
            .title
            .replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]");
        Some(Edit::replace(
            range,
            format!("{lead}![{label}]({}){tail}", self.full),
        ))
    }
}

#[cfg(test)]
mod tests;
