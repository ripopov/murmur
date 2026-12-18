use reqwest::Url;
use serde_json::Value;

fn websocket(mut url: Url) -> Option<Url> {
    let scheme = match url.scheme() {
        "https" | "wss" => "wss",
        "http" | "ws" => "ws",
        _ => return None,
    };
    if url.host().is_none() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.set_scheme(scheme).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    Some(url)
}

/// Only read this override from the account's authenticated client config.
/// Only loopback HTTP can use a separate plaintext socket port. A legacy
/// HTTP exception is scoped to the confirmed endpoint. Never downgrade HTTPS.
pub fn resolve(base: &Url, config: &Value) -> Option<Url> {
    let custom = config["WebsocketURL"]
        .as_str()
        .and_then(|s| Url::parse(s.trim()).ok())
        .and_then(websocket)
        .filter(|url| {
            (url.scheme() == "wss" && base.scheme() == "https")
                || (base.scheme() == "http"
                    && base.host() == url.host()
                    && matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
        });
    let mut url = if let Some(url) = custom {
        url
    } else {
        let mut url = websocket(base.clone())?;
        if url.port().is_none() && !crate::auth::remote_http(base) {
            let key = if url.scheme() == "wss" {
                "WebsocketSecurePort"
            } else {
                "WebsocketPort"
            };
            let port = config[key]
                .as_str()
                .and_then(|v| v.parse::<u16>().ok())
                .or_else(|| config[key].as_u64().and_then(|v| u16::try_from(v).ok()));
            if let Some(port) = port.filter(|&n| n > 0) {
                url.set_port(Some(port)).ok()?;
            }
        }
        url
    };
    let path = url.path().trim_end_matches('/');
    let root = path
        .strip_suffix("/api/v4/websocket")
        .or_else(|| path.strip_suffix("/api/v4"))
        .unwrap_or(path);
    url.set_path(&format!("{root}/api/v4/websocket"));
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn overrides_paths_and_ports_do_not_weaken_scheme_or_accept_userinfo() -> crate::fixture::Test {
        let secure = "https://chat.test/studio";
        let normal = "wss://chat.test/studio/api/v4/websocket";
        for (base, config, expected) in [
            (secure, json!({}), normal),
            (
                "http://intranet.invalid/studio",
                json!({"WebsocketURL":"ws://events.invalid", "WebsocketPort":8081}),
                "ws://intranet.invalid/studio/api/v4/websocket",
            ),
            (
                secure,
                json!({"WebsocketSecurePort":"8443"}),
                "wss://chat.test:8443/studio/api/v4/websocket",
            ),
            (
                "https://chat.test:8444/api/v4/",
                json!({"WebsocketSecurePort":443}),
                "wss://chat.test:8444/api/v4/websocket",
            ),
            (
                secure,
                json!({"WebsocketURL":"https://events.test/team/?token=drop#omit"}),
                "wss://events.test/team/api/v4/websocket",
            ),
            (
                secure,
                json!({"WebsocketURL":"wss://events.test/api/v4/websocket"}),
                "wss://events.test/api/v4/websocket",
            ),
            (
                secure,
                json!({"WebsocketURL":"wss://user@chat.test"}),
                normal,
            ),
            (
                secure,
                json!({"WebsocketURL":"ws://chat.test","WebsocketSecurePort":70000}),
                normal,
            ),
            (
                secure,
                json!({"WebsocketURL":"file:///tmp/image","WebsocketSecurePort":0}),
                normal,
            ),
            (
                "http://127.0.0.1/d",
                json!({"WebsocketPort":9012}),
                "ws://127.0.0.1:9012/d/api/v4/websocket",
            ),
            (
                "http://127.0.0.1:9090/d",
                json!({"WebsocketURL":"ws://127.0.0.1:9100"}),
                "ws://127.0.0.1:9100/api/v4/websocket",
            ),
            (
                "http://localhost:9000",
                json!({"WebsocketURL":"http://evil.test"}),
                "ws://localhost:9000/api/v4/websocket",
            ),
        ] {
            let url = resolve(&Url::parse(base)?, &config).ok_or("invalid endpoint")?;
            assert_eq!(url.as_str(), expected);
        }
        Ok(())
    }
}
