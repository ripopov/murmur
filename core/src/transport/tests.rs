use super::*;
use crate::fixture::Test;
use reqwest::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Instant;

fn cookies(items: &[&'static str]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for item in items {
        headers.append(SET_COOKIE, HeaderValue::from_static(item));
    }
    headers
}

#[test]
fn cookies_are_scoped_rotated_and_removed_without_exposing_credentials() -> Test {
    let url = Url::parse("https://chat.test/api/v4/users/login")?;
    let post = url.join("/api/v4/posts")?;
    let other = Url::parse("https://chat.test:8443/api/v4/posts")?;
    let initial = cookies(&[
        "MMAUTHTOKEN=session; Secure; HttpOnly",
        "MMCSRF=first",
        "MMUSERID=reader",
        "route=sticky; Path=/api/v4",
        "other=private; Path=/unrelated",
        "bad=evil; Domain=external.test; Path=/",
    ]);
    let jar = Cookies::from_response(&url, &initial);
    assert_eq!(jar.token(), Some("session"));
    assert!(Transport::new(other.as_str(), "token", jar.clone()).is_err());
    let mut identity = Identity::new(&url, "fallback", jar)?;
    let mut h = HeaderMap::new();
    h.insert(AUTHORIZATION, HeaderValue::from_static("Bearer forged"));
    h.insert(COOKIE, HeaderValue::from_static("forged=true"));
    h.insert("x-csrf-token", HeaderValue::from_static("forged"));
    identity.apply(&mut h, &post, false)?;
    assert!(!h.contains_key(AUTHORIZATION));
    assert!(!h.contains_key("x-csrf-token"));
    assert!(h[COOKIE].is_sensitive());
    let mut all = h[COOKIE].to_str()?.split("; ").collect::<Vec<_>>();
    all.sort_unstable();
    assert_eq!(
        all,
        [
            "MMAUTHTOKEN=session",
            "MMCSRF=first",
            "MMUSERID=reader",
            "route=sticky"
        ]
    );
    identity.update(
        &post,
        &cookies(&["mmcsrf=second", "mmauthtoken=fresh", "route=; Path=/api/v4"]),
    );
    identity.update(&other, &cookies(&["MMCSRF=forged; Path=/"]));
    identity.apply(&mut h, &post, true)?;
    assert_eq!(h["x-csrf-token"], "second");
    assert!(h["x-csrf-token"].is_sensitive());
    assert!(h[COOKIE].to_str()?.contains("MMAUTHTOKEN=fresh"));
    assert!(!h[COOKIE].to_str()?.contains("sticky"));
    identity.update(&post, &cookies(&["MMCSRF=", "MMAUTHTOKEN=dead; Max-Age=0"]));
    identity.apply(&mut h, &post, true)?;
    assert!(!h.contains_key("x-csrf-token"));
    assert!(h[COOKIE].to_str()?.contains("MMAUTHTOKEN=fallback"));
    assert!(identity.apply(&mut h, &other, true).is_err());
    assert!(!h.contains_key(COOKIE));
    identity.clear();
    assert!(identity.apply(&mut h, &url, false).is_err());
    Ok(())
}

#[test]
fn socket_profile_and_credentials_stay_on_the_login_origin() -> Test {
    let client = Transport::new("https://chat.test/app", "account", Cookies::default())?;
    for (url, direct) in [
        ("wss://chat.test/app/api/v4/websocket", true),
        ("wss://chat.test:8443/app/api/v4/websocket", false),
        ("wss://another.test/websocket", false),
        ("ws://chat.test/app/api/v4/websocket", false),
    ] {
        let mut h = HeaderMap::new();
        client.socket_headers(&mut h, &Url::parse(url)?)?;
        assert_eq!(h["origin"], "https://chat.test");
        assert!(h[USER_AGENT].to_str()?.contains("Mattermost/6.3.0"));
        assert_eq!(h.contains_key(COOKIE), direct);
        assert!(!h.contains_key(AUTHORIZATION));
    }
    Ok(())
}

type Check<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn receive(listener: &TcpListener) -> io::Result<(TcpStream, String)> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    let socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    && start.elapsed() < Duration::from_secs(5) =>
            {
                thread::sleep(Duration::from_millis(2));
            }
            Err(e) => return Err(e),
        }
    };
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut request = String::new();
    for line in BufReader::new(&socket).lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        request.push_str(&line);
        request.push('\n');
    }
    Ok((socket, request))
}

fn answer(mut socket: TcpStream, status: u16, headers: &str) -> io::Result<()> {
    write!(
        socket,
        "HTTP/1.1 {status} Test\r\n{headers}Content-Length: 2\r\nConnection: close\r\n\r\nOK"
    )
}

