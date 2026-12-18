//! A cursor belongs to one session. Carry it across socket attempts, including
//! the recent delivery IDs used to suppress duplicate alerts on server replay.
mod endpoint;
mod retry;
use crate::{Event, Post, Result, Session, field};
use async_channel::Sender;
pub use endpoint::resolve;
use reqwest::Url;
pub use retry::Retry;
pub use retry::{Backoff, Connection};
use serde_json::{Value, json};
use std::{
    io::ErrorKind,
    net::TcpStream,
    time::{Duration, Instant},
};
use tungstenite::{Error, Message, WebSocket, client::IntoClientRequest, stream::MaybeTlsStream};

fn private_event(kind: &str, data: &Value) -> Option<Event> {
    if kind == "open_dialog" {
        return crate::dialog::Open::parse(data).map(Event::OpenDialog);
    }
    let raw = serde_json::from_str::<Value>(data["post"].as_str()?).ok()?;
    crate::Ephemeral::parse(&raw).map(Event::Private)
}

fn profile_change(data: &Value) -> Event {
    let user = &data["user"];
    let id = user
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .map_or_else(|| field(user, "id"), |v| field(&v, "id"));
    Event::ProfileChanged(id)
}

const OFFLINE: &str = "Disconnected. Reconnecting…";
const TIMEOUT: Duration = Duration::from_secs(10);
type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

#[derive(Default)]
pub struct Stream {
    id: String,
    next: u64,
    connection: Connection,
    connected_once: bool,
    ready: bool,
    endpoint: Option<Url>,
}

impl Stream {
    fn reset(&mut self) {
        self.id.clear();
        self.next = 0;
        self.ready = false;
    }

    fn url(&self, base: &str) -> Result<Url> {
        let mut url = if let Some(url) = &self.endpoint {
            url.clone()
        } else {
            resolve(&Url::parse(base).map_err(|_| OFFLINE)?, &Value::Null).ok_or(OFFLINE)?
        };
        if !self.id.is_empty() {
            url.query_pairs_mut()
                .append_pair("connection_id", &self.id)
                .append_pair("sequence_number", &self.next.to_string());
        }
        Ok(url)
    }

    fn accept(&mut self, v: &Value) -> Result<Option<Event>> {
        if v["seq_reply"].is_number() {
            if (v["status"] == "FAIL" || !v["error"].is_null()) && v["seq_reply"] == 1 {
                self.reset();
                return Err("Authentication failed");
            }
            return Ok(None);
        }
        let hello = v["event"] == "hello";
        let changed = hello && v["data"]["connection_id"] != self.id;
        if changed {
            self.next = 0;
            self.id = field(&v["data"], "connection_id");
        }
        if (!hello && !self.ready && self.id.is_empty()) || v["seq"].as_u64() != Some(self.next) {
            self.reset();
            return Err("WebSocket event gap");
        }
        self.next = self.next.saturating_add(1);
        if self.ready {
            return Ok(None);
        }
        self.ready = true;
        Ok(Some(if self.connected_once {
            Event::Reconnected(changed || self.id.is_empty())
        } else {
            self.connected_once = true;
            Event::Connected
        }))
    }

    fn post_event(&self, v: &Value, me: &str, tx: &Sender<Event>, notify: fn()) -> Result<Event> {
        let raw: Value =
            serde_json::from_str(&field(&v["data"], "post")).map_err(|_| "Bad event")?;
        let p = Post::parse(&raw);
        if p.id.is_empty() || p.channel.is_empty() {
            return Err("Missing post identifiers");
        }
        if v["event"] == "posted"
            && !p.authored_by(me)
            && !tx.is_closed()
            && self.connection.fresh(&p.id)
        {
            notify();
            tx.send_blocking(Event::Activity(Box::new(crate::alerts::Incoming::parse(
                &v["data"], &raw, &p, me,
            ))))
            .map_err(|_| "Closed")?;
        }
        Ok(if v["event"] == "post_deleted" {
            let remove = self.connection.take_delete(&p.channel, &p.id);
            Event::Deleted(p.deletion(remove))
        } else if v["event"] == "post_edited" {
            Event::LiveEdit(p)
        } else {
            Event::Posts(p.channel.clone(), vec![p])
        })
    }

