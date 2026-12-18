//! Opt-in desktop diagnostics. Never forward a logging record or a raw header.
//! A pooled TLS handshake may service several requests, so it is reported
//! separately from each multipart response's negotiated HTTP version.
use log::{Level, LevelFilter, Log, Metadata, Record};
use reqwest::{Request, Response, header::HeaderMap};
use std::sync::{
    LazyLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::Instant;

struct Handshakes;

pub(super) fn enabled() -> bool {
    static TRACE: LazyLock<bool> = LazyLock::new(|| {
        if std::env::var_os("MURMUR_TRACE_UPLOAD").as_deref() != Some(std::ffi::OsStr::new("1")) {
            return false;
        }
        if log::set_logger(&Handshakes).is_ok() {
            log::set_max_level(LevelFilter::Debug);
        }
        true
    });
    *TRACE
}

// Accept only an exact match against the suites compiled into the provider.
// Never echo a hostname, supplied certificate, session ticket or error body.
fn selected(message: &str) -> Option<rustls::SupportedCipherSuite> {
    let name = message.strip_prefix("Using ciphersuite ")?;
    crate::tls::provider()
        .cipher_suites
        .iter()
        .copied()
        .find(|suite| name == format!("{suite:?}"))
}
impl Log for Handshakes {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() == Level::Debug && metadata.target() == "rustls::client::hs"
    }
    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata())
            && let Some(suite) = selected(&record.args().to_string())
        {
            eprintln!(
                "murmur.tls protocol={:?} cipher={suite:?}",
                suite.version().version
            );
        }
    }
    fn flush(&self) {}
}

fn summary(headers: &HeaderMap) -> String {
    let length = headers
        .get("content-length")
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    let kind = match headers
        .get("content-type")
        .and_then(|v| v.to_str().ok()?.split(';').next())
    {
        Some("multipart/form-data") => "multipart",
        Some("application/json") => "json",
        Some("text/html") => "html",
        _ => "other",
    };
    let has = |name: &str| headers.contains_key(name);
    format!(
        "body={kind} bytes={} json={} cookie={} csrf={} connection_id={} request_id={}",
        length.map_or_else(|| "unknown".into(), |n| n.to_string()),
        headers
            .get("accept")
            .is_some_and(|v| v == "application/json"),
        has("cookie"),
        has("x-csrf-token"),
        has("connection-id"),
        has("x-request-id")
    )
}

pub(super) struct Upload {
    number: u64,
    start: Instant,
}
impl Upload {
    pub fn start(request: &Request) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        eprintln!(
            "murmur.upload id={number} start murmur={} transport=reqwest/0.12 rustls/0.23 https={} {}",
            env!("CARGO_PKG_VERSION"),
            request.url().scheme() == "https",
            summary(request.headers())
        );
        Self {
            number,
            start: Instant::now(),
        }
    }

    pub fn finish(self, result: Option<&Result<Response, reqwest::Error>>) {
        let detail = match result {
            Some(Ok(response)) => {
                let certificate = response
                    .extensions()
                    .get::<reqwest::tls::TlsInfo>()
                    .is_some_and(|v| v.peer_certificate().is_some());
                format!(
                    "http={:?} status={} peer_certificate={} {}",
                    response.version(),
                    response.status().as_u16(),
                    certificate,
                    summary(response.headers())
                )
            }
            Some(Err(error)) if error.is_timeout() => "timeout".into(),
            Some(Err(error)) if error.is_connect() => "connect failed".into(),
            Some(Err(_)) => "transfer failed".into(),
            None => "cancelled".into(),
        };
        eprintln!(
            "murmur.upload id={} elapsed_ms={} {detail}",
            self.number,
            self.start.elapsed().as_millis()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_protocol_identifiers_and_numeric_or_boolean_metadata_can_escape()
    -> crate::fixture::Test {
        let mut h = HeaderMap::new();
        for key in [
            "cookie",
            "x-csrf-token",
            "set-cookie",
            "authorization",
            "connection-id",
            "x-request-id",
            "content-length",
            "unknown",
        ] {
            h.insert(key, "sensitive".parse()?);
        }
        h.insert(
            "content-type",
            "multipart/form-data; boundary=sensitive".parse()?,
        );
        let line = summary(&h);
        assert!(line.contains("body=multipart bytes=unknown"));
        assert!(line.contains("cookie=true csrf=true connection_id=true"));
        assert!(!line.contains("sensitive"));
        assert!(selected("Using ciphersuite sensitive").is_none());
        for suite in &crate::tls::provider().cipher_suites {
            assert_eq!(
                selected(&format!("Using ciphersuite {suite:?}")),
                Some(*suite)
            );
            assert!(selected(&format!("Using ciphersuite {suite:?} sensitive")).is_none());
        }
        Ok(())
    }
}
