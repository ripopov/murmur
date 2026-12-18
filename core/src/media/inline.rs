//! Card artwork. Reconstruct the small set of authenticated read routes from
//! IDs. Never pass an arbitrary URL or a redirected request to `Session::get`.
use super::{DENIED, Raster, bounded, giphy, inline_raster};
use crate::{Capabilities, Feature, Result, Session, links::web_url, quote::safe_id, transfer::Id};
use reqwest::Url;

pub struct Load {
    pub ticket: Id,
    pub source: String,
    pub consent: bool,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Route {
    Account(String),
    Proxy,
    Ask(String),
}

fn api(path: &str) -> Option<Route> {
    let path = path.split(['?', '#']).next()?.strip_prefix("/api/v4/")?;
    let parts = path.split('/').collect::<Vec<_>>();
    match parts.as_slice() {
        ["files", id]
        | ["files", id, "thumbnail" | "preview"]
        | ["users" | "emoji", id, "image"]
            if safe_id(id) =>
        {
            Some(Route::Account(path.into()))
        }
        _ => None,
    }
}

#[must_use]
pub fn candidate(input: &str) -> bool {
    input.len() <= 8192 && (api(input).is_some() || web_url(input, 8192))
}

#[must_use]
pub fn route(server: &str, config: &Capabilities, input: &str) -> Option<Route> {
    if !candidate(input) {
        return None;
    }
    if input.starts_with('/') {
        return api(input);
    }
    let url = Url::parse(input).ok()?;
    for origin in [server, config.site_url.as_str()] {
        if let Ok(base) = Url::parse(origin)
            && base.origin() == url.origin()
        {
            return api(url.path().strip_prefix(base.path().trim_end_matches('/'))?);
        }
    }
    if giphy::media(input) {
        return Some(Route::Ask(url.host_str()?.into()));
    }
    if config.enabled(Feature::ImageProxy) {
        return Some(Route::Proxy);
    }
    if url.scheme() != "https" {
        return None;
    }
    Some(Route::Ask(url.host_str()?.into()))
}

impl Session {
    pub(crate) fn inline(&self, job: &Load) -> Result<Raster> {
        let request = match route(&self.base, &self.config, &job.source) {
            Some(Route::Account(path)) => self.get(&path),
            Some(Route::Proxy) => self.get("image").query(&[("url", &job.source)]),
            Some(Route::Ask(_)) if job.consent && giphy::media(&job.source) => {
                let endpoint = self
                    .config
                    .gifs
                    .as_ref()
                    .map_or_else(giphy::Endpoint::default, giphy::Provider::endpoint);
                self.http.external(&endpoint.address(&job.source))
            }
            Some(Route::Ask(_)) if job.consent => self.http.external(&job.source),
            _ => return Err(DENIED),
        };
        let response = request.asset().map_err(|_| DENIED)?;
        if !response.status().is_success() {
            return Err(DENIED);
        }
        inline_raster(bounded(response, super::MAX / 4)?, 8_388_608)
    }
}

/// Only invoked for a document containing a Markdown image reference.
/// Respect the first definition for each normalized `CommonMark` identifier.
#[must_use]
pub fn definitions(source: &str) -> std::collections::HashMap<String, String> {
    use markdown::mdast::Node;
    let mut result = std::collections::HashMap::new();
    if let Ok(doc) = markdown::to_mdast(source, &markdown::ParseOptions::gfm()) {
        let mut stack = vec![&doc];
        while let Some(node) = stack.pop() {
            if let Node::Definition(item) = node {
                result
                    .entry(item.identifier.clone())
                    .or_insert_with(|| item.url.clone());
            } else if let Some(children) = node.children() {
                stack.extend(children.iter().rev());
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Command, Event,
        fixture::{self, Exchange},
    };
    use serde_json::json;
    #[test]
    fn markdown_references_respect_code_and_first_definition() {
        let map = definitions(
            "![chart][A]\n\n~~~\n[a]: file:///private\n~~~\n\n[a]: /api/v4/files/abc\n[A]: https://img.test/other",
        );
        assert_eq!(map.len(), 1);
        assert!(map.get("a").is_some_and(|s| s == "/api/v4/files/abc"));
    }
    #[test]
    fn only_known_media_paths_receive_account_credentials() {
        let base = "https://chat.test/studio";
        let caps = Capabilities::parse(&json!({"SiteURL":"https://canonical.test/mm/"}), "");
        let test = |input| route(base, &caps, input);
        for (source, path) in [
            ("/api/v4/files/abc?download=1", "files/abc"),
            (
                "https://chat.test/studio/api/v4/files/abc/thumbnail",
                "files/abc/thumbnail",
            ),
            (
                "https://canonical.test/mm/api/v4/users/u/image?_x=7",
                "users/u/image",
            ),
            ("/api/v4/emoji/im/image", "emoji/im/image"),
            ("/api/v4/files/abc/preview", "files/abc/preview"),
        ] {
            assert_eq!(test(source), Some(Route::Account(path.into())));
        }
        for source in [
            "//third.test/api/v4/files/img",
            "/api/v4/files/../posts",
            "/api/v4/posts/a/reveal",
            "/api/v4/files/%2F",
            "https://chat.test/studio2/api/v4/files/a",
            "https://chat.test/api/v4/files/a",
            "https://chat.test/studio/api/v4/tokens",
            "https://user:pw@other.test/img",
            "file:///etc/hosts",
            "http://other.test/x",
            "data:image/png;base64,IA==",
        ] {
            assert!(test(source).is_none());
        }
        assert_eq!(
            test("https://img.test/one"),
            Some(Route::Ask("img.test".into()))
        );
    }
    #[test]
    fn proxy_encodes_original_and_ignores_failed_or_corrupt_responses() -> fixture::Test {
        fixture::run(
            vec![
                Exchange::new("GET", "files/img", json!("body")).status(403),
                Exchange::new(
                    "GET",
                    "image?url=https%3A%2F%2Fimg.test%2Fone%3Fa%3Db%26c%3Dd",
                    json!("not pixels"),
                ),
            ],
            |s| {
                let ticket = Id::new_v4();
                let load = |source: &str| Load {
                    ticket,
                    source: source.into(),
                    consent: false,
                };
                let source = "https://img.test/one?a=b&c=d";
                assert!(s.inline(&load(source)).is_err());
                assert!(s.inline(&load("/api/v4/files/img")).is_err());
                s.config = Capabilities::parse(&json!({"HasImageProxy":"true"}), "");
                assert!(
                    matches!(s.execute(Command::Inline(load(source)))?, Event::Inline(job,Err(_)) if job.ticket==ticket)
                );
                Ok(())
            },
        )
    }
}
