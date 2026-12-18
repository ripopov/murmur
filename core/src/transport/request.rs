use super::{FAILED, INTERRUPTED, Transport, profile, runtime};
use crate::{
    Result,
    auth::{Attempt, Failure},
};
use reqwest::{
    Method, Request, Url,
    blocking::Response,
    header::{ACCEPT, HeaderValue, LOCATION},
    multipart::Form,
};
use serde::Serialize;
use std::time::Duration;

pub struct RequestBuilder {
    transport: Transport,
    inner: reqwest::RequestBuilder,
    authenticated: bool,
    upload: bool,
}

impl RequestBuilder {
    pub(super) fn new(
        transport: &Transport,
        method: Method,
        url: String,
        authenticated: bool,
    ) -> Self {
        let inner = transport.state().pool.client.request(method, url);
        Self {
            transport: transport.clone(),
            inner,
            authenticated,
            upload: false,
        }
    }

    pub fn json<T: Serialize + ?Sized>(mut self, payload: &T) -> Self {
        self.inner = self.inner.json(payload);
        self
    }
    pub fn query<T: Serialize + ?Sized>(mut self, pairs: &T) -> Self {
        self.inner = self.inner.query(pairs);
        self
    }
    pub fn timeout(mut self, duration: Duration) -> Self {
        self.inner = self.inner.timeout(duration);
        self
    }
    pub fn header(mut self, key: &'static str, value: &'static str) -> Self {
        self.inner = self.inner.header(key, value);
        self
    }
    pub fn multipart(mut self, form: Form) -> Self {
        self.inner = self.inner.multipart(form);
        self.upload = true;
        self
    }

    pub fn send(self) -> Result<Response> {
        self.send_detailed().map_err(|e| e.summary)
    }

    pub(crate) fn send_detailed(self) -> Attempt<Response> {
        self.deliver(false)
    }

    pub(crate) fn asset(self) -> Result<Response> {
        self.deliver(true).map_err(|e| e.summary)
    }

    fn deliver(self, cacheable: bool) -> Attempt<Response> {
        let template = self.inner.build().map_err(|_| FAILED)?;
        let fetch = |request| {
            runtime()?.block_on(
                self.transport
                    .execute(request, self.authenticated, self.upload),
            )
        };
        let reply = if cacheable
            && self.authenticated
            && let Some(cache) = self.transport.0.cache.get()
        {
            if self.transport.state().pool.retired.is_cancelled() {
                return Err(INTERRUPTED.into());
            }
            cache.fetch(template, &self.transport.0.base, fetch)?
        } else {
            fetch(template)?
        };
        // Preserve the streaming bodies used by the existing bounded decoders and
        // downloads. The reactor outlives every response, even across a route change.
        let raw: http::Response<reqwest::Body> = reply.into();
        Ok(raw.into())
    }
}

fn redirect(
    current: &Url,
    reply: &reqwest::Response,
    root: &Url,
    authenticated: bool,
) -> Option<Url> {
    if !reply.status().is_redirection() || current.path().ends_with("/api/v4/image") {
        return None;
    }
    let next = current
        .join(reply.headers().get(LOCATION)?.to_str().ok()?)
        .ok()?;
    if current.origin() != next.origin()
        || !next.username().is_empty()
        || next.password().is_some()
        || next.fragment().is_some()
    {
        return None;
    }
    if authenticated
        && !next
            .path()
            .starts_with(&format!("{}/api/v4/", root.path().trim_end_matches('/')))
    {
        return None;
    }
    Some(next)
}

impl Transport {
    async fn execute(
        &self,
        mut request: Request,
        authenticated: bool,
        upload: bool,
    ) -> Attempt<reqwest::Response> {
        let read = *request.method() == Method::GET;
        let mut redirects = 0;
        let mut restarts = 0;
        loop {
            let url = request.url().clone();
            let backup = if read { request.try_clone() } else { None };
            let pool = {
                let state = self.state();
                if state.pool.retired.is_cancelled() {
                    return Err(INTERRUPTED.into());
                }
                let h = request.headers_mut();
                if authenticated {
                    state.identity.apply(h, &url, !read)?;
                    if upload {
                        h.insert(ACCEPT, HeaderValue::from_static("application/json"));
                        if !state.connection_id.is_empty()
                            && let Ok(id) = HeaderValue::from_str(&state.connection_id)
                        {
                            h.insert("connection-id", id);
                        }
                    }
                } else {
                    h.remove(reqwest::header::AUTHORIZATION);
                    h.remove(reqwest::header::COOKIE);
                    h.remove("x-csrf-token");
                }
                for (key, value) in &profile() {
                    h.entry(key).or_insert_with(|| value.clone());
                }
                state.pool.clone()
            };
            let trace =
                (upload && super::trace::enabled()).then(|| super::trace::Upload::start(&request));
            let result = tokio::select! {
                biased;
                ()=pool.retired.cancelled()=>None,
                reply=pool.client.execute(request)=>Some(reply),
            };
            if let Some(trace) = trace {
                trace.finish(result.as_ref());
            }
            let mut state = self.state();
            if pool.retired.is_cancelled() {
                if restarts >= 2 || state.pool.retired.is_cancelled() {
                    return Err(INTERRUPTED.into());
                }
                request = backup.ok_or(INTERRUPTED)?;
                restarts += 1;
                continue;
            }
            let reply = result.ok_or(INTERRUPTED)?.map_err(Failure::connection)?;
            if authenticated {
                state.identity.update(&url, reply.headers());
                if reply.status() == reqwest::StatusCode::UNAUTHORIZED
                    && !url.path().ends_with("/api/v4/users/me")
                {
                    self.connection().request_verification();
                }
            }
            drop(state);
            if read
                && redirects < 5
                && let Some(next) = redirect(&url, &reply, &self.0.base, authenticated)
            {
                request = backup.ok_or(FAILED)?;
                request.headers_mut().remove(reqwest::header::IF_NONE_MATCH);
                request
                    .headers_mut()
                    .remove(reqwest::header::IF_MODIFIED_SINCE);
                *request.url_mut() = next;
                redirects += 1;
                continue;
            }
            return Ok(reply);
        }
    }
}
