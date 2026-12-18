//! Supply the two known issuers even when a server sends only its leaf.
//! Turning an issuer into a root would discard its expiry and path limits.
use rustls::{
    ClientConfig, DigitallySignedStruct, Error, SignatureScheme,
    client::{
        WebPkiServerVerifier,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    },
    pki_types::{CertificateDer, ServerName, UnixTime, pem::PemObject},
};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub(super) const PEM: &[u8] = include_bytes!("../../certificates/matterleast-ruca-bundle.pem");
// Exact file from MatterLeast d95cec87. Reject truncation, additions and reordering.
const EXPECTED: &str = "bde698e5fca879f93cd5ce51d0966f42d6e1f9398d8f679d001fe10091522ad5";

pub(super) fn load(pem: &[u8]) -> Option<Chain> {
    if data_encoding::HEXLOWER.encode(&Sha256::digest(pem)) != EXPECTED {
        return None;
    }
    let mut certs = CertificateDer::pem_slice_iter(pem);
    let root = certs.next()?.ok()?;
    let issuers = [certs.next()?.ok()?, certs.next()?.ok()?];
    Chain::new(root, issuers)
}

#[derive(Debug)]
pub(super) struct Chain {
    verifier: Arc<WebPkiServerVerifier>,
    issuers: [CertificateDer<'static>; 2],
}

impl Chain {
    pub(super) fn new(
        root: CertificateDer<'static>,
        issuers: [CertificateDer<'static>; 2],
    ) -> Option<Self> {
        let mut roots = super::deployment_roots()?;
        roots.add(root).ok()?;
        let verifier =
            WebPkiServerVerifier::builder_with_provider(Arc::new(roots), super::provider())
                .build()
                .ok()?;
        Some(Self { verifier, issuers })
    }

    pub(super) fn config(self: &Arc<Self>) -> crate::Result<ClientConfig> {
        // rustls exposes chain completion only through this interface. WebPKI
        // still makes every trust decision, including TLS handshake signatures.
        Ok(super::builder()?
            .dangerous()
            .with_custom_certificate_verifier(self.clone())
            .with_no_client_auth())
    }
}

impl ServerCertVerifier for Chain {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let chain: Vec<_> = intermediates
            .iter()
            .chain(&self.issuers)
            .map(|cert| CertificateDer::from(cert.as_ref()))
            .collect();
        self.verifier
            .verify_server_cert(leaf, &chain, name, ocsp, now)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.verifier
            .verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.verifier
            .verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.verifier.supported_verify_schemes()
    }
}