    fn dispatch(&mut self, v: &Value, me: &str, tx: &Sender<Event>, notify: fn()) -> Result<()> {
        if let Some(event) = self.accept(v)? {
            tx.send_blocking(event).map_err(|_| "Closed")?;
        }
        let data = &v["data"];
        let event = match v["event"].as_str() {
            Some(name @ ("post_revealed" | "post_burned" | "burn_on_read_all_revealed")) => {
                let Some(change) = crate::burn::Change::parse(name, data, me) else {
                    return Ok(());
                };
                Event::BurnChanged(change)
            }
            Some(name) if crate::groups::changed(name) => Event::GroupsChanged,
            Some("typing") => {
                let Some(writer) = crate::signals::Writer::parse(v, me) else {
                    return Ok(());
                };
                Event::Typing(writer)
            }
            Some("thread_updated" | "thread_follow_changed" | "thread_read_changed") => {
                Event::ThreadsChanged(field(data, "team_id"))
            }
            Some("post_unread") => Event::UnreadFrom(
                field(&v["broadcast"], "channel_id"),
                data["last_viewed_at"].as_i64().unwrap_or_default(),
            ),
            Some("channel_member_updated") => {
                let member = serde_json::from_str::<Value>(&field(data, "channelMember"))
                    .map_err(|_| "Bad membership")?;
                if member["user_id"] != me {
                    return Ok(());
                }
                Event::Member(
                    field(&member, "channel_id"),
                    member["notify_props"]["mark_unread"] == "mention",
                    member["last_viewed_at"].as_i64(),
                    crate::alerts::Override::parse(&member["notify_props"]),
                )
            }
            // The event only invalidates a policy. Read authoritative settings
            // over the authenticated session before using or displaying them.
            Some("config_changed") => Event::ConfigChanged,
            Some("preference_changed" | "preferences_changed" | "preferences_deleted") => {
                Event::PreferencesChanged
            }
            Some(
                "sidebar_category_created"
                | "sidebar_category_updated"
                | "sidebar_category_deleted"
                | "sidebar_category_order_updated",
            ) => Event::CategoriesChanged(field(&v["broadcast"], "team_id")),
            Some(
                "channel_bookmark_created"
                | "channel_bookmark_updated"
                | "channel_bookmark_sorted"
                | "channel_bookmark_deleted",
            ) => Event::BookmarksChanged(field(&v["broadcast"], "channel_id")),
            Some("status_change") => Event::Presence(field(data, "user_id"), field(data, "status")),
            Some("user_updated") => profile_change(data),
            Some(
                "scheduled_post_created" | "scheduled_post_updated" | "scheduled_post_deleted",
            ) => Event::ScheduleChanged,
            Some("draft_created" | "draft_updated" | "draft_deleted") => Event::DraftsChanged,
            Some(kind @ ("open_dialog" | "ephemeral_message")) => {
                let Some(event) = private_event(kind, data) else {
                    return Ok(());
                };
                event
            }
            Some("emoji_added") => Event::Custom(crate::custom::Reply::Added),
            Some("post_acknowledgement_added" | "post_acknowledgement_removed") => {
                let data = serde_json::from_str::<Value>(&field(data, "acknowledgement"))
                    .map_err(|_| "Bad acknowledgement")?;
                let Some(row) =
                    crate::Receipt::parse(&data, v["event"] == "post_acknowledgement_added")
                else {
                    return Ok(());
                };
                Event::Acknowledged(row)
            }
            Some("reaction_added" | "reaction_removed") => {
                let reaction = serde_json::from_str::<Value>(&field(data, "reaction"))
                    .map_err(|_| "Bad reaction")?;
                Event::Reaction(
                    field(&reaction, "post_id"),
                    field(&reaction, "emoji_name"),
                    field(&reaction, "user_id"),
                    v["event"] == "reaction_added",
                )
            }
            Some("posted" | "post_edited" | "post_deleted") => {
                self.post_event(v, me, tx, notify)?
            }
            _ => match crate::manage::Change::parse(v, me) {
                Some(change) => Event::Access(change),
                None => return Ok(()),
            },
        };
        tx.send_blocking(event).map_err(|_| "Closed")
    }

