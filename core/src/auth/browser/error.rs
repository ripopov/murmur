//! Mattermost signs "/error?" and the form-encoded parameters other than
//! "s". Match the web client's verification before displaying server text.
//! Error pages are only diagnostics. They can never authorize a login.
use super::{Site, Url, checked};
use crate::auth::{Failure, failure::clean};
use data_encoding::{BASE64, BASE64URL};
use rustls::pki_types::SubjectPublicKeyInfoDer;
use url::form_urlencoded::Serializer;
use webpki::{RawPublicKeyEntity, ring::ECDSA_P256_SHA256};

impl Site {
    /// Recognize an error page manually pasted in the return field. No
    /// request is made and no URL or signature is included in the report.
    #[must_use]
    pub fn browser_error(&self, raw: &str) -> Option<Failure> {
        let url = checked(&self.server, raw.trim(), "error").ok()?;
        let Some(message) = self.verified_message(&url) else {
            return Some("Sign-in stopped. Check the error in your browser and retry.".into());
        };
        let details = if message == "Unable to save the account." {
            format!(
                "{message}\nIf SSO also fails on the website, ask your administrator to check the sign-in logs."
            )
        } else {
            message
        };
        Some(Failure {
            summary: "Mattermost stopped browser sign-in.",
            details,
        })
    }

    fn verified_message(&self, url: &Url) -> Option<String> {
        if url.fragment().is_some() {
            return None;
        }
        let key = SubjectPublicKeyInfoDer::from(self.signing_key.as_deref()?);
        let verifier = RawPublicKeyEntity::try_from(&key).ok()?;
        let mut signed = Serializer::for_suffix(String::from("/error?"), "/error?".len());
        let mut signature = None;
        let mut message = None;
        for (key, value) in url.query_pairs() {
            if key == "s" {
                if signature.replace(value).is_some() {
                    return None;
                }
            } else {
                signed.append_pair(&key, &value);
                if key == "message" && message.replace(value).is_some() {
                    return None;
                }
            }
        }
        let signature = signature?;
        let bytes = BASE64URL
            .decode(signature.as_bytes())
            .or_else(|_| BASE64.decode(signature.as_bytes()))
            .ok()?;
        verifier
            .verify_signature(ECDSA_P256_SHA256, signed.finish().as_bytes(), &bytes)
            .ok()?;
        let plain = clean(&message?, &[&signature]);
        (!plain.is_empty()).then_some(plain)
    }
}
