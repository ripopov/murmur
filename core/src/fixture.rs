//! Test a specific server contract unavailable on the disposable free edition.
//! Keep recordings synthetic. Verify method, route and payload at the TCP boundary.
use crate::{Capabilities, Session};
use serde_json::Value;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    time::Duration,
};

pub struct Exchange {
    request: String,
    status: u16,
    payload: Option<Value>,
    response: Value,
    auth: bool,
    header: &'static str,
}
impl Exchange {
    pub fn new(method: &str, path: &str, response: Value) -> Self {
        Self {
            request: format!("{method} /api/v4/{path} HTTP/1.1"),
            status: 200,
            payload: None,
            response,
            auth: true,
            header: "",
        }
    }
    pub fn site(mut self) -> Self {
        self.request = self.request.replacen(" /api/v4/", " /", 1);
        self
    }
    pub const fn public(mut self) -> Self {
        self.auth = false;
        self
    }
    pub const fn header(mut self, value: &'static str) -> Self {
        self.header = value;
        self
    }
    pub const fn status(mut self, code: u16) -> Self {
        self.status = code;
        self
    }
    pub fn expect(mut self, payload: Value) -> Self {
        self.payload = Some(payload);
        self
    }
    fn respond(self, listener: &TcpListener) -> io::Result<()> {
        let start = std::time::Instant::now();
        let mut stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(5) =>
                {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(e) => {
                    return Err(io::Error::new(
                        e.kind(),
                        format!("Waiting for {}: {e}", self.request),
                    ));
                }
            }
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        assert_eq!(line.trim(), self.request);
        let mut auth = false;
        let mut size = 0;
        loop {
            line.clear();
            reader.read_line(&mut line)?;
            let header = line.trim().to_ascii_lowercase();
            if header.is_empty() {
                break;
            }
            if let Some(raw) = header.strip_prefix("content-length: ") {
                size = raw.parse::<usize>().map_err(io::Error::other)?;
            }
            assert!(!header.starts_with("authorization:"));
            if header.starts_with("cookie:") {
                assert!(self.auth);
                assert_eq!(header, "cookie: mmauthtoken=test");
                auth = true;
            }
        }
        assert_eq!(auth, self.auth);
        if let Some(expected) = self.payload {
            let mut body = vec![0; size];
            reader.read_exact(&mut body)?;
            assert_eq!(serde_json::from_slice::<Value>(&body)?, expected);
        }
        let text = self.response.to_string();
        write!(
            stream,
            "HTTP/1.1 {} Test\r\n{}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{text}",
            self.status,
            self.header,
            text.len()
        )
    }
}
pub type Test = std::result::Result<(), Box<dyn std::error::Error>>;
pub fn run(script: Vec<Exchange>, test: impl FnOnce(&mut Session) -> Test) -> Test {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let mut session = Session {
        binding: crate::accounts::Binding::default(),
        immediate: std::sync::Mutex::default(),
        username: "reader".into(),
        managed: false,
        me: "reader".into(),
        http: crate::transport::Transport::new(
            &format!("http://{}", listener.local_addr()?),
            "test",
            crate::Cookies::default(),
        )?,
        base: format!("http://{}", listener.local_addr()?),
        token: "test".into(),
        config: Capabilities::default(),
    };
    let task = std::thread::spawn(move || {
        script
            .into_iter()
            .try_for_each(|row| row.respond(&listener))
    });
    let result = test(&mut session);
    let served = task.join().map_err(|_| "Unexpected request")?;
    // The test may have stopped before its final request. Preserve the client
    // failure as well as the route that the fixture was still waiting for.
    if let Err(e) = served {
        if let Err(reason) = result {
            return Err(format!("{reason} ({e})").into());
        }
        return Err(e.into());
    }
    result
}
