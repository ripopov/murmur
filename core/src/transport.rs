//! Each authenticated account owns its HTTP pool, session cookies and cancellation.
//! A route change retires only that pool. Reads can move to its replacement,
//! while a mutation that might have reached the server is never sent twice.
pub mod cache;
mod cookies;
mod request;
mod trace;
use crate::Result;
pub use cookies::Cookies;
use cookies::Identity;
pub use request::RequestBuilder;
use reqwest::{
    Client, Method, Url,
    header::{ACCEPT, ACCEPT_LANGUAGE, HeaderMap, HeaderValue, USER_AGENT},
};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;

const FAILED: &str = "Cannot reach the server.";
const INTERRUPTED: &str = "The account connection changed.";
static RUNTIME: LazyLock<std::io::Result<Runtime>> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("murmur-http")
        .enable_all()
        .build()
});

fn runtime() -> Result<&'static Runtime> {
    RUNTIME.as_ref().map_err(|_| FAILED)
}

pub fn file_part(file: std::path::PathBuf) -> Result<reqwest::multipart::Part> {
    runtime()?
        .block_on(reqwest::multipart::Part::file(file))
        .map_err(|_| "Cannot open the profile image")
}

/// Read no more than one chunk ahead. The reader can be a decryption stream
/// with cancellation and progress callbacks, so keep disk work off the reactor.
pub fn upload(reader: impl std::io::Read + Send + 'static) -> reqwest::Body {
    reqwest::Body::wrap_stream(futures_util::stream::try_unfold(
        reader,
        |mut input| async move {
            tokio::task::spawn_blocking(move || {
                let mut chunk = vec![0; 64 * 1024];
                let n = input.read(&mut chunk)?;
                chunk.truncate(n);
                Ok::<_, std::io::Error>((n != 0).then_some((chunk, input)))
            })
            .await
            .map_err(std::io::Error::other)?
        },
    ))
}

pub fn profile() -> HeaderMap {
    let platform = if cfg!(windows) {
        "Windows NT 10.0; Win64; x64"
    } else {
        "X11; Linux x86_64"
    };
    let agent = format!(
        "Mozilla/5.0 ({platform}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.7871.46 Electron/43.0.0 Safari/537.36 Mattermost/6.3.0 Murmur/{}",
        env!("CARGO_PKG_VERSION")
    );
    let mut fields = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(&agent) {
        fields.insert(USER_AGENT, value);
    }
    let lang = sys_locale::get_locale()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 60
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        .and_then(|s| HeaderValue::from_str(&s).ok())
        .unwrap_or_else(|| HeaderValue::from_static("en"));
    fields.insert(ACCEPT_LANGUAGE, lang);
    fields.insert(ACCEPT, HeaderValue::from_static("*/*"));
    fields.insert(
        "x-requested-with",
        HeaderValue::from_static("XMLHttpRequest"),
    );
    fields
}

#[derive(Clone)]
struct Pool {
    client: Client,
    retired: CancellationToken,
}

impl Pool {
    fn new(base: &Url) -> Result<Self> {
        let _entered = runtime()?.enter();
        let builder = crate::tls::asynchronous()?
            .tls_info(trace::enabled())
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15));
        let client = if base.scheme() == "http" {
            builder.no_proxy()
        } else {
            builder
        };
        Ok(Self {
            client: client.build().map_err(|_| FAILED)?,
            retired: CancellationToken::new(),
        })
    }
}

struct State {
    pool: Pool,
    identity: Identity,
    connection_id: String,
    endpoint: Option<Url>,
}

struct Account {
    base: Url,
    state: Mutex<State>,
    connection: crate::Connection,
    cache: std::sync::OnceLock<cache::Cache>,
}

#[derive(Clone)]
pub struct Transport(Arc<Account>);

impl Transport {
    pub fn new(base: &str, token: &str, jar: Cookies) -> Result<Self> {
        let base = Url::parse(base).map_err(|_| FAILED)?;
        let state = State {
            identity: Identity::new(&base, token, jar)?,
            pool: Pool::new(&base)?,
            connection_id: String::new(),
            endpoint: None,
        };
        Ok(Self(Arc::new(Account {
            base,
            state: Mutex::new(state),
            connection: crate::Connection::default(),
            cache: std::sync::OnceLock::new(),
        })))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn restart(&self) -> Result<()> {
        let pool = Pool::new(&self.0.base)?;
        let mut state = self.state();
        if state.pool.retired.is_cancelled() {
            return Err(INTERRUPTED);
        }
        state.pool.retired.cancel();
        state.pool = pool;
        self.connection().clear_deletes();
        state.connection_id.clear();
        drop(state);
        Ok(())
    }

    pub fn connection(&self) -> &crate::Connection {
        &self.0.connection
    }

    pub fn configure_socket(&self, config: &serde_json::Value) {
        self.state().endpoint = crate::live::resolve(&self.0.base, config);
    }

    pub fn endpoint(&self) -> Option<Url> {
        self.state().endpoint.clone()
    }

    pub fn shutdown(&self) {
        self.connection().close();
        let mut state = self.state();
        state.pool.retired.cancel();
        state.identity.clear();
        state.connection_id.clear();
    }

    pub fn socket_id(&self, id: &str) {
        let mut state = self.state();
        if !state.pool.retired.is_cancelled() {
            id.clone_into(&mut state.connection_id);
        }
    }

    pub fn must_verify(&self) -> bool {
        self.connection().must_verify()
    }

    pub fn socket_headers(&self, headers: &mut HeaderMap, endpoint: &Url) -> Result<()> {
        let origin = self.0.base.origin().ascii_serialization();
        headers.insert(
            "origin",
            HeaderValue::from_str(&origin).map_err(|_| FAILED)?,
        );
        if let Some(agent) = profile().get(USER_AGENT) {
            headers.insert(USER_AGENT, agent.clone());
        }
        let mut target = endpoint.clone();
        let scheme = match target.scheme() {
            "wss" => "https",
            "ws" => "http",
            _ => return Err(FAILED),
        };
        target.set_scheme(scheme).map_err(|()| FAILED)?;
        if self.0.base.origin() == target.origin() {
            self.state().identity.apply(headers, &target, false)?;
        }
        Ok(())
    }

    pub fn request(&self, method: Method, url: String) -> RequestBuilder {
        RequestBuilder::new(self, method, url, true)
    }

    /// Requests for external artwork are anonymous, even on the server's own host.
    pub fn external(&self, url: &str) -> RequestBuilder {
        RequestBuilder::new(self, Method::GET, url.into(), false)
    }
}

#[cfg(test)]
mod tests;