    fn connect(&self, session: &Session) -> Result<Socket> {
        let url = self.url(&session.base)?;
        let tcp = url
            .socket_addrs(|| None)
            .map_err(|_| OFFLINE)?
            .into_iter()
            .find_map(|addr| TcpStream::connect_timeout(&addr, TIMEOUT).ok())
            .ok_or(OFFLINE)?;
        tcp.set_read_timeout(Some(TIMEOUT)).map_err(|_| OFFLINE)?;
        tcp.set_write_timeout(Some(TIMEOUT)).map_err(|_| OFFLINE)?;
        let mut request = url.as_str().into_client_request().map_err(|_| OFFLINE)?;
        session.http.socket_headers(request.headers_mut(), &url)?;
        let (mut socket, _) =
            tungstenite::client_tls_with_config(request, tcp, None, Some(crate::tls::websocket()?))
                .map_err(|e| match e {
                    tungstenite::HandshakeError::Failure(Error::Http(response))
                        if response.status().as_u16() == 401 =>
                    {
                        "Authentication failed"
                    }
                    tungstenite::HandshakeError::Failure(Error::Tls(_)) => {
                        "WebSocket TLS handshake failed."
                    }
                    _ => OFFLINE,
                })?;
        // Set the polling timeout on the socket that actually reads. On
        // Windows changing SO_RCVTIMEO through a duplicated socket can leave
        // the reader waiting for the full handshake timeout.
        let reader = match socket.get_ref() {
            MaybeTlsStream::Plain(tcp) => tcp,
            MaybeTlsStream::Rustls(stream) => &stream.sock,
            _ => return Err(OFFLINE),
        };
        reader
            .set_read_timeout(Some(Duration::from_millis(450)))
            .map_err(|_| OFFLINE)?;
        socket
            .send(Message::text(
                json!({"seq":1,"action":"authentication_challenge","data":{"token":session.token}})
                    .to_string(),
            ))
            .map_err(|_| OFFLINE)?;
        Ok(socket)
    }

