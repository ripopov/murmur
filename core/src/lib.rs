//! Account-local Mattermost transport and conversation state.
pub mod activity;
pub mod alerts;
pub mod appearance;
pub mod archive;
mod attention;
pub mod auth;
pub mod bookmarks;
pub mod burn;
pub mod dialog;
pub mod drafts;
pub mod groups;
pub mod integration;
pub mod links;
pub mod markup;
mod reactions;
pub mod scheduled;
pub mod signals;
pub mod spelling;
pub use attention::{Acknowledgements, Ephemeral, Level, Priority, Receipt, When};
pub use reactions::Ranking;
mod completion;
pub mod custom;
pub mod emoji;
pub mod fallback;
pub use completion::{
    CommandReply, Invocation, Kind, Origin, Query, Suggestion, Token, references,
};
mod capabilities;
pub use capabilities::{Capabilities, ClientUpdate, Feature};
pub mod search;
mod searches;
pub mod security;
pub mod selection;
pub use searches::{Preferences, SavedSearch, SearchWrite, Searches};
mod delivery;
mod files;
#[cfg(test)]
mod fixture;
pub mod media;
pub mod transfer;
pub use delivery::Delivery;
pub mod voice;
pub use files::{Attachment, DOCUMENT_LIMIT, Preview, Selection};
pub mod direct;
mod directory;
pub mod discover;
pub mod downloads;
mod sidebar;
pub use sidebar::{Category, Organize, Section, Sort};
mod live;
pub use live::{Backoff, Connection};
mod tls;
mod transport;
pub use directory::{Directory, Membership, Memberships};
pub use transport::Cookies;
use transport::RequestBuilder;
mod accounts;
pub use accounts::{Account, Accounts, saved_sessions};
mod people;
mod permalink;
mod posts;
pub use permalink::Embed;
pub mod forward;
pub mod quote;
mod revise;
pub use quote::Quote;
pub use revise::{Revision, RevisionResult, reaction_expression};
mod threads;
pub use threads::{Thread, ThreadAction, Threads};
mod read;
pub use read::{Mark, Reading};
mod status;
pub use people::{Batch, Details, Participants, People, Picture, Profile, Profiles, Role};
pub use status::{ProfileChange, Status};
mod storage;
use async_channel::Sender;
pub use posts::Action;
pub mod collections;
pub mod file_search;
pub mod manage;
pub mod mentions;
pub mod navigation;
pub mod teams;
pub mod workspaces;
pub use collections::Collection;
use reqwest::Url;
use serde_json::{Value, json};
use std::{thread, time::Duration};
pub use storage::{ComposerOptions, Drain, Workspace, Writer};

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
    pub slug: String,
    pub id: String,
    pub name: String,
}
fn positive(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| *n > 0)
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
                slug: field(v, "name"),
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
    #[serde(default)]
    pub quote: Option<Box<Quote>>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub acknowledgements: Acknowledgements,
    // Private snapshots are valid only for the current authenticated response.
    #[serde(skip)]
    pub embeds: Vec<Embed>,
    #[serde(default)]
    pub original: Option<Box<forward::Original>>,
    #[serde(skip)]
    pub burn: Option<Box<burn::Stamp>>,
    // Integration callbacks may include an opaque action cookie. They are
    // valid for one authenticated response and must not enter the disk cache.
    #[serde(skip)]
    pub presentation: Option<std::sync::Arc<integration::Presentation>>,
    #[serde(default)]
    pub withheld_files: u64,
    pub body: String,
    pub root: String,
    pub time: i64,
    #[serde(default)]
    pub replies: u64,
    #[serde(default)]
    pub last_reply: i64,
    #[serde(default)]
    pub edited: i64,
    #[serde(default)]
    pub kind: String,
    pending: String,
    #[serde(default)]
    source: delivery::Source,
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
        if v["delete_at"].as_i64().is_some_and(|t| t > 0) {
            Self::plain(v).deletion(false)
        } else if burn::protected(v) {
            Self::placeholder(v)
        } else {
            Self::plain(v)
        }
    }
    fn plain(v: &Value) -> Self {
        let (quote, body) = Quote::split(v);
        Self {
            burn: None,
            presentation: integration::Presentation::parse(v),
            withheld_files: v["metadata"]["redacted_file_count"]
                .as_u64()
                .unwrap_or_default(),
            priority: Priority::parse(&v["metadata"]["priority"]),
            acknowledgements: Self::acknowledgements(v),
            embeds: Embed::read(v),
            original: forward::Original::parse(&v["props"]),
            id: field(v, "id"),
            channel: field(v, "channel_id"),
            author: field(v, "user_id"),
            body,
            quote,
            root: field(v, "root_id"),
            time: v["create_at"].as_i64().unwrap_or_default(),
            replies: v["reply_count"].as_u64().unwrap_or_default(),
            last_reply: v["last_reply_at"].as_i64().unwrap_or_default(),
            edited: v["edit_at"].as_i64().unwrap_or_default(),
            kind: field(v, "type"),
            pending: field(v, "pending_post_id"),
            source: delivery::Source::parse(v),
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

mod timeline;
pub use timeline::{Direction, HistoryQuery, Page, Timeline};

pub enum Command {
    Poll(fallback::Request),
    Answer(security::Answer),
    AlertSettings(u64, Box<alerts::Edit>),
    AlertContext(u64, Box<alerts::Incoming>),
    CheckSession,
    Disconnect,
    Manage(u64, manage::Scope, manage::Request),
    Discover(Box<discover::Request>),
    MemberCount(String),
    Participants(u64, String),
    Overview(u64, activity::Request),
    Bookmarks(String, bookmarks::Request, transfer::Control),
    Burn(burn::Request, transfer::Control),
    Interact(integration::Press),
    Dialog(transfer::Id, Box<dialog::Request>),
    HidePreview(String, String),
    Choices(transfer::Id, String, integration::Lookup, String),
    Schedule(String, u64, scheduled::Request),
    Drafts(drafts::Request),
    DraftPreference(bool),
    Remind(u64, String, i64),
    Acknowledge(String, bool),
    Forward(u64, forward::Request),
    Locate(u64, String),
    Revise(u64, Revision),
    RemoveSelected(transfer::Id, selection::Removal),
    Custom(custom::Request),
    Complete(Query),
    SearchHints(transfer::Id, search::Lookup),
    Mentions(references::Request),
    Groups(transfer::Id, Box<groups::Request>),
    Security(transfer::Id, Box<security::Request>),
    Invoke(Invocation),
    ReactTo(Box<Post>, Invocation),
    Preferences,
    RefreshTheme(Option<uuid::Uuid>),
    RefreshConfig,
    SaveTheme(Box<appearance::server::Change>),
    WriteSearch(SearchWrite),
    PrepareVoice(transfer::Id, voice::Recording),
    PrepareAttachments(String, Selection),
    Downloads(downloads::Request, transfer::Control),
    Playback(String, transfer::Control),
    Preview(String),
    Document(String, transfer::Control),
    Image(media::Job),
    Inline(media::inline::Load),
    Unread(String),
    Mark(Mark),
    Directory(String, Directory),
    Visibility(direct::Write),
    DirectLimit(usize),
    Organize(String, Organize),
    Enroll(u64, teams::Request),
    Teams(u64),
    TeamIcon(teams::icon::Stamp),

    Collection(collections::Load),
    Destinations(u64),
    Threads(String, ThreadAction),
    Parent(String),
    Action(Post, Action),
    Channels(u64, String),
    History(HistoryQuery),
    Archived(Box<archive::Query>),
    Send(Post, transfer::Control),
    Profiles(Batch),
    Picture(Picture),
    ChangeProfile(u64, ProfileChange),
    RecentStatuses(u64),
    Logout,
}
pub enum Event {
    Polled(fallback::Reply),
    Required(security::Requirement),
    AnswerRejected(&'static str),
    AlertSettings(u64, Result<()>),
    AlertContext(u64, Option<Box<alerts::Resolved>>),
    Expired(Account),
    Transfer(transfer::Update),
    Downloads(transfer::Id, Result<Box<downloads::Reply>>),
    Managed(u64, manage::Scope, Result<manage::Reply>),
    Socket(Option<signals::Output>),
    Typing(signals::Writer),
    Discovered(Box<discover::Reply>),
    MemberCount(String, Result<u64>),
    Participants(u64, String, Result<Participants>),
    LiveEdit(Post),
    Overview(u64, activity::Response),
    Schedule(String, u64, Result<scheduled::Reply>),
    Bookmarks(String, transfer::Id, Result<bookmarks::Reply>),
    BookmarksChanged(String),
    Burn(transfer::Id, Result<burn::Reply>),
    BurnChanged(burn::Change),
    Interacted(transfer::Id, Result<CommandReply>),
    OpenDialog(dialog::Open),
    Dialog(transfer::Id, Result<dialog::Reply>),
    Choices(transfer::Id, Result<Vec<Item>>),
    ScheduleChanged,
    Drafts(Result<drafts::Reply>),
    DraftsChanged,
    DraftPreference(Result<bool>),
    Private(Ephemeral),
    Reminded(u64, Result<()>),
    Acknowledged(Receipt),
    Forward(u64, forward::Reply),
    Located(u64, Result<Box<Post>>),
    Custom(custom::Reply),
    Suggestions(u64, Vec<Suggestion>),
    SearchHints(transfer::Id, Result<Vec<search::Choice>>),
    MentionScope(transfer::Id, Box<references::Roster>),
    GroupsChanged,
    Security(transfer::Id, Result<Box<security::Reply>>),
    Groups(transfer::Id, Result<Box<groups::Reply>>),
    Executed(Invocation, Result<CommandReply>),
    Preferences(Preferences),
    ConfigChanged,
    ClientConfig(Result<ClientUpdate>),
    ThemeSnapshot(Option<uuid::Uuid>, Result<appearance::server::Snapshot>),
    ThemeSaved(uuid::Uuid, Result<appearance::server::Themes>),
    Visibility(direct::Write, Result<()>),
    PreferencesChanged,
    SearchWritten(SearchWrite),
    Voice(transfer::Id, Result<Attachment>),
    Prepared(String, usize, Result<Vec<Attachment>>),
    Playback(transfer::Id, Result<std::fs::File>),
    Preview(String, Preview),
    Document(transfer::Id, Result<Vec<u8>>),
    Image(media::Job, Result<media::Raster>),
    Inline(media::inline::Load, Result<media::Raster>),
    Counts(String, u64, u64),
    Marked(Mark, Result<i64>),
    UnreadFrom(String, i64),
    Member(String, bool, Option<i64>, alerts::Override),
    Activity(Box<alerts::Incoming>),
    SignedOut,
    Disconnected(Box<Login>),
    SignedIn(String, Box<Workspace>, Option<Writer>, Capabilities),
    Access(manage::Change),
    Enrolled(u64, Result<teams::Reply>),
    Teams(u64, Vec<Item>, Vec<teams::icon::Stamp>),
    TeamIcon(teams::icon::Stamp, Result<media::Raster>),
    Collection(collections::Load, Result<collections::Batch>),
    Destinations(u64, Result<Vec<forward::Destination>>),
    Threads(String, Threads),
    Parent(Post),
    ThreadState(String, String, Option<Box<Thread>>),
    Followed(String, String, bool),
    ThreadsChanged(String),
    Revised(u64, Result<RevisionResult>),
    SelectionRemoved(transfer::Id, Result<Post>),
    Changed(Post, &'static str),
    Saved(String, bool),
    Channels(u64, String, Vec<Item>, Memberships, Vec<Category>),
    Categories(String, Vec<Category>),
    CategoriesChanged(String),
    Found(String, Directory, Vec<Item>),
    Updated(String, Directory),
    Opened(String, String),
    Posts(String, Vec<Post>),
    History(HistoryQuery, Result<Page>),
    Archived(Box<archive::Reply>),
    Deleted(Post),
    Profiles(Profiles),
    Picture(Picture, Option<Preview>),
    Presence(String, String),
    ProfileChanged(String),
    ProfileSaved(u64),
    Availability(u64, String),
    RecentStatuses(u64, Vec<Status>),
    Notice(&'static str),
    Rejected(auth::Failure),
    Network(Connection),
    Reconnecting(Duration, &'static str),
    Connected,
    Reconnected(bool),
    Reaction(String, String, String, bool),
}

struct Session {
    binding: accounts::Binding,
    username: accounts::Label,
    managed: bool,
    immediate: std::sync::Mutex<std::collections::HashSet<String>>,
    me: String,
    base: String,
    token: String,
    http: transport::Transport,
    config: Capabilities,
}
fn response(request: RequestBuilder) -> Result<Value> {
    decode_response(request.send().map_err(|_| "Cannot reach server")?)
}
fn decode_response(r: reqwest::blocking::Response) -> Result<Value> {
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
        self.request(reqwest::Method::GET, path)
    }
    fn unread_counts(&self, channel: String) -> Result<Event> {
        let v = response(self.get(&format!("users/me/channels/{channel}/unread")))?;
        Ok(Event::Counts(
            channel,
            self.counter(&v, "msg_count"),
            self.counter(&v, "mention_count"),
        ))
    }
    fn parent(&self, root: &str) -> Result<Event> {
        let v = response(self.get(&format!(
            "posts/{root}/thread?perPage=1&collapsedThreads=true"
        )))?;
        Ok(Event::Parent(Post::parse(&v["posts"][root])))
    }
    fn teams(&self, revision: u64) -> Result<Event> {
        let list = response(self.get("users/me/teams"))?;
        list.as_array().ok_or("Malformed team list")?;
        Ok(Event::Teams(
            revision,
            items(&list),
            teams::icon::versions(&list),
        ))
    }
    fn invocation_event(&self, job: Invocation, post: Option<&Post>) -> Event {
        let reply = post.map_or_else(|| self.invoke(&job), |p| self.react_to(p, &job));
        Event::Executed(job, reply)
    }
    fn execute(&self, cmd: Command) -> Result<Event> {
        Ok(match cmd {
            Command::Poll(request) => Event::Polled(request.execute(self)),
            Command::AlertSettings(t, edit) => Event::AlertSettings(t, self.edit_alerts(&edit)),
            Command::AlertContext(revision, post) => {
                Event::AlertContext(revision, self.alert_context(post).ok().map(Box::new))
            }
            Command::Enroll(ticket, request) => Event::Enrolled(ticket, self.enroll(&request)),
            Command::Manage(ticket, scope, req) => self.managed_event(ticket, scope, &req),
            Command::Security(id, job) => Event::Security(id, job.execute(self).map(Box::new)),
            Command::Groups(id, req) => Event::Groups(id, req.execute(self).map(Box::new)),
            Command::Participants(revision, id) => self.roster_event(revision, id),
            Command::Discover(req) => req.execute(self),
            Command::MemberCount(id) => self.count_event(id),
            Command::Overview(id, request) => Event::Overview(id, self.activity(&request)),
            Command::Choices(ticket, team, source, query) => {
                Event::Choices(ticket, self.integration_choices(team, source, query))
            }
            Command::Dialog(ticket, job) => Event::Dialog(ticket, self.dialog_request(*job)),
            Command::HidePreview(id, target) => return self.remove_preview(&id, &target),
            Command::Interact(p) => Event::Interacted(p.ticket(), self.interact(&p)),
            Command::Burn(request, control) => {
                Event::Burn(control.id(), self.burn(request, &control))
            }
            Command::Bookmarks(channel, request, control) => {
                let result = self.bookmarks(&channel, request, &control);
                Event::Bookmarks(channel, control.id(), result)
            }
            Command::Schedule(team, id, request) => self.schedule(team, id, request),
            Command::Drafts(q) => self.drafts(&q),
            Command::DraftPreference(enabled) => {
                Event::DraftPreference(self.draft_preference(enabled))
            }
            Command::Remind(ticket, id, at) => Event::Reminded(ticket, self.remind(&id, at)),
            Command::Acknowledge(id, add) => return self.acknowledge(id, add),
            Command::Forward(ticket, request) => Event::Forward(ticket, self.forward(request)),
            Command::Locate(ticket, id) => Event::Located(ticket, self.locate(&id)),
            Command::RemoveSelected(ticket, item) => {
                Event::SelectionRemoved(ticket, item.execute(self))
            }
            Command::Revise(ticket, edit) => Event::Revised(ticket, self.revise(&edit)),
            Command::Custom(job) => Event::Custom(self.custom(job)),
            Command::Mentions(job) => job.execute(self),
            Command::SearchHints(id, lookup) => Event::SearchHints(id, lookup.find(self)),
            Command::Complete(q) => {
                Event::Suggestions(q.serial, self.complete(&q).unwrap_or_default())
            }
            Command::ReactTo(post, job) => self.invocation_event(job, Some(&post)),
            Command::Invoke(job) => self.invocation_event(job, None),
            Command::DirectLimit(limit) => return self.direct_limit(limit),
            Command::Visibility(request) => self.direct_visibility(request),
            Command::Preferences => return self.preferences(),
            Command::RefreshConfig => Event::ClientConfig(self.refresh_config()),
            Command::RefreshTheme(id) => Event::ThemeSnapshot(id, self.theme_snapshot()),
            Command::SaveTheme(change) => Event::ThemeSaved(change.id, change.apply(self)),
            Command::WriteSearch(row) => return self.write_search(row),
            Command::Organize(team, action) => return self.organize(team, &action),
            Command::Directory(team, action) => return self.directory(team, action),
            Command::Mark(mark) => {
                let response = self.mark(&mark);
                Event::Marked(mark, response)
            }
            Command::Unread(channel) => return self.unread_counts(channel),
            Command::Teams(revision) => return self.teams(revision),
            Command::Channels(revision, team) => return self.channels(revision, team),
            Command::Parent(root) => return self.parent(&root),
            Command::Threads(team, action) => return self.threads(team, action),
            Command::Destinations(ticket) => Event::Destinations(ticket, self.destinations()),
            Command::Collection(q) => {
                let page = self.collection(&q);
                Event::Collection(q, page)
            }
            Command::Action(post, action) => return self.action(post, action),
            Command::Archived(query) => Event::Archived(query.execute(self)),
            Command::History(query) => self.history_event(query),
            Command::Profiles(batch) => self.profiles(batch),
            Command::Picture(picture) => {
                let view = self.picture(&picture);
                Event::Picture(picture, view)
            }
            Command::ChangeProfile(epoch, change) => return self.change_profile(epoch, change),
            Command::RecentStatuses(epoch) => return self.recent_statuses(epoch),
            Command::PrepareVoice(id, clip) => Event::Voice(id, self.prepare_voice(clip)),
            Command::PrepareAttachments(slot, items) => {
                Event::Prepared(slot, items.count(), self.prepare_selection(items))
            }
            Command::Downloads(job, control) => self.downloads_event(job, &control),
            Command::Playback(id, control) => {
                Event::Playback(control.id(), self.playback(&id, &control))
            }
            Command::Preview(id) => return self.preview(id),
            Command::Document(id, control) => self.document_event(&id, &control),
            Command::TeamIcon(stamp) => self.team_icon_event(stamp),
            Command::Image(job) => self.image_event(job),
            Command::Inline(job) => self.inline_event(job),
            Command::Send(p, control) => self.send_event(p, &control),
            Command::Answer(_) | Command::Logout | Command::Disconnect | Command::CheckSession => {
                return Err("Unexpected account command");
            }
        })
    }
}

#[derive(Clone, Default)]
pub struct Login {
    pub expected: Option<Account>,
    /// Token issued for this client by browser / guest authentication.
    /// User-entered personal tokens are never revoked on logout.
    pub managed: bool,
    pub server: String,
    pub user: String,
    pub secret: String,
    #[doc(hidden)]
    pub cookies: Option<Box<Cookies>>,
    pub code: String,
}
pub const MFA_REQUIRED: &str = auth::MFA;
impl Login {
    const fn fresh(&self) -> bool {
        !self.user.is_empty() || (self.managed && self.cookies.is_some())
    }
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
fn authenticate(input: Option<Login>) -> auth::Attempt<(Session, String)> {
    let login = if let Some(l) = input {
        l
    } else {
        saved_sessions().into_iter().next().ok_or("")?
    };
    let base = auth::address(&login.server)?;
    if login
        .expected
        .as_ref()
        .is_some_and(|expected| expected.server != base)
    {
        return Err(accounts::WRONG_USER.into());
    }
    let fresh = login.fresh();
    let binding = accounts::Binding::new(&login);
    let (token, cookies, password_user) = if login.user.is_empty() {
        if login.secret.trim().is_empty() {
            return Err("Enter an access token.".into());
        }
        (
            login.secret.trim().to_owned(),
            login.cookies.map_or_else(Cookies::default, |jar| *jar),
            None,
        )
    } else {
        let (token, jar, id) = auth::sign_in(&auth::client()?, &base, &login)?;
        (token, jar, Some(id))
    };
    let http = transport::Transport::new(&base, &token, cookies)?;
    let mut session = Session {
        binding,
        username: accounts::Label::default(),
        managed: login.managed || !login.user.is_empty(),
        immediate: std::sync::Mutex::default(),
        base,
        token,
        http,
        me: String::new(),
        config: crate::Capabilities::default(),
    };
    let (user, username) = auth::who(
        session
            .get("users/me")
            .send_detailed()
            .map_err(|e| e.context(auth::INTERRUPTED))?,
        &[&session.token, &login.secret, login.code.trim()],
    )
    .map_err(|e| {
        if e.summary == auth::EXPIRED && login.expected.is_none() && !session.managed {
            e.context("The server rejected this access token.")
        } else {
            e
        }
    })?;
    if password_user.is_some_and(|id| id != user) {
        return Err("The session belongs to a different user than the sign-in response.".into());
    }
    session.me = user;
    session.username = username.as_str().into();
    if login
        .expected
        .as_ref()
        .is_some_and(|expected| !expected.matches(&session.base, &session.me))
    {
        if fresh {
            session.end_login();
        }
        return Err(accounts::WRONG_USER.into());
    }
    session.config = session.configure();
    let id = session.me.clone();
    Ok((session, id))
}

impl Session {
    fn admit_account(
        &self,
        tx: &Sender<Event>,
        rx: &async_channel::Receiver<Command>,
    ) -> Result<std::sync::Arc<accounts::Claim>> {
        let claim = self.claim()?;
        self.check_registration()?;
        if let Err(message) = security::admit(self, tx, rx) {
            if message == security::DECLINED && !self.binding.changing() {
                let _ = self.forget();
            }
            return Err(message);
        }
        Ok(claim)
    }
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
        let fresh = login.as_ref().is_some_and(Login::fresh);
        let (session, id) = match authenticate(login) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = tx.send_blocking(Event::Rejected(e));
                return;
            }
        };
        if rx.is_closed() {
            if fresh {
                session.end_login();
            }
            return;
        }
        let claim = match session.admit_account(&tx, &rx) {
            Ok(claim) => claim,
            Err(e) => {
                if fresh || e == security::DECLINED {
                    session.end_login();
                }
                let _ = tx.send_blocking(Event::Rejected(e.into()));
                return;
            }
        };
        let storage = storage::Store::open(session.home(), &id)
            .and_then(|mut store| store.load().map(|state| (store, state)));
        if rx.is_closed() {
            if fresh {
                session.end_login();
            }
            return;
        }
        if session.binding.changing() {
            let committed = storage
                .as_ref()
                .map_err(|e| *e)
                .and_then(|_| session.remember());
            if let Err(message) = committed {
                if fresh {
                    session.end_login();
                }
                let _ = tx.send_blocking(Event::Rejected(message.into()));
                return;
            }
        }
        let mut warning = None;
        let (mut state, saver) = match storage {
            Ok((mut store, state)) => {
                store.enable_media_cache(&session.http);
                let notices = tx.clone();
                let owner = claim.clone();
                let save = Writer::new(move |next: &Workspace| {
                    let _claim = &owner;
                    if let Err(e) = store.save(next) {
                        let _ = notices.send_blocking(Event::Notice(e));
                    }
                });
                (state, Some(save))
            }
            Err(e) => {
                warning = Some(e);
                (Workspace::default(), None)
            }
        };
        if state.save_dir.as_ref().is_none_or(|dir| !dir.is_dir()) {
            state.save_dir = dirs::download_dir()
                .filter(|dir| dir.is_dir())
                .or_else(dirs::home_dir);
        }
        if tx
            .send_blocking(Event::SignedIn(
                id.clone(),
                Box::new(state),
                saver,
                session.config.clone(),
            ))
            .is_err()
        {
            return;
        }
        if let Some(e) = warning {
            let _ = tx.send_blocking(Event::Notice(e));
        }
        let persisted = session.binding.changing() || session.remember().is_ok();
        if !persisted {
            let _ = tx.send_blocking(Event::Notice(
                "Credential storage unavailable. This session is temporary.",
            ));
        }
        let session = std::sync::Arc::new(session);
        socket_worker(session.clone(), tx.clone(), id, notify);
        command_worker(&session, &tx, &rx, persisted);
        session.http.shutdown();
        drop(claim);
    });
    (commands, events)
}

fn socket_worker(ws: std::sync::Arc<Session>, updates: Sender<Event>, id: String, notify: fn()) {
    thread::spawn(move || {
        let mut stream = live::Stream::default();
        let link = ws.http.connection();
        if updates.send_blocking(Event::Network(link.clone())).is_err() {
            return;
        }
        while !updates.is_closed() && !link.closed() {
            let failure = stream.listen(&ws, &updates, &id, notify).err();
            if updates.is_closed() || link.closed() {
                break;
            }
            ws.http.socket_id("");
            let _ = updates.send_blocking(Event::Socket(None));
            if failure == Some(auth::EXPIRED)
                || ((ws.http.must_verify() || failure == Some("Authentication failed"))
                    && ws.invalidated())
            {
                let _ = updates.send_blocking(Event::Expired(ws.identity()));
                break;
            }
            let delay = link.schedule();
            if updates
                .send_blocking(Event::Reconnecting(
                    delay,
                    failure.unwrap_or("Live connection closed."),
                ))
                .is_err()
            {
                break;
            }
            match link.wait(delay, || ws.invalidated()) {
                live::Retry::Expired => {
                    let _ = updates.send_blocking(Event::Expired(ws.identity()));
                    break;
                }
                live::Retry::Closed => break,
                live::Retry::Immediate => {
                    let _ = ws.http.restart();
                }
                live::Retry::Scheduled => {}
            }
        }
    });
}

fn command_worker(
    session: &std::sync::Arc<Session>,
    tx: &Sender<Event>,
    rx: &async_channel::Receiver<Command>,
    persisted: bool,
) {
    let background = side_worker(session.clone(), tx.clone());
    let intake = side_worker(session.clone(), tx.clone());
    let art = side_worker(session.clone(), tx.clone());
    let images = side_worker(session.clone(), tx.clone());
    let complete = side_worker(session.clone(), tx.clone());
    // Sequential sends preserve posting order. Transfers must not block
    // history, read markers, profile fetches or draft synchronization.
    let sending = side_worker(session.clone(), tx.clone());
    let downloads = side_worker(session.clone(), tx.clone());
    while let Ok(mut cmd) = rx.recv_blocking() {
        let worker = match &mut cmd {
            Command::Send(_, control) | Command::Burn(burn::Request::Send(_), control) => {
                control.observe(tx);
                Some(&sending)
            }
            Command::Bookmarks(_, _, control)
            | Command::Playback(_, control)
            | Command::Downloads(_, control) => {
                control.observe(tx);
                Some(&downloads)
            }
            Command::Dialog(_, job) if job.uploading() => Some(&downloads),
            Command::PrepareVoice(..) | Command::PrepareAttachments(..) => Some(&intake),
            Command::Image(job) if job.preview_bounds.is_some() => Some(&art),
            Command::Image(_) | Command::Preview(_) | Command::Document(..) => Some(&images),
            Command::Custom(_) | Command::Inline(_) | Command::TeamIcon(_) => Some(&art),
            Command::Complete(_) | Command::Choices(..) | Command::SearchHints(..) => {
                Some(&complete)
            }
            Command::Burn(_, _)
            | Command::HidePreview(..)
            | Command::Dialog(..)
            | Command::Interact(_)
            | Command::AlertContext(..)
            | Command::Profiles(_)
            | Command::Picture(_)
            | Command::Poll(_)
            | Command::Overview(..)
            | Command::Security(..)
            | Command::Groups(..)
            | Command::Mentions(_)
            | Command::Archived(_)
            | Command::Discover(_)
            | Command::Participants(..)
            | Command::MemberCount(_) => Some(&background),
            _ => None,
        };
        if let Some(worker) = worker {
            if worker.send_blocking(cmd).is_err() {
                break;
            }
            continue;
        }
        if matches!(cmd, Command::CheckSession) {
            if session.invalidated() {
                let _ = tx.send_blocking(Event::Expired(session.identity()));
                break;
            }
            continue;
        }
        if matches!(cmd, Command::Disconnect) {
            match session.pause(persisted) {
                Ok(login) => {
                    let _ = tx.send_blocking(Event::Disconnected(Box::new(login)));
                    tx.close();
                    break;
                }
                Err(message) => {
                    let _ = tx.send_blocking(Event::Notice(message));
                    continue;
                }
            }
        }
        if matches!(cmd, Command::Logout) {
            if persisted && session.forget().is_err() {
                let _ = tx.send_blocking(Event::Notice("Unable to clear saved credentials"));
                continue;
            }
            let _ = tx.send_blocking(Event::SignedOut);
            tx.close();
            session.end_login();
            break;
        }
        if tx
            .send_blocking(session.execute(cmd).unwrap_or_else(Event::Notice))
            .is_err()
        {
            break;
        }
    }
}
fn side_worker(session: std::sync::Arc<Session>, tx: Sender<Event>) -> Sender<Command> {
    let (queue, rx) = async_channel::unbounded();
    thread::spawn(move || {
        while let Ok(cmd) = rx.recv_blocking() {
            if tx.is_closed()
                || tx
                    .send_blocking(session.execute(cmd).unwrap_or_else(Event::Notice))
                    .is_err()
            {
                break;
            }
        }
    });
    queue
}

#[must_use]
pub fn pending_id(author: &str) -> String {
    format!("{author}:{}", Uuid::new_v4())
}
#[must_use]
pub fn outgoing(channel: String, author: String, body: String, root: String) -> Post {
    let pending = pending_id(&author);
    Post {
        channel,
        author,
        body,
        burn: None,
        presentation: None,
        withheld_files: 0,
        quote: None,
        priority: Priority::default(),
        acknowledgements: Acknowledgements::new(),
        embeds: Vec::new(),
        original: None,
        root,
        pending,
        source: delivery::Source::User,
        id: String::new(),
        revision: 0,
        time: i64::MAX,
        replies: 0,
        last_reply: 0,
        edited: 0,
        kind: String::new(),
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
            ..Login::default()
        };
        assert_eq!(login.password_request()["token"], "012345");
        login.code.clear();
        assert!(login.password_request().get("token").is_none());
        assert_eq!(
            auth::login_error(&json!({"id":"api.user.login.mfa_required.app_error"})),
            MFA_REQUIRED
        );
        assert_ne!(
            auth::login_error(&json!({"id":"invalid","message":"secret"})),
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
                secret: "private".into(),
                ..Login::default()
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
            ..Login::default()
        }));
        let Event::SignedIn(me, mut state, Some(save), _) = events.recv_blocking()? else {
            return Err("secure login failed".into());
        };
        assert_eq!(me, id);
        state.edit(channel, "recovered".into());
        save.submit(*state);
        futures_lite::future::block_on(save.drain().finish());
        drop(save);
        let mut people = People::default();
        cmd.send_blocking(people.queue([id], false).pop().ok_or("missing request")?)?;
        loop {
            match events.recv_blocking()? {
                Event::Profiles(profiles) => {
                    people.resolve(profiles)?;
                    assert!(people.get(id).is_some());
                    break;
                }
                Event::Notice(e) => return Err(e.into()),
                _ => {}
            }
        }
        cmd.send_blocking(Command::Custom(custom::Request::Page(0)))?;
        cmd.send_blocking(
            Token::at(":he", 3)
                .ok_or("invalid prefix")?
                .request(91, "", channel, ""),
        )?;
        cmd.send_blocking(Command::Teams(0))?;
        let mut received = [false; 3];
        while received.contains(&false) {
            match events.recv_blocking()? {
                Event::Custom(custom::Reply::Page(0, rows)) => {
                    rows?;
                    received[0] = true;
                }
                Event::Suggestions(91, _) => received[1] = true,
                Event::Teams(_, teams, _) => {
                    assert!(teams.iter().any(|r| !r.name.is_empty()));
                    received[2] = true;
                }
                Event::Notice(e) => return Err(e.into()),
                _ => {}
            }
        }
        drop(cmd);
        drop(events);
        let mut store = storage::Store::open(&session.base, id)?;
        assert_eq!(store.load()?.drafts[channel], "recovered");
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
        let Event::SignedIn(me, state, Some(_), _) = events.recv_blocking()? else {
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

    fn token_login(base: &str, s: &Session, id: &str) -> auth::Attempt<()> {
        assert!(
            authenticate(Some(Login {
                server: base.into(),
                user: String::new(),
                code: String::new(),
                secret: "invalid".into(),
                ..Login::default()
            }))
            .is_err()
        );
        let (_, restored) = authenticate(Some(Login {
            server: base.into(),
            user: String::new(),
            code: String::new(),
            secret: s.token.clone(),
            ..Login::default()
        }))?;
        assert_eq!(restored, id);
        Ok(())
    }
    fn local_server() -> String {
        let listen_port = std::env::var("MURMUR_TEST_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(18065);
        format!("http://127.0.0.1:{listen_port}")
    }
    fn register(base: &str, name: &str) -> auth::Attempt<(Session, String)> {
        let password = Uuid::new_v4().to_string() + "Aa!";
        let site = auth::Site::discover(base)?;
        assert!(site.password && site.signup == auth::Signup::Open);
        let created = auth::Action::Create {
            username: name.to_owned(),
            email: format!("{name}@example.invalid"),
            password: password.clone(),
            invite: String::new(),
        }
        .run(base)?;
        assert!(matches!(created,auth::Outcome::Created(user) if user==name));
        let rejected = authenticate(Some(Login {
            server: base.into(),
            user: name.to_owned(),
            code: String::new(),
            secret: "invalid".into(),
            ..Login::default()
        }));
        assert_eq!(
            rejected.err().map(|e| e.summary),
            Some("Check your sign-in details and try again.")
        );
        let (s, id) = authenticate(Some(Login {
            server: base.into(),
            user: name.to_owned(),
            code: String::new(),
            secret: password,
            ..Login::default()
        }))?;
        token_login(base, &s, &id)?;
        Ok((s, id))
    }
    #[test]
    #[ignore = "Creates synthetic user and team on disposable local server"]
    fn local_conversation() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let host = local_server();
        let base = host.as_str();
        let name = format!("test{}", Uuid::new_v4().simple());
        let (s, id) = register(base, &name)?;
        let team = response(
            s.request(reqwest::Method::POST, "teams")
                .json(&json!({"name":name,"display_name":"Example","type":"O"})),
        )?;
        let Event::Teams(_, teams, _) = s.execute(Command::Teams(0))? else {
            return Err("teams".into());
        };
        assert!(teams.iter().any(|t| t.id == team["id"]));
        let Event::Channels(_, _, channels, _, _) =
            s.execute(Command::Channels(0, field(&team, "id")))?
        else {
            return Err("channels".into());
        };
        let channel = channels.first().ok_or("empty team")?.id.clone();
        directory::tests::exercise(&s, &field(&team, "id"), &name)?;
        appearance::server::tests::exercise(&s, &field(&team, "id"))?;
        completion::tests::exercise(&s, &field(&team, "id"), &channel, &name)?;
        custom::tests::exercise(&s)?;
        let direct = response(
            s.request(reqwest::Method::POST, "channels/direct")
                .json(&json!([id, id])),
        )?;
        let Event::Channels(_, _, with_direct, _, _) =
            s.execute(Command::Channels(0, field(&team, "id")))?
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
            let _ = live::Stream::default().listen(&socket, &tx, "other", || {});
        });
        assert!(matches!(next(&rx)?, Event::Connected));
        assert!(matches!(next(&rx)?, Event::Socket(Some(_))));
        assert!(live.member_count(&channel)? > 0);
        let mut t = Timeline::default();
        let p = outgoing(channel.clone(), id, "hello".into(), String::new());
        t.merge(p.clone());
        let Event::Transfer(transfer::Update::Sent(_, sent, Ok(()))) =
            live.execute(Command::Send(p, transfer::Control::default()))?
        else {
            return Err("send".into());
        };
        assert!(matches!(next(&rx)?,Event::Activity(c) if c.channel==channel));
        let Event::Posts(_, events) = next(&rx)? else {
            return Err("event".into());
        };
        let Event::History(_, Ok(history)) =
            live.execute(t.request(&channel, Direction::Latest))?
        else {
            return Err("history".into());
        };
        for post in events.into_iter().chain([*sent]).chain(history.posts) {
            t.merge(post);
        }
        assert_eq!(t.rows.iter().filter(|p| p.body == "hello").count(), 1);
        let post = t
            .rows
            .iter()
            .find(|p| p.body == "hello")
            .ok_or("missing post")?;
        drafts::tests::exercise(&live, post, &field(&team, "id"))?;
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
        let query = |q| match session.execute(collections::Feed::default().open(q))? {
            Event::Collection(_, result) => Ok(result?.rows),
            _ => Err("unexpected collection"),
        };
        let channel = p.channel.clone();
        status::tests::exercise(session)?;
        threads::tests::exercise(session, team, p)?;
        timeline::tests::exercise(session, p)?;
        timeline::tests::missing_page(session, p)?;
        read::tests::exercise(session, p)?;
        assert!(
            query(Collection::Thread(p.id.clone()))?
                .iter()
                .any(|row| row.id == p.id)
        );
        let _ = query(Collection::Search(team.into(), "hello".into()))?;
        let _ = query(Collection::Mentions(mentions::Filters::default()))?;
        let Event::Destinations(25, Ok(destinations)) =
            session.execute(Command::Destinations(25))?
        else {
            return Err("No destinations");
        };
        assert!(destinations.iter().any(|d| d.channel() == Some(&p.channel)));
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
        attention::tests::exercise(session, p)?;
        forward::tests::exercise(session, p, team)?;
        quote::tests::exercise(session, p)?;
        revise::tests::exercise(session, p)?;
        assert!(matches!(act(Action::Delete)?, Event::Deleted(_)));
        Ok(())
    }
}

#[cfg(target_os = "android")]
pub use storage::set_data_path;
