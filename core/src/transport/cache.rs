//! Only opt-in, bounded media reads can enter the private HTTP cache. Keep
//! credentials out of the serialized policy. Always revalidate file access.
mod disk;
use super::{FAILED, Transport, profile};
use crate::auth::Attempt;
use chacha20poly1305::XChaCha20Poly1305;
use disk::Disk;
use http::header::{self, HeaderValue};
use http_cache_semantics::{AfterResponse, BeforeRequest, CacheOptions, CachePolicy};
use reqwest::{Method, Request, Response, StatusCode, Url};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

const MAX_BODY: u64 = 4 * 1024 * 1024;
struct Entry {
    policy: CachePolicy,
    bytes: Vec<u8>,
}
pub(super) struct Cache(Mutex<Disk>);

fn folder(id: &str) -> Option<PathBuf> {
    (id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| dirs::cache_dir().map(|dir| dir.join("murmur").join("http-v1").join(id)))?
}

pub fn forget(id: &str) {
    if let Some(path) = folder(id)
        && path.symlink_metadata().is_ok_and(|m| m.is_dir())
    {
        disk::purge(&path);
    }
}

impl Transport {
    pub(crate) fn enable_cache(&self, id: &str, cipher: XChaCha20Poly1305) {
        if let Some(cache) = folder(id).and_then(|path| Cache::open(path, cipher)) {
            let _ = self.0.cache.set(cache);
        }
    }

    pub(crate) fn clear_cache(&self) {
        if let Some(cache) = self.0.cache.get()
            && let Ok(mut disk) = cache.0.lock()
        {
            disk.clear();
        }
    }
}

fn metadata(request: &Request, root: &Url) -> Option<(http::Request<()>, bool)> {
    let url = request.url();
    if request.method() != Method::GET
        || url.origin() != root.origin()
        || !request.headers().is_empty()
    {
        return None;
    }
    let path = url
        .path()
        .strip_prefix(root.path().trim_end_matches('/'))?
        .strip_prefix("/api/v4/")?;
    let file = match path.split('/').collect::<Vec<_>>().as_slice() {
        ["files", id] | ["files", id, "preview" | "thumbnail"] if crate::quote::safe_id(id) => true,
        ["users" | "teams" | "emoji", id, "image"] if crate::quote::safe_id(id) => false,
        _ => return None,
    };
    if url
        .query_pairs()
        .any(|(key, value)| key != "_" || value.parse::<i64>().is_err())
    {
        return None;
    }
    let mut req = http::Request::get(url.as_str()).body(()).ok()?;
    *req.headers_mut() = profile();
    Some((req, file))
}

fn fields(response: &Response) -> Option<http::Response<()>> {
    let h = response.headers();
    if h.contains_key(header::CONTENT_RANGE) || h.contains_key(header::CONTENT_ENCODING) {
        return None;
    }
    for field in h.get_all(header::VARY) {
        for name in field.to_str().ok()?.split(',') {
            if !matches!(
                name.trim().to_ascii_lowercase().as_str(),
                "accept"
                    | "accept-language"
                    | "accept-encoding"
                    | "user-agent"
                    | "x-requested-with"
            ) {
                return None;
            }
        }
    }
    let mut res = http::Response::builder()
        .status(response.status())
        .body(())
        .ok()?;
    for name in [
        header::CACHE_CONTROL,
        header::DATE,
        header::AGE,
        header::ETAG,
        header::EXPIRES,
        header::LAST_MODIFIED,
        header::VARY,
        header::CONTENT_TYPE,
        header::CONTENT_LENGTH,
    ] {
        for value in h.get_all(&name) {
            res.headers_mut().append(name.clone(), value.clone());
        }
    }
    Some(res)
}

impl Cache {
    pub(super) fn open(path: PathBuf, cipher: XChaCha20Poly1305) -> Option<Self> {
        Disk::new(path, cipher).map(|d| Self(Mutex::new(d)))
    }

    fn load(&self, key: &str) -> Option<(u64, Option<Entry>)> {
        let mut disk = self.0.lock().ok()?;
        let generation = disk.generation;
        let item = disk.get(key);
        drop(disk);
        Some((generation, item))
    }

    fn store(&self, key: &str, generation: u64, item: Option<(&CachePolicy, &[u8])>) {
        if let Ok(mut disk) = self.0.lock()
            && generation == disk.generation
        {
            if let Some((policy, data)) = item
                && policy.is_storable()
                && disk.put(key, policy, data).is_some()
            {
                return;
            }
            disk.discard(key);
        }
    }

    pub(super) fn fetch(
        &self,
        mut request: Request,
        root: &Url,
        fetch: impl FnOnce(Request) -> Attempt<Response>,
    ) -> Attempt<Response> {
        let Some((mut req, file)) = metadata(&request, root) else {
            return fetch(request);
        };
        let key = format!("{:x}", Sha256::digest(request.url().as_str()));
        let Some((generation, mut old)) = self.load(&key) else {
            return fetch(request);
        };
        if let Some(entry) = &old {
            if file {
                req.headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            }
            match entry.policy.before_request(&req, SystemTime::now()) {
                BeforeRequest::Fresh(parts) => {
                    if let Some(hit) = old {
                        return Ok(http::Response::from_parts(parts, hit.bytes).into());
                    }
                }
                BeforeRequest::Stale {
                    request: conditional,
                    matches: true,
                } => {
                    for name in [header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE] {
                        if let Some(value) = conditional.headers.get(&name) {
                            request.headers_mut().insert(name, value.clone());
                        }
                    }
                }
                BeforeRequest::Stale { .. } => old = None,
            }
            req.headers_mut().remove(header::CACHE_CONTROL);
        }
        let url = request.url().clone();
        let reply = fetch(request)?;
        let Some(res) = fields(&reply).filter(|_| reply.url() == &url) else {
            self.store(&key, generation, None);
            return Ok(reply);
        };
        let now = SystemTime::now();
        if reply.status() == StatusCode::NOT_MODIFIED
            && let Some(entry) = old
            && let AfterResponse::NotModified(policy, parts) =
                entry.policy.after_response(&req, &res, now)
        {
            self.store(&key, generation, Some((&policy, &entry.bytes)));
            return Ok(http::Response::from_parts(parts, entry.bytes).into());
        }
        let options = CacheOptions {
            shared: false,
            cache_heuristic: 0.,
            ..CacheOptions::default()
        };
        let policy = CachePolicy::new_options(&req, &res, now, options);
        let Some(len) = reply.content_length().filter(|len| {
            reply.status() == StatusCode::OK
                && (1..=MAX_BODY).contains(len)
                && policy.is_storable()
                && (res.headers().contains_key(header::ETAG)
                    || res.headers().contains_key(header::LAST_MODIFIED)
                    || (!file && !policy.is_stale(now)))
        }) else {
            self.store(&key, generation, None);
            return Ok(reply);
        };
        let raw: http::Response<reqwest::Body> = reply.into();
        let mut bytes = Vec::new();
        reqwest::blocking::Response::from(raw)
            .take(len + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| FAILED)?;
        if bytes.len() as u64 != len {
            return Err(FAILED.into());
        }
        self.store(&key, generation, Some((&policy, &bytes)));
        Ok(res.map(|()| bytes).into())
    }
}
