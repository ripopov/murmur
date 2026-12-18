//! HTTPS and WSS share trust policy, never a connection pool or session tickets.
use reqwest::blocking::{Client, ClientBuilder};
use rustls::{ClientConfig, ConfigBuilder, RootCertStore, WantsVerifier, crypto::CryptoProvider};
use std::collections::HashSet;
use std::sync::{Arc, LazyLock};
use tungstenite::Connector;

#[cfg(any(feature = "bundled-ru-ca", test))]
mod bundle;
#[cfg(test)]
mod tests;

const EXTRA: &[&[u8]] = include!(concat!(env!("OUT_DIR"), "/extra-roots.rs"));

fn public_roots() -> RootCertStore {
    static ROOTS: LazyLock<RootCertStore> = LazyLock::new(|| {
        let mut roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        let mut unique = HashSet::new();
        roots.roots.retain(|root| {
            unique.insert((root.subject.clone(), root.subject_public_key_info.clone()))
        });
        roots
    });
    ROOTS.clone()
}

fn deployment_roots() -> Option<RootCertStore> {
    let mut roots = public_roots();
    for &der in EXTRA {
        roots.add(der.into()).ok()?;
    }
    Some(roots)
}

pub fn provider() -> Arc<CryptoProvider> {
    // Keep reqwest's existing ring provider. Its rustls 0.23 deprecation
    // concerns post-quantum support. A second provider would ship both.
    #[expect(deprecated, reason = "share the existing ring backend with reqwest")]
    static RING: LazyLock<Arc<CryptoProvider>> =
        LazyLock::new(|| Arc::new(rustls::crypto::ring::default_provider()));
    Arc::clone(&RING)
}

fn builder() -> crate::Result<ConfigBuilder<ClientConfig, WantsVerifier>> {
    ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|_| "Cannot initialize secure connections.")
}

fn config() -> crate::Result<ClientConfig> {
    #[cfg(feature = "bundled-ru-ca")]
    {
        static BUNDLE: LazyLock<Option<Arc<bundle::Chain>>> =
            LazyLock::new(|| bundle::load(bundle::PEM).map(Arc::new));
        if let Some(chain) = BUNDLE.as_ref() {
            return chain.config();
        }
    }

    // A malformed addition must never leave a partially installed bundle.
    #[cfg(feature = "bundled-ru-ca")]
    let roots = public_roots();
    #[cfg(not(feature = "bundled-ru-ca"))]
    let roots = deployment_roots().unwrap_or_else(public_roots);
    Ok(builder()?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

fn negotiate(mut tls: ClientConfig) -> ClientConfig {
    // Secure WebSockets use their own HTTP/1.1 upgrade.
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    tls
}

fn http_with(tls: ClientConfig) -> ClientBuilder {
    Client::builder().use_preconfigured_tls(negotiate(tls))
}

pub fn asynchronous() -> crate::Result<reqwest::ClientBuilder> {
    Ok(reqwest::Client::builder().use_preconfigured_tls(negotiate(config()?)))
}

pub fn http() -> crate::Result<ClientBuilder> {
    Ok(http_with(config()?))
}

pub fn websocket() -> crate::Result<Connector> {
    Ok(Connector::Rustls(Arc::new(config()?)))
}
