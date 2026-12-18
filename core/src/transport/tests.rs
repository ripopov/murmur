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

mod assets {
    use super::*;
    use chacha20poly1305::{KeyInit, XChaCha20Poly1305};
    use std::{fs, path::Path};
    const FRESH: &str = "Cache-Control: private, max-age=3600\r\nETag: \"asset\"\r\n";
    type Worker = thread::JoinHandle<Result<(u16, String)>>;

    fn start(client: &Transport, url: &str) -> Worker {
        let request = client.request(Method::GET, url.into());
        thread::spawn(move || {
            let r = request.asset()?;
            Ok((
                r.status().as_u16(),
                r.text().map_err(|_| "incomplete body")?,
            ))
        })
    }

    fn result(worker: Worker) -> Check<(u16, String)> {
        Ok(worker.join().map_err(|_| "stopped")??)
    }

    fn client(base: &str, folder: &Path, key: u8) -> Check<Transport> {
        let transport = Transport::new(base, &format!("token{key}"), Cookies::default())?;
        let cache = cache::Cache::open(folder.into(), XChaCha20Poly1305::new(&[key; 32].into()))
            .ok_or("cache")?;
        assert!(transport.0.cache.set(cache).is_ok());
        Ok(transport)
    }

    fn respond(
        listener: &TcpListener,
        client: &Transport,
        url: &str,
        status: u16,
        headers: &str,
    ) -> Check<String> {
        let worker = start(client, url);
        let (socket, request) = receive(listener)?;
        answer(socket, status, headers)?;
        assert_eq!(result(worker)?, (status, "OK".into()));
        Ok(request)
    }

    #[test]
    fn encrypted_media_survives_restart_but_never_crosses_user_version_or_cache_key() -> Test {
        let root = tempfile::tempdir()?;
        let one = root.path().join("a");
        let two = root.path().join("b");
        let server = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", server.local_addr()?);
        let avatar = format!("{base}/api/v4/users/peer/image?_=7");
        let newer = avatar.replace("=7", "=8");
        let a = client(&base, &one, 1)?;
        let b = client(&base, &two, 2)?;
        let request = respond(&server, &a, &avatar, 200, FRESH)?;
        assert!(request.contains("MMAUTHTOKEN=token1"));
        let path = fs::read_dir(&one)?.next().ok_or("missing")??.path();
        let data = fs::read(&path)?;
        assert!(!String::from_utf8_lossy(&data).contains("/api/v4/"));
        a.restart()?;
        assert_eq!(result(start(&a, &avatar))?, (200, "OK".into()));
        a.shutdown();
        assert!(a.request(Method::GET, avatar.clone()).asset().is_err());
        let again = client(&base, &one, 1)?;
        assert_eq!(result(start(&again, &avatar))?, (200, "OK".into()));
        assert!(server.accept().is_err());
        let request = respond(&server, &b, &avatar, 200, FRESH)?;
        assert!(request.contains("MMAUTHTOKEN=token2"));
        let request = respond(&server, &again, &newer, 200, FRESH)?;
        assert!(!request.contains("if-none-match"));
        let second = fs::read_dir(&one)?
            .flatten()
            .map(|e| e.path())
            .find(|p| p != &path)
            .ok_or("new version")?;
        fs::copy(&path, second)?;
        respond(&server, &again, &newer, 403, "")?;
        fs::write(&path, b"tampered")?;
        respond(&server, &again, &avatar, 200, FRESH)?;
        let wrong_key = client(&base, &one, 9)?;
        respond(&server, &wrong_key, &avatar, 403, "")?;
        b.clear_cache();
        assert_eq!(fs::read_dir(&two)?.count(), 0);
        Ok(())
    }

    #[test]
    fn private_file_revalidates_its_own_variant_and_never_falls_back_on_denial() -> Test {
        let root = tempfile::tempdir()?;
        let server = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", server.local_addr()?);
        let a = client(&base, root.path(), 1)?;
        let file = format!("{base}/api/v4/files/receipt");
        respond(&server, &a, &file, 200, FRESH)?;
        let view = respond(&server, &a, &format!("{file}/preview"), 200, FRESH)?;
        assert!(!view.contains("if-none-match"));
        assert_eq!(fs::read_dir(root.path())?.count(), 2);
        let worker = start(&a, &file);
        let (mut socket, req) = receive(&server)?;
        assert!(req.contains("if-none-match: \"asset\""));
        write!(
            socket,
            "HTTP/1.1 304 Not Modified\r\n{FRESH}Connection: close\r\n\r\n"
        )?;
        assert_eq!(result(worker)?, (200, "OK".into()));
        let denied = respond(&server, &a, &file, 403, "")?;
        assert!(denied.contains("if-none-match: \"asset\""));
        let fresh = respond(&server, &a, &file, 200, "Cache-Control: no-store\r\n")?;
        assert!(!fresh.contains("if-none-match"));
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn uncacheable_incomplete_or_revoked_while_reading_never_populates_the_cache() -> Test {
        let root = tempfile::tempdir()?;
        let server = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", server.local_addr()?);
        let a = client(&base, root.path(), 1)?;
        let icon = format!("{base}/api/v4/teams/studio/image?_=2");
        for url in [
            format!("{base}/api/v4/users/me"),
            format!("{icon}&token=omit"),
        ] {
            respond(&server, &a, &url, 200, FRESH)?;
        }
        for headers in [
            "Cache-Control: no-store\r\nETag: \"a\"\r\n",
            "Cache-Control: private, max-age=3600\r\nVary: Cookie\r\n",
            "Content-Range: bytes 0-1/4\r\n",
            "Content-Encoding: gzip\r\n",
        ] {
            respond(&server, &a, &icon, 200, headers)?;
        }
        let worker = start(&a, &icon);
        let (mut socket, _) = receive(&server)?;
        write!(
            socket,
            "HTTP/1.1 200 OK\r\n{FRESH}Content-Length: 42\r\nConnection: close\r\n\r\nOK"
        )?;
        drop(socket);
        assert!(result(worker).is_err());
        let worker = start(&a, &icon);
        let (socket, _) = receive(&server)?;
        a.clear_cache();
        answer(socket, 200, FRESH)?;
        assert_eq!(result(worker)?.0, 200);
        assert_eq!(fs::read_dir(root.path())?.count(), 0);
        Ok(())
    }
}