fn response(request: RequestBuilder) -> thread::JoinHandle<Result<u16>> {
    thread::spawn(move || request.send().map(|r| r.status().as_u16()))
}

fn wait(worker: thread::JoinHandle<Result<u16>>) -> Check<Result<u16>> {
    worker.join().map_err(|_| "HTTP client stopped".into())
}

#[test]
fn resetting_a_pool_reissues_its_get_but_never_a_mutation_or_another_accounts_read() -> Test {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", server.local_addr()?);
    let at = format!("{base}/api/v4/posts");
    let a = Transport::new(&base, "a", Cookies::default())?;
    let b = Transport::new(&base, "b", Cookies::default())?;
    let get = response(a.request(Method::GET, at.clone()));
    let (_old_get, first) = receive(&server)?;
    assert!(first.contains("MMAUTHTOKEN=a"));
    let post = response(a.request(Method::POST, at.clone()).json(&true));
    let (_old_post, request) = receive(&server)?;
    assert!(request.starts_with("POST "));
    let independent = response(b.request(Method::GET, at.clone()));
    let (active, second) = receive(&server)?;
    assert!(second.contains("MMAUTHTOKEN=b"));
    a.restart()?;
    let (new, read) = receive(&server)?;
    assert!(read.starts_with("GET ") && read.contains("MMAUTHTOKEN=a"));
    answer(new, 200, "")?;
    answer(active, 200, "")?;
    assert_eq!(wait(get)?, Ok(200));
    assert_eq!(wait(independent)?, Ok(200));
    assert_eq!(wait(post)?, Err(INTERRUPTED));
    let cancel = response(a.request(Method::GET, at.clone()));
    let (_last, _) = receive(&server)?;
    a.shutdown();
    assert_eq!(wait(cancel)?, Err(INTERRUPTED));
    assert!(a.restart().is_err());
    assert!(a.request(Method::GET, at).send().is_err());
    assert!(server.accept().is_err());
    Ok(())
}

#[test]
fn anonymous_requests_cannot_poison_redirect_auth_and_only_own_401s_request_validation() -> Test {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", server.local_addr()?);
    let url = format!("{base}/api/v4/users");
    let client = Transport::new(&base, "my-token", Cookies::default())?;
    for _ in 0..2 {
        let result = response(
            client
                .external(&url)
                .header("Cookie", "stale=true")
                .header("Authorization", "Bearer stale")
                .header("X-CSRF-Token", "stale"),
        );
        let (anon, h) = receive(&server)?;
        for name in ["authorization:", "cookie:", "x-csrf-token:"] {
            assert!(!h.contains(name));
        }
        answer(anon, 401, "Set-Cookie: MMAUTHTOKEN=another; Path=/\r\n")?;
        assert_eq!(wait(result)?, Ok(401));
        assert!(!client.must_verify());
    }
    let request = response(
        client
            .request(Method::GET, url.clone())
            .header("Accept", "image/png")
            .header("User-Agent", "custom"),
    );
    let (redirect, h) = receive(&server)?;
    assert!(h.contains("accept: image/png") && h.contains("user-agent: custom"));
    assert!(h.contains("accept-language: ") && h.contains("x-requested-with: XMLHttpRequest"));
    assert!(h.contains("cookie: MMAUTHTOKEN=my-token"));
    answer(
        redirect,
        302,
        "Location: /api/v4/users/team\r\nSet-Cookie: route=correct; Path=/\r\n",
    )?;
    let (follow, h) = receive(&server)?;
    assert!(h.contains("route=correct"));
    answer(follow, 302, "Location: https://other.test/api/v4/users\r\n")?;
    assert_eq!(wait(request)?, Ok(302));
    for (path, verify) in [("/me", false), ("/member", true)] {
        let result = response(client.request(Method::GET, format!("{url}{path}")));
        let (reply, _) = receive(&server)?;
        answer(reply, 401, "")?;
        assert_eq!(wait(result)?, Ok(401));
        assert_eq!(client.must_verify(), verify);
        assert!(!client.must_verify());
    }
    client.socket_id("connection");
    let upload = response(
        client
            .request(Method::POST, url)
            .multipart(reqwest::multipart::Form::new().text("file", "image")),
    );
    let (reply, h) = receive(&server)?;
    assert!(h.contains("connection-id: connection"));
    assert!(h.contains("accept: application/json"));
    answer(reply, 200, "")?;
    assert_eq!(wait(upload)?, Ok(200));
    Ok(())
}
