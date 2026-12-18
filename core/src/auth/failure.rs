//! User-visible sign-in diagnostics. Keep retry and MFA decisions independent
//! of the server's wording. No raw response, request URL or headers escape.
use super::{INVALID, OFFLINE, read};
use regex::Regex;
use reqwest::{StatusCode, blocking::Response, header::SET_COOKIE};
use serde_json::Value;
use std::{error::Error, fmt, sync::LazyLock};
use zeroize::Zeroizing;

pub type Attempt<T> = Result<T, Failure>;

#[derive(Debug, Clone)]
pub struct Failure {
    /// Local hint or state transition, never supplied by the remote server.
    pub summary: &'static str,
    /// Bounded, plain text suitable for showing or copying from the sign-in form.
    pub details: String,
}

impl From<&'static str> for Failure {
    fn from(summary: &'static str) -> Self {
        Self {
            summary,
            details: String::new(),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.summary)
    }
}

impl Error for Failure {}

static PRIVATE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:[a-z][\w+.-]*://\S+|\b(?:authorization|cookie|set-cookie|(?:mm)?auth(?:token)?|mmcsrf|(?:[\w.-]+_)?(?:token|password|secret|code)|otp)\b["']?\s*[:=]\s*[^\r\n]*|\bbearer\s+\S+)"#
    ).ok()
});

pub(super) fn clean(text: &str, secrets: &[&str]) -> String {
    // Replace before folding whitespace, including secrets containing newlines.
    let mut value = Zeroizing::new(text.to_owned());
    for secret in secrets.iter().copied().filter(|s| !s.is_empty()) {
        if value.contains(secret) {
            value = Zeroizing::new(value.replace(secret, "[redacted]"));
        }
        let encoded = url::form_urlencoded::byte_serialize(secret.as_bytes()).collect::<String>();
        if encoded != secret && value.contains(&encoded) {
            value = Zeroizing::new(value.replace(&encoded, "[redacted]"));
        }
    }
    // A proxy or a misconfigured server might echo credentials other than the
    // ones submitted by the user. Do not copy URLs or header values into a report.
    let Some(private) = PRIVATE.as_ref() else {
        return String::new();
    };
    let plain = private.replace_all(&value, "[redacted]");
    let mut result = String::new();
    let mut space = false;
    for c in plain.chars() {
        if c.is_whitespace() {
            space = !result.is_empty();
        } else if !c.is_control()
            && !matches!(c,'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}')
        {
            if result.len() >= 2048 {
                result.push('…');
                break;
            }
            if space {
                result.push(' ');
                space = false;
            }
            result.push(c);
        }
    }
    result
}

fn identifier(value: &str) -> Option<&str> {
    Some(value).filter(|s| {
        !s.is_empty()
            && s.len() <= 180
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
    })
}

impl Failure {
    pub(crate) fn connection(error: reqwest::Error) -> Self {
        let timeout = error.is_timeout();
        let connect = error.is_connect();
        let error = error.without_url();
        let mut cause: &dyn Error = &error;
        while let Some(source) = cause.source() {
            cause = source;
        }
        let details = clean(&cause.to_string(), &[]);
        let lower = details.to_ascii_lowercase();
        let summary = if timeout {
            "The server took too long to respond. Try again."
        } else if lower.contains("certificate") || lower.contains("unknownissuer") {
            "TLS certificate verification failed."
        } else if lower.contains("tls") || lower.contains("ssl") {
            "Secure connection failed."
        } else if lower.contains("dns") || lower.contains("lookup address") {
            "Could not resolve the server address."
        } else if connect {
            "Connection failed. Check the server address and VPN."
        } else {
            OFFLINE
        };
        Self { summary, details }
    }

    /// Only a saved token can be rechecked. An unrecognized response to
    /// /users/me may be a VPN gateway, even when it returns HTTP 200 or 401.
    #[must_use]
    pub fn retry_saved_session(&self) -> bool {
        self.summary == super::INTERRUPTED
    }

    pub(crate) const fn context(mut self, summary: &'static str) -> Self {
        self.summary = summary;
        self
    }

    pub(super) fn status(summary: &'static str, status: StatusCode) -> Self {
        Self {
            summary,
            details: format!("HTTP {status}"),
        }
    }

    pub(super) fn response(
        reply: Response,
        secrets: &[&str],
        classify: impl FnOnce(&Value) -> &'static str,
    ) -> Self {
        let status = reply.status();
        let mut hidden = Zeroizing::new(Vec::new());
        if let Some(token) = reply.headers().get("token").and_then(|v| v.to_str().ok()) {
            hidden.push(token.to_owned());
        }
        for field in reply.headers().get_all(SET_COOKIE) {
            if let Some(cookie) = field
                .to_str()
                .ok()
                .and_then(|s| cookie_store::RawCookie::parse(s).ok())
            {
                hidden.push(cookie.value().to_owned());
            }
        }
        let request_id = reply
            .headers()
            .get("X-Request-ID")
            .and_then(|value| value.to_str().ok())
            .and_then(identifier)
            .map(str::to_owned);
        let data = read(reply).unwrap_or_default();
        let mut failure = Self::status(classify(&data), status);
        // Only recognize Mattermost error objects, never HTML gateway pages,
        // detailed_error, stack traces or the body of a successful response.
        if !(status.is_client_error() || status.is_server_error()) {
            return failure;
        }
        let Some(id) = data["id"].as_str().and_then(identifier).filter(|id| {
            id.starts_with("api.")
                || id.starts_with("model.")
                || id.ends_with(".app_error")
                || data["status_code"] == status.as_u16()
        }) else {
            return failure;
        };
        let mut sensitive = secrets.to_vec();
        sensitive.extend(hidden.iter().map(String::as_str));
        let message = clean(data["message"].as_str().unwrap_or_default(), &sensitive);
        failure.details.push_str(" · ");
        failure.details.push_str(&clean(id, &sensitive));
        if let Some(request) = data["request_id"]
            .as_str()
            .and_then(identifier)
            .or(request_id.as_deref())
        {
            failure.details.push_str(" · Request ");
            failure.details.push_str(&clean(request, &sensitive));
        }
        if !message.is_empty() {
            failure.details = format!("{message}\n{}", failure.details);
        }
        failure
    }

    pub(super) fn invalid(status: StatusCode) -> Self {
        Self::status(INVALID, status)
    }
}