    pub(super) fn listen(
        &mut self,
        session: &Session,
        tx: &Sender<Event>,
        me: &str,
        notify: fn(),
    ) -> Result<()> {
        self.ready = false;
        self.connection = session.http.connection().clone();
        let endpoint = session.http.endpoint();
        if self.endpoint != endpoint {
            self.reset();
            self.endpoint = endpoint;
        }
        let mut socket = self.connect(session)?;
        let (output, mut pipe) = crate::signals::Pipe::open();
        let mut control = Some(output);
        let start = Instant::now();
        let mut last = start;
        let mut ping = None;
        let connection = session.http.connection();
        while !tx.is_closed() && !connection.closed() {
            if session.http.must_verify() && session.invalidated() {
                return Err(crate::auth::EXPIRED);
            }
            if !self.ready && start.elapsed() >= TIMEOUT {
                self.reset();
                return Err(OFFLINE);
            }
            if ping.is_some_and(|(_, at): (u64, Instant)| at.elapsed() >= TIMEOUT) {
                return Err("WebSocket heartbeat timed out.");
            }
            if self.ready {
                if let Some(output) = control.take() {
                    connection.verified();
                    session.http.socket_id(&self.id);
                    tx.send_blocking(Event::Socket(Some(output)))
                        .map_err(|_| "Closed")?;
                }
                if ping.is_none()
                    && (connection.probe() || last.elapsed() >= Duration::from_secs(30))
                {
                    let (seq, frame) = pipe.ping();
                    socket.send(Message::text(frame)).map_err(|_| OFFLINE)?;
                    ping = Some((seq, Instant::now()));
                    last = Instant::now();
                }
                for frame in pipe.drain(Instant::now()) {
                    socket.send(Message::text(frame)).map_err(|_| OFFLINE)?;
                }
            }
            match socket.read() {
                Ok(Message::Text(text)) => {
                    let value: Value =
                        serde_json::from_str(&text).map_err(|_| "Malformed WebSocket event")?;
                    if matches!(
                        value["event"].as_str(),
                        Some(
                            "user_removed"
                                | "leave_team"
                                | "channel_deleted"
                                | "post_deleted"
                                | "post_burned"
                        )
                    ) {
                        session.http.clear_cache();
                    }
                    if ping.is_some_and(|(seq, _)| value["seq_reply"] == seq) {
                        ping = None;
                    }
                    self.dispatch(&value, me, tx, notify)?;
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(_) => return Err(OFFLINE),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hello(id: &str, seq: u64) -> Value {
        json!({"event":"hello","seq":seq,"data":{"connection_id":id}})
    }
    #[test]
    fn dialog_socket_messages_are_isolated_from_commands() -> crate::fixture::Test {
        let (tx, rx) = async_channel::unbounded();
        let mut stream = Stream::default();
        stream.dispatch(&hello("hello", 0), "me", &tx, || {})?;
        assert!(matches!(rx.try_recv()?, Event::Connected));
        for (seq, data) in [
            (1, json!("bad")),
            (2, json!({"trigger_id":"abc"}).to_string().into()),
        ] {
            stream.dispatch(
                &json!({"event":"open_dialog","seq":seq,"data":{"dialog":data}}),
                "me",
                &tx,
                || {},
            )?;
        }
        assert!(matches!(rx.try_recv()?, Event::OpenDialog(_)));
        assert!(rx.try_recv().is_err());
        Ok(())
    }
    #[test]
    fn handshake_replay_and_gap() -> Result<()> {
        let mut stream = Stream::default();
        let ack = json!({"status":"OK","seq_reply":1});
        assert!(stream.accept(&ack)?.is_none());
        assert!(stream.accept(&json!({"event":"posted","seq":0})).is_err());
        assert!(matches!(
            stream.accept(&hello("a", 0))?,
            Some(Event::Connected)
        ));
        assert!(stream.accept(&ack)?.is_none());
        assert_eq!(
            stream.url("https://chat.test/sub")?.as_str(),
            "wss://chat.test/sub/api/v4/websocket?connection_id=a&sequence_number=1"
        );
        stream.ready = false;
        assert!(matches!(
            stream.accept(&hello("a", 1))?,
            Some(Event::Reconnected(false))
        ));
        stream.ready = false;
        assert!(matches!(
            stream.accept(&hello("b", 0))?,
            Some(Event::Reconnected(true))
        ));
        assert!(stream.accept(&json!({"event":"posted","seq":7})).is_err());
        assert!(stream.url("https://chat.test")?.query().is_none());
        assert!(matches!(
            stream.accept(&hello("c", 0))?,
            Some(Event::Reconnected(true))
        ));
        stream.ready = false;
        assert!(matches!(
            stream.accept(&json!({"event":"unknown","seq":1}))?,
            Some(Event::Reconnected(false))
        ));
        assert!(
            stream
                .accept(&json!({"event":"unknown","seq":2}))?
                .is_none()
        );
        assert!(
            stream
                .accept(&json!({"seq_reply":1,"status":"FAIL"}))
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn loopback_resume_and_sequence_loss() -> std::result::Result<(), Box<dyn std::error::Error>> {
        use tungstenite::handshake::server::{Request, Response};
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let api = std::net::TcpListener::bind("127.0.0.1:0")?;
        let origin = format!("http://{}", api.local_addr()?);
        let session = Session {
            binding: crate::accounts::Binding::default(),
            immediate: std::sync::Mutex::default(),
            username: "reader".into(),
            managed: false,
            me: "person".into(),
            config: crate::Capabilities::default(),
            http: crate::transport::Transport::new(&origin, "test", crate::Cookies::default())?,
            token: "test".into(),
            base: origin.clone(),
        };
        session.http.configure_socket(
            &json!({"WebsocketURL":format!("ws://{}/sub",listener.local_addr()?)}),
        );
        let link = session.http.connection().clone();
        let fake = std::thread::spawn(move || -> Result<()> {
            for messages in [
                vec![hello("test", 0)],
                vec![
                    json!({"event":"preferences_changed","seq":1}),
                    json!({"event":"ignored","seq":4}),
                ],
            ] {
                let (tcp, _) = listener.accept().map_err(|_| OFFLINE)?;
                tcp.set_read_timeout(Some(Duration::from_secs(5)))
                    .map_err(|_| OFFLINE)?;
                let initial = messages.len() == 1;
                let mut ws = tungstenite::accept_hdr(tcp, |req: &Request, response: Response| {
                    assert_eq!(req.uri().path(), "/sub/api/v4/websocket");
                    assert_eq!(
                        req.uri().query(),
                        (!initial).then_some("connection_id=test&sequence_number=1")
                    );
                    assert_eq!(req.headers()["origin"], origin);
                    assert!(!req.headers().contains_key("cookie"));
                    Ok(response)
                })
                .map_err(|_| OFFLINE)?;
                let first = ws.read().map_err(|_| OFFLINE)?;
                assert!(
                    first
                        .to_text()
                        .is_ok_and(|s| s.contains("authentication_challenge"))
                );
                for msg in messages {
                    ws.send(Message::text(msg.to_string()))
                        .map_err(|_| OFFLINE)?;
                }
                if initial {
                    let start = Instant::now();
                    while !link.online() && start.elapsed() < Duration::from_secs(3) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    assert!(link.online());
                    link.network_changed();
                    let ping = ws
                        .read()
                        .map_err(|_| "No heartbeat within five seconds of a network hint")?;
                    let value: Value =
                        serde_json::from_slice(&ping.into_data()).map_err(|_| OFFLINE)?;
                    assert_eq!(value, json!({"seq":2,"action":"ping"}));
                    ws.send(Message::text(
                        json!({"seq_reply":2,"status":"OK","data":{"text":"pong"}}).to_string(),
                    ))
                    .map_err(|_| OFFLINE)?;
                }
                let _ = ws.close(None);
            }
            Ok(())
        });
        let (tx, rx) = async_channel::unbounded();
        let mut stream = Stream::default();
        stream.listen(&session, &tx, "person", || {})?;
        assert!(matches!(rx.try_recv()?, Event::Connected));
        assert!(matches!(rx.try_recv()?, Event::Socket(Some(_))));
        assert_eq!(
            stream.listen(&session, &tx, "person", || {}),
            Err("WebSocket event gap")
        );
        assert!(matches!(rx.try_recv()?, Event::Reconnected(false)));
        assert!(matches!(rx.try_recv()?, Event::PreferencesChanged));
        assert!(matches!(rx.try_recv()?, Event::Socket(Some(_))));
        assert_eq!(stream.next, 0);
        fake.join().map_err(|_| "socket task failed")??;
        Ok(())
    }
    #[test]
    fn disappearing_post_events_update_only_the_correct_side_and_survive_replay()
    -> crate::fixture::Test {
        let mut stream = Stream::default();
        let (tx, rx) = async_channel::unbounded();
        stream.dispatch(&hello("a", 0), "me", &tx, || {})?;
        assert!(matches!(rx.try_recv()?, Event::Connected));
        let content =
            json!({"id":"p","user_id":"other","metadata":{"expire_at":444},"message":"secret"});
        let mut recipient = Post::parse(&json!({"id":"p","user_id":"other","type":"burn_on_read"}));
        let mut sender = recipient.clone();
        sender.author = "me".into();
        let events = [
            ("post_revealed", json!({"post":content.to_string()})),
            (
                "post_revealed",
                json!({"post":{"id":"p","user_id":"me"},"recipients":["a","b"]}),
            ),
            (
                "burn_on_read_all_revealed",
                json!({"post_id":"p","sender_expire_at":"555"}),
            ),
            ("post_burned", json!({"post_id":"p"})),
        ];
        for (index, (name, data)) in events.into_iter().enumerate() {
            stream.dispatch(
                &json!({"event":name,"seq":index+1,"data":data}),
                "me",
                &tx,
                || {},
            )?;
            let Event::BurnChanged(change) = rx.try_recv()? else {
                return Err("unexpected body".into());
            };
            if index == 3 {
                assert!(matches!(change,crate::burn::Change::Removed(ref id) if id=="p"));
            }
            change.apply(&mut recipient, "me");
            change.apply(&mut sender, "me");
        }
        let stamp = sender.burn.as_deref().ok_or("no sender stamp")?;
        assert_eq!((stamp.deadline(), stamp.readers), (Some(555), 2));
        let mut timeline = crate::Timeline::default();
        timeline.merge(recipient);
        for at in [0, 555, 444] {
            timeline.merge(Post::parse(
                &json!({"id":"p","type":"burn_on_read","metadata":{"expire_at":at}}),
            ));
        }
        let stored = timeline.rows[0].burn.as_deref().ok_or("recipient")?;
        assert_eq!((stored.deadline(), stored.readers), (Some(444), 0));
        assert!(
            crate::burn::Change::parse("post_revealed", &json!({"post":"bad"}), "me").is_none()
        );
        assert!(
            crate::burn::Change::parse("post_burned", &json!({"post_id":"../bad"}), "me").is_none()
        );
        Ok(())
    }

    #[test]
    fn typing_follows_channel_and_parent_and_skips_my_own_keys() -> crate::fixture::Test {
        let mut stream = Stream::default();
        let (tx, rx) = async_channel::unbounded();
        stream.dispatch(&hello("a", 0), "me", &tx, || {})?;
        assert!(matches!(rx.try_recv()?, Event::Connected));
        for (seq, user) in [(1, "me"), (2, "alice")] {
            stream.dispatch(
                &json!({"event":"typing","seq":seq,"data":{"user_id":user,"parent_id":"p"},
                "broadcast":{"channel_id":"c"}}),
                "me",
                &tx,
                || {},
            )?;
        }
        assert!(
            matches!(rx.try_recv()?,Event::Typing(w) if w.user=="alice" && w.root=="p" && w.channel=="c")
        );
        assert!(rx.try_recv().is_err());
        let post =
            json!({"id":"p","channel_id":"c","user_id":"alice","message":"Edited"}).to_string();
        stream.dispatch(
            &json!({"event":"post_edited","seq":3,"data":{"post":post}}),
            "me",
            &tx,
            || {},
        )?;
        assert!(matches!(rx.try_recv()?,Event::LiveEdit(p) if p.id=="p"));
        Ok(())
    }

    #[test]
    fn acknowledgements_come_from_the_post_event() -> Result<()> {
        let (tx, rx) = async_channel::unbounded();
        let mut s = Stream::default();
        s.dispatch(&hello("a", 0), "me", &tx, || {})?;
        assert!(matches!(rx.try_recv(), Ok(Event::Connected)));
        let ack = json!({"user_id":"u","post_id":"p","acknowledged_at":1}).to_string();
        for (seq, event, expected) in [
            (1, "post_acknowledgement_added", Some(1)),
            (2, "post_acknowledgement_removed", None),
        ] {
            s.dispatch(
                &json!({"seq":seq,"event":event,"data":{"acknowledgement":ack}}),
                "me",
                &tx,
                || {},
            )?;
            assert!(
                matches!(rx.try_recv(),Ok(Event::Acknowledged(a)) if a.user=="u"&&a.post=="p"&&a.time==expected)
            );
        }
        Ok(())
    }
    #[test]
    fn private_confirmations_stay_out_of_the_timeline() -> Result<()> {
        let (tx, rx) = async_channel::unbounded();
        let mut s = Stream::default();
        s.dispatch(&hello("a", 0), "me", &tx, || {})?;
        assert!(matches!(rx.try_recv(), Ok(Event::Connected)));
        for (index, props) in [
            json!({"type":"reminder","target_time":2,"post_id":"id"}),
            json!({"type":"reminder","target_time":2,"post_id":".."}),
            Value::Null,
        ]
        .into_iter()
        .enumerate()
        {
            let post = json!({"id":"p","channel_id":"c","message":"hi","props":props});
            s.dispatch(&json!({"seq":index+1,"event":"ephemeral_message","data":{"post":post.to_string()}}),"me",&tx,||{})?;
            let Ok(Event::Private(note)) = rx.try_recv() else {
                return Err("Missing private message");
            };
            assert_eq!(note.id, "p");
            assert_eq!(note.channel, "c");
            assert_eq!(note.message, "hi");
            assert_eq!(
                note.reminder.map(|(post, time)| (post, time.as_second())),
                (index == 0).then(|| ("id".to_string(), 2))
            );
        }
        s.dispatch(
            &json!({"seq":4,"event":"ephemeral_message","data":{"post":"{}"}}),
            "me",
            &tx,
            || {},
        )?;
        assert!(rx.try_recv().is_err());
        Ok(())
    }
    #[test]
    fn materialized_history_suppresses_replayed_alerts_in_only_one_session() -> crate::fixture::Test
    {
        let (tx, rx) = async_channel::unbounded();
        let data = json!({"id":"known","user_id":"peer","channel_id":"channel","message":"old"});
        let mut original = Stream::default();
        original.connection.remember(&crate::Page {
            posts: vec![Post::parse(&data)],
            parent: None,
            beginning: true,
            end: true,
        });
        let mut other = Stream::default();
        for stream in [&mut original, &mut other] {
            stream.dispatch(&hello("same", 0), "me", &tx, || {})?;
            stream.dispatch(
                &json!({"event":"posted","seq":1,"data":{"post":data.to_string()}}),
                "me",
                &tx,
                || {},
            )?;
        }
        let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(matches!(
            events.as_slice(),
            [
                Event::Connected,
                Event::Posts(..),
                Event::Connected,
                Event::Activity(_),
                Event::Posts(..)
            ]
        ));
        Ok(())
    }
    #[test]
    fn one_shot_local_deletions_are_isolated_and_remote_placeholders_are_clean()
    -> crate::fixture::Test {
        use crate::fixture::{Exchange, run};
        let raw = json!({"channel_id":"room","id":"post","user_id":"reader","message":"private",
            "create_at":42, "file_ids":["file"], "metadata":{"files":[{"id":"file","name":"private.png"}]},
            "props":{"attachments":[{"text":"private"}]}});
        run(
            vec![
                Exchange::new("DELETE", "posts/post", json!({})).status(403),
                Exchange::new("DELETE", "posts/post", json!({"status":"OK"})),
            ],
            |session| {
                let post = Post::parse(&raw);
                let echo = json!({"event":"post_deleted","data":{"post":raw.to_string()}});
                let link = session.http.connection();
                let original = Stream {
                    connection: link.clone(),
                    ..Stream::default()
                };
                let other = Stream::default();
                let (tx, _rx) = async_channel::unbounded();
                let receive = |stream: &Stream| -> Result<Post> {
                    let Event::Deleted(p) = stream.post_event(&echo, "reader", &tx, || {})? else {
                        return Err("Missing deletion");
                    };
                    Ok(p)
                };
                assert!(session.delete_post(&post).is_err());
                assert!(receive(&original)?.deleted());
                let local = session.delete_post(&post)?;
                assert!(!local.deleted());
                let mut rows = crate::Timeline::default();
                rows.merge(post.clone());
                assert!(!link.take_delete("other", "post"));
                let remote = receive(&other)?;
                assert!(remote.deleted());
                rows.delete(&remote);
                rows.merge(post);
                let marker = rows.rows.first().ok_or("Missing remote marker")?;
                assert_eq!(marker.body, "Message deleted");
                assert!(
                    marker.deleted() && marker.files.is_empty() && marker.presentation.is_none()
                );
                assert!(!marker.ordinary() && !marker.authored_by("reader"));
                assert!(!serde_json::to_string(marker)?.contains("private"));
                let mut saved = crate::Workspace::default();
                saved.cache("room", &rows.rows);
                assert!(saved.cached("room").is_empty());
                let accepted = receive(&original)?;
                assert!(!accepted.deleted());
                rows.delete(&accepted);
                rows.delete(&local);
                rows.delete(&receive(&original)?);
                assert!(rows.rows.is_empty());
                link.mark_delete("room", "post");
                other.connection.mark_delete("room", "post");
                session.http.restart()?;
                assert!(receive(&original)?.deleted());
                assert!(!receive(&other)?.deleted());
                link.mark_delete("room", "post");
                session.http.shutdown();
                assert!(receive(&original)?.deleted());
                Ok(())
            },
        )
    }

    #[test]
    fn reply_deletions_preserve_thread_position_and_ignore_unrelated_requests()
    -> crate::fixture::Test {
        use crate::fixture::{Exchange, run};
        run(
            vec![
                Exchange::new("DELETE", "posts/reply", json!({})),
                Exchange::new("DELETE", "posts/reply/patch", json!({})),
                Exchange::new("DELETE", "posts/root", json!({})),
            ],
            |session| {
                let link = session.http.connection();
                let mut raw = json!({"channel_id":"room","id":"reply","root_id":"root","user_id":"reader","message":"private"});
                let marker = session.delete_post(&Post::parse(&raw))?;
                assert!(marker.deleted());
                assert_eq!(marker.root, "root");
                session
                    .request(reqwest::Method::DELETE, "posts/reply/patch")
                    .send()?;
                assert!(!link.take_delete("room", "reply"));
                raw["id"] = "../other".into();
                assert!(session.delete_post(&Post::parse(&raw)).is_err());
                raw["id"] = "root".into();
                raw["root_id"] = "".into();
                let post = Post::parse(&raw);
                let mut rows = crate::Timeline::default();
                rows.merge(post.clone());
                rows.delete(&session.delete_post(&post)?);
                assert!(link.take_delete("room", "root"));
                rows.delete(&post.deletion(true));
                assert!(rows.rows.is_empty());
                raw["delete_at"] = 42.into();
                let already = Post::parse(&raw);
                assert!(already.deleted());
                assert!(!already.body.contains("private"));
                Ok(())
            },
        )
    }
    #[test]
    fn replay_deduplicates_activity() -> Result<()> {
        let (tx, rx) = async_channel::unbounded();
        let mut s = Stream::default();
        let mut emit = |v: Value| s.dispatch(&v, "me", &tx, || {});
        emit(hello("a", 0))?;
        let body = json!({"id":"id","user_id":"peer","channel_id":"c"}).to_string();
        for seq in 1..=2 {
            emit(json!({"event":"posted","seq":seq,"data":{"post":body}}))?;
        }
        emit(json!({"event":"post_deleted","seq":3,"data":{"post":body}}))?;
        emit(json!({"event":"reaction_added","seq":4,"data":{"reaction":"{}"}}))?;
        emit(json!({"event":"preferences_changed","seq":5}))?;
        emit(json!({"event":"status_change","seq":6,"data":{"status":"online","user_id":"peer"}}))?;
        emit(json!({"event":"user_updated","seq":7,"data":{"user":{"id":"peer"}}}))?;
        emit(
            json!({"event":"user_updated","seq":8,"data":{"user":json!({"id":"peer"}).to_string()}}),
        )?;
        emit(
            json!({"event":"post_unread","seq":9,"data":{"last_viewed_at":12},"broadcast":{"channel_id":"c"}}),
        )?;
        emit(
            json!({"event":"channel_member_updated","seq":10,"data":{"channelMember":json!({"user_id":"me","channel_id":"c","notify_props":{"mark_unread":"mention"}}).to_string()}}),
        )?;
        emit(
            json!({"event":"config_changed","seq":11,"data":{"config":{"DefaultTheme":"unexpected"}}}),
        )?;
        let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(matches!(
            &events[..],
            [
                Event::Connected,
                Event::Activity(_),
                Event::Posts(..),
                Event::Posts(..),
                Event::Deleted(_),
                Event::Reaction(..),
                Event::PreferencesChanged,
                Event::Presence(id,status),
                Event::ProfileChanged(a),
                Event::ProfileChanged(b),Event::UnreadFrom(_,12),Event::Member(_,true,None,_),
                Event::ConfigChanged
            ] if id=="peer" && status=="online" && a=="peer" && a==b
        ));
        Ok(())
    }
}
