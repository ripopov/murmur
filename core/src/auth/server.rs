//! Server names and explicit, per-attempt permission for legacy HTTP.
//! Only a user gesture can attach an exception to a Login. Vault entries,
//! public config, callbacks and links never carry that permission.
use crate::Result;
use reqwest::Url;

const ADDRESS: &str = "Enter a server address without credentials or a query";
const INSECURE: &str = "Use HTTPS or confirm the HTTP warning for this server first.";

fn parse(input: &str) -> Result<Url> {
    let value = input.trim();
    if value.is_empty()
        || value.starts_with('/')
        || value.contains(['\\', '?', '#', '@'])
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(ADDRESS);
    }
    let url = if value.contains("://") {
        Url::parse(value)
    } else {
        Url::parse(&format!("https://{value}"))
    }
    .map_err(|_| ADDRESS)?;
    if !matches!(url.scheme(), "https" | "http")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ADDRESS);
    }
    Ok(url)
}

pub fn remote_http(url: &Url) -> bool {
    url.scheme() == "http" && !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn base(url: &Url) -> &str {
    url.as_str().trim_end_matches('/')
}

#[derive(Clone, PartialEq, Eq)]
pub struct HttpServer(String);

impl HttpServer {
    /// Identify an explicit legacy address for the consent control. Never
    /// derive an HTTP destination by downgrading an HTTPS URL.
    #[must_use]
    pub fn from_input(input: &str) -> Option<Self> {
        let url = parse(input).ok()?;
        remote_http(&url).then(|| Self(base(&url).to_owned()))
    }
}

/// Accept a hostname or a full server URL, preserving installation subpaths.
///
/// # Errors
/// Invalid addresses, credentials, query strings and insecure remote schemes are rejected.
pub fn address(input: &str) -> Result<String> {
    approved_address(input, None)
}

/// Resolve the address only when the exact scheme, host, port and installation
/// path were confirmed in this sign-in form.
///
/// # Errors
/// An unsafe or unconfirmed address is rejected before making a request.
pub fn approved_address(input: &str, confirmed: Option<&HttpServer>) -> Result<String> {
    let url = parse(input)?;
    if remote_http(&url) && confirmed.is_none_or(|approved| approved.0 != base(&url)) {
        return Err(INSECURE);
    }
    Ok(base(&url).to_owned())
}

/// Parsing a pinned record is distinct from permission to connect to it.
/// A remembered legacy installation must prompt again on the next launch.
pub fn saved_address(input: &str, verified: bool) -> bool {
    parse(input).is_ok_and(|url| (verified || !remote_http(&url)) && base(&url) == input)
}

pub fn origin(input: &str) -> Result<String> {
    if !input.contains("://") {
        return Err("Enter the full server URL");
    }
    address(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_is_only_for_one_explicit_installation() -> Result<()> {
        let server = "http://intranet.invalid:8065/studio";
        let requested =
            HttpServer::from_input("  HTTP://INTRANET.invalid:8065/studio/ ").ok_or(ADDRESS)?;
        assert!(address(server).is_err());
        assert_eq!(approved_address(server, Some(&requested))?, server);
        assert!(saved_address(server, true));
        assert!(!saved_address(server, false));
        for other in [
            "http://intranet.invalid/studio",
            "http://intranet.invalid:8065/",
            "http://intranet.invalid:8065/studio2",
            "http://elsewhere.invalid:8065/studio",
        ] {
            assert!(approved_address(other, Some(&requested)).is_err());
        }
        for other in [
            "ftp://host",
            "http://a:p@host",
            "http://host#x",
            "http://host?x",
            "http://chat invalid/",
            "http://localhost",
            "http://127.0.0.1",
            "http://[::1]",
            "https://chat.invalid",
            "host",
        ] {
            assert!(HttpServer::from_input(other).is_none());
        }
        assert_eq!(
            address("intranet.invalid:8065/studio/")?,
            "https://intranet.invalid:8065/studio"
        );
        Ok(())
    }
}
