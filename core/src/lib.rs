//! Account-local Mattermost transport and conversation state.
mod searches;
pub use searches::{Preferences, SavedSearch, SearchWrite, Searches};
mod files;
pub use files::{Attachment, Preview};
mod directory;
pub use directory::{Directory, Membership, Memberships};
mod accounts;
pub use accounts::saved_sessions;
mod posts;
mod storage;
use async_channel::Sender;
pub use posts::{Action, Collection};
use reqwest::{
    Url,
    blocking::{Client, RequestBuilder},
};
use serde_json::{Value, json};
use std::{collections::HashMap, thread, time::Duration};
pub use storage::Workspace;
use tungstenite::Message;
use uuid::Uuid;

type Result<T> = std::result::Result<T, &'static str>;

fn origin(input: &str) -> Result<String> {
    let url = Url::parse(input.trim()).map_err(|_| "Enter the full server URL")?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !(url.scheme() == "https"
            || url.scheme() == "http"
                && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
    {
        return Err("Use HTTPS or a local test server without embedded credentials");
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
}
fn field(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().into()
}
fn items(v: &Value) -> Vec<Item> {
    let mut rows: Vec<_> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["delete_at"].as_i64().unwrap_or_default() == 0)
        .map(|v| {
            let mut name = field(v, "display_name");
            if name.is_empty() {
                name = field(v, "name");
            }
            Item {
                id: field(v, "id"),
                name,
            }
        })
        .collect();
    rows.sort_by_cached_key(|r| r.name.to_lowercase());
    rows
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Post {
    pub id: String,
    pub channel: String,
    pub author: String,
    pub body: String,
    pub root: String,
    pub time: i64,
    pending: String,
    revision: i64,
    pub failed: bool,
    #[serde(default)]
    pub files: Vec<Attachment>,
    pub pinned: bool,
    pub reactions: Vec<(String, String)>,
}
impl Post {
    #[must_use]
    pub fn key(&self) -> &str {
        if self.id.is_empty() {
            &self.pending
        } else {
            &self.id
        }
    }
    fn parse(v: &Value) -> Self {
        Self {
            id: field(v, "id"),
            channel: field(v, "channel_id"),
            author: field(v, "user_id"),
            body: field(v, "message"),
            root: field(v, "root_id"),
            time: v["create_at"].as_i64().unwrap_or_default(),
            pending: field(v, "pending_post_id"),
            revision: v["update_at"].as_i64().unwrap_or_default(),
            failed: false,
            files: Attachment::parse(v),
            pinned: v["is_pinned"] == true,
            reactions: v["metadata"]["reactions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| (field(r, "emoji_name"), field(r, "user_id")))
                .collect(),
        }
    }
    #[must_use]
    pub const fn sending(&self) -> bool {
        self.id.is_empty() && !self.failed
    }
}

#[derive(Default)]
pub struct Timeline {
    pub rows: Vec<Post>,
    deleted: HashMap<String, i64>,
    provisional: std::collections::HashSet<String>,
    detached: bool,
    beginning: bool,
}
impl Timeline {
    /// Extend the window towards the past without displacing its oldest rows
    /// with incoming messages. Ignore responses for a superseded cursor.
    pub fn prepend(&mut self, cursor: &str, posts: Vec<Post>) {
        if self
            .rows
            .iter()
            .find(|p| !p.id.is_empty())
            .is_none_or(|p| p.id != cursor)
        {
            return;
        }
        self.beginning = posts.len() < 100;
        for post in posts {
            self.insert(post, true);
        }
    }
    #[must_use]
    pub const fn detached(&self) -> bool {
        self.detached
    }
    #[must_use]
    pub const fn can_prepend(&self) -> bool {
        !self.beginning && self.rows.len() >= 100
    }
    pub fn latest(&mut self) {
        self.rows.retain(|p| p.id.is_empty());
        self.detached = false;
        self.beginning = false;
    }
    pub fn seed(&mut self, posts: &[Post]) {
        for post in posts {
            self.insert(post.clone(), false);
            self.provisional.insert(post.id.clone());
        }
    }
    pub fn discard_snapshot(&mut self) {
        self.rows.retain(|p| !self.provisional.contains(&p.id));
        self.provisional.clear();
    }
    pub fn merge(&mut self, post: Post) {
        self.provisional.remove(&post.id);
        self.insert(post, false);
    }
    fn insert(&mut self, post: Post, older: bool) {
        if self.deleted.contains_key(&post.id)
            || (post.id.is_empty()
                && self
                    .rows
                    .iter()
                    .any(|p| !p.id.is_empty() && p.pending == post.pending))
        {
            return;
        }
        if !post.id.is_empty() && !post.pending.is_empty() {
            self.rows
                .retain(|p| !p.id.is_empty() || p.pending != post.pending);
        }
        if let Some(old) = self.rows.iter_mut().find(|p| {
            if post.id.is_empty() {
                p.id.is_empty() && p.pending == post.pending
            } else {
                p.id == post.id
            }
        }) {
            if post.revision >= old.revision {
                *old = post;
            }
        } else {
            if self.detached && !older && !post.id.is_empty() {
                return;
            }
            self.rows.push(post);
        }
        self.rows
            .sort_by(|a, b| (a.time, &a.id).cmp(&(b.time, &b.id)));
        if self.rows.len() > 500 {
            self.detached |= older;
            let discard = if self.detached {
                self.rows.iter().rposition(|p| !p.id.is_empty())
            } else {
                self.beginning = false;
                self.rows.iter().position(|p| !p.id.is_empty())
            };
            if let Some(i) = discard {
                self.rows.remove(i);
            }
        }
    }
    pub fn delete(&mut self, post: &Post) {
        self.rows.retain(|p| p.id != post.id);
        self.deleted.insert(post.id.clone(), post.revision);
    }
}

pub enum Command {
    Preferences,
    WriteSearch(SearchWrite),
    Download(String, std::path::PathBuf),
    Preview(String),
    Unread(String),
    Directory(String, Directory),
    Teams,
    Before(String, String),
    Collection(Collection),
    Action(Post, Action),
    Channels(String),
    History(String),
    Send(Post),
    Author(String),
    Logout,
}
pub enum Event {
    Preferences(Preferences),
    PreferencesChanged,
    SearchWritten(SearchWrite),
    Preview(String, Preview),
    Counts(String, u64, u64),
    Activity(String),
    SignedOut,
    SignedIn(String, Box<Workspace>, Option<Sender<Workspace>>),
    Teams(Vec<Item>),
    Collection(Collection, Vec<Post>),
    Edited(Post),
    Changed(Post, &'static str),
    Saved(String, bool),
    Channels(String, Vec<Item>, Memberships),
    Found(String, Directory, Vec<Item>),
    Updated(String, Directory),
    Opened(String, String),
    Posts(String, Vec<Post>),
    Recent(String, Vec<Post>),
    Earlier(String, String, Vec<Post>),
    Deleted(Post),
    Author(Item),
    Notice(&'static str),
    Rejected(&'static str),
    Connected,
}

struct Session {
    me: String,
    base: String,
    token: String,
    http: Client,
}
fn response(request: RequestBuilder) -> Result<Value> {
    let r = request.send().map_err(|_| "Cannot reach server")?;
    if !r.status().is_success() {
        return Err(match r.status().as_u16() {
            401 | 403 => "Access denied. Check credentials or permissions.",
            429 => "Rate limited. Try again later.",
            _ => "Server rejected the request",
        });
    }
    r.json().map_err(|_| "Invalid server response")
}
impl Session {
    fn get(&self, path: &str) -> RequestBuilder {
        self.http
            .get(format!("{}/api/v4/{path}", self.base))
            .bearer_auth(&self.token)
    }
    fn execute(&self, cmd: Command) -> Result<Event> {
        Ok(match cmd {
            Command::Preferences => return self.preferences(),
            Command::WriteSearch(row) => return self.write_search(row),
            Command::Directory(team, action) => return self.directory(team, action),
            Command::Unread(channel) => {
                let v = response(self.get(&format!("users/me/channels/{channel}/unread")))?;
                Event::Counts(
                    channel,
                    v["msg_count"].as_u64().unwrap_or_default(),
                    v["mention_count"].as_u64().unwrap_or_default(),
                )
            }
            Command::Teams => Event::Teams(items(&response(self.get("users/me/teams"))?)),
            Command::Channels(team) => return self.channels(team),
            Command::Collection(q) => return self.collection(q),
            Command::Action(post, action) => return self.action(post, action),
            Command::Before(channel, before) => {
                let v = response(
                    self.get(&format!("channels/{channel}/posts?per_page=100"))
                        .query(&[("before", &before)]),
                )?;
                Event::Earlier(channel, before, posts::posts(&v)?)
            }
            Command::History(channel) => {
                let v = response(self.get(&format!("channels/{channel}/posts?per_page=100")))?;
                Event::Recent(channel, posts::posts(&v)?)
            }
            Command::Author(id) => {
                let v = response(self.get(&format!("users/{id}")))?;
                Event::Author(Item {
                    id,
                    name: field(&v, "username"),
                })
            }
            Command::Download(id, path) => return self.download(&id, &path),
            Command::Preview(id) => return self.preview(id),
            Command::Send(mut p) => {
                if self.send(&mut p).is_err() {
                    p.failed = true;
                }
                Event::Posts(p.channel.clone(), vec![p])
            }
            Command::Logout => return Err("Signed out"),
        })
    }
    fn listen(&self, tx: &Sender<Event>, me: &str, notify: fn()) -> Result<()> {
        let url = format!("{}/api/v4/websocket", self.base.replacen("http", "ws", 1));
        let (mut socket, _) = tungstenite::connect(url.as_str()).map_err(|_| "Offline")?;
        socket
            .send(Message::text(
                json!({"seq":1,"action":"authentication_challenge","data":{"token":self.token}})
                    .to_string(),
            ))
            .map_err(|_| "Offline")?;
        let mut seen = std::collections::VecDeque::new();
        while !tx.is_closed() {
            let msg = socket.read().map_err(|_| "Offline")?;
            let Message::Text(s) = msg else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&s) else {
                continue;
            };
            let event = match v["event"].as_str() {
                Some("preference_changed" | "preferences_changed" | "preferences_deleted") => {
                    Event::PreferencesChanged
                }
                Some("posted" | "post_edited" | "post_deleted") => {
                    let p = Post::parse(
                        &serde_json::from_str(&field(&v["data"], "post"))
                            .map_err(|_| "Bad event")?,
                    );
                    if v["event"] == "posted"
                        && p.author != me
                        && !tx.is_closed()
                        && !seen.contains(&p.id)
                    {
                        if seen.len() >= 512 {
                            seen.pop_front();
                        }
                        seen.push_back(p.id.clone());
                        notify();
                        tx.send_blocking(Event::Activity(p.channel.clone()))
                            .map_err(|_| "Closed")?;
                    }
                    if v["event"] == "post_deleted" {
                        Event::Deleted(p)
                    } else {
                        Event::Posts(p.channel.clone(), vec![p])
                    }
                }
                _ if v["seq_reply"] == 1 && v["status"] == "OK" => Event::Connected,
                _ if v["status"] == "FAIL" => return Err("Authentication failed"),
                _ => continue,
            };
            tx.send_blocking(event).map_err(|_| "Closed")?;
        }
        Ok(())
    }
}

pub struct Login {
    pub server: String,
    pub user: String,
    pub secret: String,
    pub code: String,
}
pub const MFA_REQUIRED: &str = "Enter your password again with a current authentication code.";
fn login_error(error: &Value) -> &'static str {
    match error["id"].as_str() {
        Some(id)
            if id
                .split('.')
                .any(|part| part.starts_with("mfa") || part.contains("_mfa")) =>
        {
            MFA_REQUIRED
        }
        _ => "Sign in failed. Check credentials.",
    }
}
impl Login {
    fn password_request(&self) -> Value {
        let mut data = json!({"login_id":self.user,"password":self.secret});
        if !self.code.trim().is_empty() {
            data["token"] = json!(self.code.trim());
        }
        data
    }
}
fn vault() -> keyring::Result<keyring::Entry> {
    keyring::Entry::new("murmur", "active-session")
}
fn authenticate(input: Option<Login>) -> Result<(Session, String)> {
    let login = if let Some(l) = input {
        l
    } else {
        saved_sessions().into_iter().next().ok_or("")?
    };
    let base = origin(&login.server)?;
    let http = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Network unavailable")?;
    let token = if login.user.is_empty() {
        login.secret
    } else {
        let res = http
            .post(format!("{base}/api/v4/users/login"))
            .json(&login.password_request())
            .send()
            .map_err(|_| "Cannot reach server")?;
        if !res.status().is_success() {
            return Err(login_error(&res.json().unwrap_or_default()));
        }
        res.headers()
            .get("Token")
            .and_then(|t| t.to_str().ok())
            .ok_or("Sign in failed. Check credentials.")?
            .to_owned()
    };
    let mut session = Session {
        base,
        token,
        http,
        me: String::new(),
    };
    let me = response(session.get("users/me"))?;
    session.me = field(&me, "id");
    if session.me.is_empty() {
        return Err("Missing profile identifier");
    }
    Ok((session, field(&me, "id")))
}

/// A fresh channel pair isolates each session, including late responses.
#[must_use]
pub fn connect(login: Option<Login>) -> (Sender<Command>, async_channel::Receiver<Event>) {
    connect_with_notifications(login, || {})
}
/// Run the notification hook on the socket worker, even when rendering is paused.
#[must_use]
pub fn connect_with_notifications(
    login: Option<Login>,
    notify: fn(),
) -> (Sender<Command>, async_channel::Receiver<Event>) {
    let (commands, rx) = async_channel::unbounded();
    let (tx, events) = async_channel::unbounded();
    thread::spawn(move || {
        let (session, id) = match authenticate(login) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = tx.send_blocking(Event::Rejected(e));
                return;
            }
        };
        let storage = storage::Store::open(&session.base, &id)
            .and_then(|store| store.load().map(|state| (store, state)));
        let mut warning = None;
        let (state, saver) = match storage {
            Ok((store, state)) => {
                let (save, changes) = async_channel::unbounded();
                let notices = tx.clone();
                thread::spawn(move || {
                    while let Ok(mut next) = changes.recv_blocking() {
                        while let Ok(latest) = changes.try_recv() {
                            next = latest;
                        }
                        if let Err(e) = store.save(&next) {
                            let _ = notices.send_blocking(Event::Notice(e));
                        }
                    }
                });
                (state, Some(save))
            }
            Err(e) => {
                warning = Some(e);
                (Workspace::default(), None)
            }
        };
        if tx
            .send_blocking(Event::SignedIn(id.clone(), Box::new(state), saver))
            .is_err()
        {
            return;
        }
        if let Some(e) = warning {
            let _ = tx.send_blocking(Event::Notice(e));
        }
        let persisted = session.remember().is_ok();
        if !persisted {
            let _ = tx.send_blocking(Event::Notice(
                "Credential storage unavailable. This session is temporary.",
            ));
        }
        let session = std::sync::Arc::new(session);
        let ws = session.clone();
        let updates = tx.clone();
        thread::spawn(move || {
            while !updates.is_closed() {
                let _ = ws.listen(&updates, &id, notify);
                if updates
                    .send_blocking(Event::Notice("Disconnected. Reconnecting…"))
                    .is_err()
                {
                    break;
                }
                thread::sleep(Duration::from_secs(3));
            }
        });
        while let Ok(cmd) = rx.recv_blocking() {
            if matches!(cmd, Command::Logout) {
                if persisted && session.forget().is_err() {
                    let _ = tx.send_blocking(Event::Notice("Unable to clear saved credentials"));
                    continue;
                }
                let _ = tx.send_blocking(Event::SignedOut);
                break;
            }
            if tx
                .send_blocking(session.execute(cmd).unwrap_or_else(Event::Notice))
                .is_err()
            {
                break;
            }
        }
    });
    (commands, events)
}

#[must_use]
pub fn outgoing(channel: String, author: String, body: String, root: String) -> Post {
    let pending = format!("{author}:{}", Uuid::new_v4());
    Post {
        channel,
        author,
        body,
        root,
        pending,
        id: String::new(),
        revision: 0,
        time: i64::MAX,
        failed: false,
        files: vec![],
        pinned: false,
        reactions: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authentication_code_is_transient() {
        let mut login = Login {
            server: String::new(),
            user: "name".into(),
            secret: "password".into(),
            code: " 012345 ".into(),
        };
        assert_eq!(login.password_request()["token"], "012345");
        login.code.clear();
        assert!(login.password_request().get("token").is_none());
        assert_eq!(
            login_error(&json!({"id":"api.user.login.mfa_required.app_error"})),
            MFA_REQUIRED
        );
        assert_ne!(
            login_error(&json!({"id":"invalid","message":"secret"})),
            MFA_REQUIRED
        );
    }
    #[test]
    fn rejects_cleartext_and_embedded_secrets() {
        assert!(
            authenticate(Some(Login {
                server: "http://chat.invalid".into(),
                user: String::new(),
                code: String::new(),
                secret: "private".into()
            }))
            .is_err()
        );
        for url in [
            "http://chat.invalid",
            "https://u:secret@chat.invalid",
            "https://chat.invalid/?secret",
        ] {
            assert!(origin(url).is_err());
        }
        assert_eq!(
            origin("https://chat.invalid/path/").as_deref(),
            Ok("https://chat.invalid/path")
        );
    }
    #[test]
    fn replay_edit_delete_and_stale_history() {
        let mut t = Timeline::default();
        let mut p = outgoing("a".into(), "b".into(), "first".into(), String::new());
        t.merge(p.clone());
        assert!(p.sending());
        assert_eq!(p.key(), p.pending);
        let mut failure = p.clone();
        failure.failed = true;
        p.id = "c".into();
        p.time = 1;
        let old = p.clone();
        p.revision = 2;
        p.body = "edited".into();
        t.merge(p.clone());
        t.merge(old.clone());
        t.merge(failure);
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.rows[0].body, "edited");
        t.delete(&p);
        t.merge(old);
        assert!(t.rows.is_empty());
    }
    #[test]
    fn page_during_live_traffic() {
        let post = |i: i64| Post::parse(&json!({"id":i.to_string(),"create_at":i}));
        let mut t = Timeline::default();
        t.seed(&[post(1), post(2)]);
        t.merge(post(2));
        t.discard_snapshot();
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.rows[0].time, 2);
        t.latest();
        for i in 100..600 {
            t.merge(post(i));
        }
        assert!(t.can_prepend());
        t.prepend("wrong", vec![post(99)]);
        assert_eq!(t.rows[0].time, 100);
        t.prepend("100", (0..100).map(post).collect());
        assert!(t.detached());
        t.merge(post(601));
        assert_eq!(t.rows.len(), 500);
        assert_eq!(t.rows[0].time, 0);
        t.prepend("0", vec![]);
        assert!(!t.can_prepend());
        t.latest();
        t.merge(post(601));
        assert_eq!(t.rows[0].time, 601);
    }

    #[test]
    fn bounded_history_preserves_pending() {
        let mut t = Timeline::default();
        t.merge(outgoing(
            "a".into(),
            "b".into(),
            "pending".into(),
            String::new(),
        ));
        for i in 1..510 {
            t.merge(Post::parse(&json!({"id":i.to_string(),"create_at":i})));
        }
        assert_eq!(t.rows.len(), 500);
        assert!(t.rows.last().is_some_and(Post::sending));
    }

    fn restart(
        session: &Session,
        id: &str,
        channel: &str,
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (cmd, events) = connect(Some(Login {
            server: session.base.clone(),
            user: String::new(),
            code: String::new(),
            secret: session.token.clone(),
        }));
        let Event::SignedIn(me, mut state, Some(save)) = events.recv_blocking()? else {
            return Err("secure login failed".into());
        };
        assert_eq!(me, id);
        state.edit(channel, "recovered".into());
        save.send_blocking(*state)?;
        drop(save);
        cmd.send_blocking(Command::Author(id.to_owned()))?;
        loop {
            match events.recv_blocking()? {
                Event::Author(author) => {
                    assert_eq!(author.id, id);
                    break;
                }
                Event::Notice(e) => return Err(e.into()),
                _ => {}
            }
        }
        drop(cmd);
        drop(events);
        let store = storage::Store::open(&session.base, id)?;
        for _ in 0..100 {
            if store.load()?.drafts.contains_key(channel) {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(
            saved_sessions()
                .iter()
                .all(|l| l.code.is_empty() && l.user.is_empty())
        );
        let (cmd, events) = connect(
            saved_sessions()
                .into_iter()
                .find(|l| l.server == session.base),
        );
        let Event::SignedIn(me, state, Some(_)) = events.recv_blocking()? else {
            return Err("restore failed".into());
        };
        assert_eq!(me, id);
        assert_eq!(state.drafts[channel], "recovered");
        cmd.send_blocking(Command::Logout)?;
        for _ in 0..100 {
            if saved_sessions().is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!saved_sessions().iter().any(|l| l.server == session.base));
        let (_, events) = connect(None);
        assert!(matches!(events.recv_blocking()?, Event::Rejected(_)));
        Ok(())
    }

    fn token_login(base: &str, s: &Session, id: &str) -> Result<()> {
        assert!(
            authenticate(Some(Login {
                server: base.into(),
                user: String::new(),
                code: String::new(),
                secret: "invalid".into()
            }))
            .is_err()
        );
        let (_, restored) = authenticate(Some(Login {
            server: base.into(),
            user: String::new(),
            code: String::new(),
            secret: s.token.clone(),
        }))?;
        assert_eq!(restored, id);
        Ok(())
    }
    #[test]
    #[ignore = "Creates synthetic user and team on disposable local server"]
    fn local_conversation() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let base = "http://127.0.0.1:18065";
        let name = format!("test{}", Uuid::new_v4().simple());
        let password = Uuid::new_v4().to_string() + "Aa!";
        let http = Client::new();
        response(http.post(format!("{base}/api/v4/users")).json(
            &json!({"username":name,"email":format!("{name}@example.invalid"),"password":password}),
        ))?;
        let rejected = authenticate(Some(Login {
            server: base.into(),
            user: name.clone(),
            code: String::new(),
            secret: "invalid".into(),
        }));
        assert_eq!(rejected.err(), Some("Sign in failed. Check credentials."));
        let (s, id) = authenticate(Some(Login {
            server: base.into(),
            user: name.clone(),
            code: String::new(),
            secret: password,
        }))?;
        token_login(base, &s, &id)?;
        let team = response(
            http.post(format!("{base}/api/v4/teams"))
                .bearer_auth(&s.token)
                .json(&json!({"name":name,"display_name":"Example","type":"O"})),
        )?;
        let Event::Teams(teams) = s.execute(Command::Teams)? else {
            return Err("teams".into());
        };
        assert!(teams.iter().any(|t| t.id == team["id"]));
        let Event::Channels(_, channels, _) = s.execute(Command::Channels(field(&team, "id")))?
        else {
            return Err("channels".into());
        };
        let channel = channels.first().ok_or("empty team")?.id.clone();
        directory::tests::exercise(&s, &field(&team, "id"), &name)?;
        let direct = response(
            http.post(format!("{base}/api/v4/channels/direct"))
                .bearer_auth(&s.token)
                .json(&json!([id, id])),
        )?;
        let Event::Channels(_, with_direct, _) =
            s.execute(Command::Channels(field(&team, "id")))?
        else {
            return Err("channels".into());
        };
        assert!(
            with_direct
                .iter()
                .any(|r| r.id == direct["id"] && r.name == format!("@{name}"))
        );
        if std::env::var("MURMUR_TEST_KEYRING").as_deref() == Ok("isolated") {
            accounts::tests::account_isolation()?;
            restart(&s, &id, &channel)?;
        }
        let (tx, rx) = async_channel::unbounded();
        let live = std::sync::Arc::new(s);
        let socket = live.clone();
        thread::spawn(move || {
            let _ = socket.listen(&tx, "other", || {});
        });
        assert!(matches!(next(&rx)?, Event::Connected));
        let mut t = Timeline::default();
        let p = outgoing(channel.clone(), id, "hello".into(), String::new());
        t.merge(p.clone());
        let Event::Posts(_, sent) = live.execute(Command::Send(p))? else {
            return Err("send".into());
        };
        assert!(matches!(next(&rx)?,Event::Activity(c) if c==channel));
        let Event::Posts(_, events) = next(&rx)? else {
            return Err("event".into());
        };
        let Event::Recent(_, history) = live.execute(Command::History(channel))? else {
            return Err("history".into());
        };
        for post in events.into_iter().chain(sent).chain(history) {
            t.merge(post);
        }
        assert_eq!(t.rows.iter().filter(|p| p.body == "hello").count(), 1);
        let post = t
            .rows
            .iter()
            .find(|p| p.body == "hello")
            .ok_or("missing post")?;
        post_actions(&live, post, &field(&team, "id"))?;
        searches::tests::exercise(&live, &field(&team, "id"))?;
        files::tests::round_trip(&live, &post.channel)?;
        assert!(t.rows.iter().all(|p| !p.id.is_empty()));
        Ok(())
    }
    fn next(rx: &async_channel::Receiver<Event>) -> Result<Event> {
        for _ in 0..200 {
            if let Ok(e) = rx.try_recv() {
                return Ok(e);
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err("websocket timeout")
    }
    fn post_actions(session: &Session, p: &Post, team: &str) -> Result<()> {
        let act = |a| session.execute(Command::Action(p.clone(), a));
        let query = |q| match session.execute(Command::Collection(q))? {
            Event::Collection(_, rows) => Ok(rows),
            _ => Err("unexpected collection"),
        };
        let channel = p.channel.clone();
        let Event::Earlier(_, _, previous) =
            session.execute(Command::Before(channel.clone(), p.id.clone()))?
        else {
            return Err("before");
        };
        assert!(previous.iter().all(|row| row.id != p.id));
        assert!(
            query(Collection::Thread(p.id.clone()))?
                .iter()
                .any(|row| row.id == p.id)
        );
        let _ = query(Collection::Search(team.into(), "hello".into()))?;
        assert!(matches!(act(Action::Pin(true))?,Event::Changed(p,_) if p.pinned));
        assert!(
            query(Collection::Pinned(channel))?
                .iter()
                .any(|row| row.id == p.id)
        );
        act(Action::Pin(false))?;
        act(Action::Save(true))?;
        assert!(query(Collection::Saved)?.iter().any(|row| row.id == p.id));
        act(Action::Save(false))?;
        act(Action::React("+1".into(), true))?;
        act(Action::React("+1".into(), false))?;
        assert!(
            matches!(act(Action::Edit("Changed".into()))?,Event::Edited(row) if row.body=="Changed")
        );
        assert!(matches!(act(Action::Delete)?, Event::Deleted(_)));
        Ok(())
    }
}

#[cfg(target_os = "android")]
pub use storage::set_data_path;
