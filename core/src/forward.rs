//! Forward a permission-gated permalink or an explicit standalone copy.
use crate::{
    Directory, Event, Feature, Item, Post, Result, Session, field, outgoing, quote::safe_id,
    response,
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Serialize, Deserialize)]
pub struct Original {
    pub id: String,
    pub author: String,
    team: String,
}
impl Original {
    pub(super) fn parse(props: &Value) -> Option<Box<Self>> {
        (props["isForwarded"] == true).then(|| {
            Box::new(Self {
                id: field(props, "originalPostId"),
                author: field(props, "originalAuthorId"),
                team: field(props, "current_team_id"),
            })
        })
    }
    pub(super) fn props(&self) -> Value {
        let mut props =
            json!({"isForwarded":true,"originalPostId":self.id,"originalAuthorId":self.author});
        if !self.team.is_empty() {
            props["current_team_id"] = json!(self.team);
        }
        props
    }
}
#[derive(Clone, PartialEq, Eq)]
pub enum Target {
    Channel(String),
    Person(String),
}

#[derive(Clone)]
pub struct Destination {
    pub target: Target,
    pub label: String,
    pub kind: String,
    pub peer: String,
    pub team: String,
    pub slug: String,
}
impl Destination {
    #[must_use]
    pub fn channel(&self) -> Option<&str> {
        match &self.target {
            Target::Channel(id) => Some(id),
            Target::Person(_) => None,
        }
    }
}

pub struct Delivery {
    pub post: Post,
    pub team: String,
    pub target: Target,
    pub comment: String,
    pub permalink: bool,
    pub pending: String,
}

pub enum Request {
    Channels,
    People(String),
    Deliver(Box<Delivery>),
}
pub enum Reply {
    Channels(Result<Vec<Destination>>),
    People(String, Result<Vec<Item>>),
    Posted(Result<Box<Post>>),
}

#[must_use]
pub fn allowed(kind: &str, source: &str, target: &Target) -> bool {
    !source.is_empty()
        && match target {
            Target::Channel(id) => !id.is_empty() && (kind == "O" || id == source),
            Target::Person(id) => !id.is_empty() && kind == "O",
        }
}

#[must_use]
pub fn permalink(site: &str, slug: &str, id: &str) -> Option<String> {
    if slug.len() > 64
        || !safe_id(slug)
        || slug.bytes().any(|b| b.is_ascii_uppercase())
        || id.len() != 26
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
    {
        return None;
    }
    let site = site.trim();
    let url = reqwest::Url::parse(site).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host_str().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
        || site.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some(format!("{}/{slug}/pl/{id}", site.trim_end_matches('/')))
}

fn combine(comment: &str, suffix: &str, link: bool) -> Result<String> {
    if suffix.is_empty() {
        return Err("Original message unavailable");
    }
    Ok(if comment.trim().is_empty() {
        suffix.to_owned()
    } else if link {
        format!("{comment}\n{suffix}")
    } else {
        format!("{comment}\n\n{suffix}")
    })
}

impl Session {
    pub(super) fn forward(&self, request: Request) -> Reply {
        match request {
            Request::Channels => Reply::Channels(self.destinations()),
            Request::People(term) => {
                let people = self
                    .directory(String::new(), Directory::People(term.clone()))
                    .and_then(|event| match event {
                        Event::Found(_, _, rows) => Ok(rows),
                        _ => Err("Member search unavailable"),
                    });
                Reply::People(term, people)
            }
            Request::Deliver(job) => Reply::Posted(self.deliver(*job)),
        }
    }
    pub(super) fn destinations(&self) -> Result<Vec<Destination>> {
        let mut data = response(self.get("users/me/channels"))?;
        self.name_directs(&mut data)?;
        let mut rows: Vec<_> = data
            .as_array()
            .ok_or("Malformed destination list")?
            .iter()
            .filter(|v| available(v))
            .map(|v| {
                let kind = field(v, "type");
                let slug = field(v, "name");
                let mut label = field(v, "display_name");
                if label.is_empty() {
                    label.clone_from(&slug);
                }
                let peer = if kind == "D" {
                    slug.split("__")
                        .find(|s| *s != self.me)
                        .unwrap_or(&self.me)
                        .to_owned()
                } else {
                    String::new()
                };
                Destination {
                    target: Target::Channel(field(v, "id")),
                    label,
                    kind,
                    peer,
                    team: field(v, "team_id"),
                    slug,
                }
            })
            .collect();
        rows.sort_by_cached_key(|d| d.label.to_lowercase());
        Ok(rows)
    }
    fn available_channel(&self, id: &str) -> Result<Value> {
        if !safe_id(id) {
            return Err("Invalid channel");
        }
        let channel = response(self.get(&format!("channels/{id}")))?;
        if channel["id"] != id || !available(&channel) {
            return Err("Channel no longer available");
        }
        response(self.get(&format!("channels/{id}/members/{}", self.me)))?;
        Ok(channel)
    }
    fn deliver(&self, job: Delivery) -> Result<Box<Post>> {
        // Recheck the channel on submit. A public channel may have become private
        // while the destination chooser was open.
        let channel = self.available_channel(&job.post.channel)?;
        if !allowed(&field(&channel, "type"), &job.post.channel, &job.target) {
            return Err("Private messages can only be forwarded in the original conversation");
        }
        let source = self.locate(&job.post.id)?;
        if !source.ordinary()
            || source.channel != job.post.channel
            || source.author != job.post.author
        {
            return Err("Original message unavailable");
        }
        let mut sent = outgoing(String::new(), self.me.clone(), String::new(), String::new());
        if !job.pending.is_empty() {
            sent.pending = job.pending;
        }
        if job.permalink {
            let config = self.configure();
            if !config.enabled(Feature::Permalinks) {
                return Err("Permalink previews are disabled on this server");
            }
            let team = field(&channel, "team_id");
            let team = if team.is_empty() { job.team } else { team };
            if !safe_id(&team) {
                return Err("Choose a team to forward a link");
            }
            let slug = field(&response(self.get(&format!("teams/{team}")))?, "name");
            let link = permalink(&config.site_url, &slug, &source.id).ok_or(
                "Server Site URL unavailable. A standalone copy is possible for text messages.",
            )?;
            sent.body = combine(&job.comment, &link, true)?;
        } else {
            if !source.files.is_empty() || !job.post.files.is_empty() {
                return Err("Use a permalink to forward attachments");
            }
            if source.body != job.post.body
                || source.quote != job.post.quote
                || source.author.is_empty()
            {
                return Err("Source changed. Review it before forwarding.");
            }
            sent.body = combine(&job.comment, &source.wire(&source.body), false)?;
            sent.original = Some(Box::new(Original {
                id: source.id,
                author: source.author,
                team: job.team,
            }));
        }
        if !self.config.fits(&sent.body) {
            return Err("Forward exceeds the message limit");
        }
        sent.channel = match job.target {
            Target::Channel(id) => {
                if id != source.channel {
                    self.available_channel(&id)?;
                }
                id
            }
            Target::Person(user) => {
                if !safe_id(&user) || user == self.me {
                    return Err("Invalid recipient");
                }
                let direct = response(
                    self.request(Method::POST, "channels/direct")
                        .json(&json!([self.me, user])),
                )?;
                let id = field(&direct, "id");
                if !safe_id(&id) || direct["type"] != "D" {
                    return Err("Direct message unavailable");
                }
                id
            }
        };
        self.send(&mut sent)?;
        Ok(Box::new(sent))
    }
}
fn available(v: &Value) -> bool {
    safe_id(&field(v, "id"))
        && v["delete_at"].as_i64().unwrap_or_default() == 0
        && matches!(v["type"].as_str(), Some("O" | "P" | "D" | "G"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[test]
    fn permission_boundary() {
        let same = Target::Channel("source".into());
        let other = Target::Channel("other".into());
        let dm = Target::Person("user".into());
        for target in [&same, &other, &dm] {
            assert!(allowed("O", "source", target));
        }
        for kind in ["P", "D", "G", ""] {
            assert!(allowed(kind, "source", &same));
            assert!(!allowed(kind, "source", &other));
            assert!(!allowed(kind, "source", &dm));
        }
        assert!(!allowed("O", "", &other));
        assert!(!allowed("O", "source", &Target::Channel(String::new())));
    }
    #[test]
    fn canonical_permalink_matches_server_recognizer() {
        let id = "abcdefghijklmnopqrstuvwx12";
        let site = "https://canonical.example.org/mattermost/";
        assert_eq!(
            permalink(site, "my-team", id),
            Some(format!("{site}my-team/pl/{id}"))
        );
        assert_eq!(
            permalink("https://official.example", "team", id),
            Some(format!("https://official.example/team/pl/{id}"))
        );
        assert!(permalink(site, "Invalid Team", id).is_none());
        assert!(permalink(site, "team", "short").is_none());
        for bad in [
            "not-a-server",
            "https://user@site",
            "https://site?query",
            "file:///tmp",
        ] {
            assert!(permalink(bad, "team", id).is_none());
        }
    }
    #[test]
    fn standalone_payload_and_strict_metadata() -> Result<()> {
        assert_eq!(
            combine("", "Original **Markdown**", false)?,
            "Original **Markdown**"
        );
        assert_eq!(
            combine("Comment", "Original", false)?,
            "Comment\n\nOriginal"
        );
        assert!(combine("Comment", "", false).is_err());
        let received = json!({"isForwarded":true,"originalPostId":"source-post","originalAuthorId":"source-author","current_team_id":"team"});
        let o = Original::parse(&received).ok_or("missing attribution")?;
        assert_eq!(o.id, "source-post");
        assert_eq!(o.author, "source-author");
        assert_eq!(o.props(), received);
        for bad in [
            json!({}),
            json!({"isForwarded":"true","originalAuthorId":"fake"}),
        ] {
            assert!(Original::parse(&bad).is_none());
        }
        let partial = Original::parse(&json!({"isForwarded":true})).ok_or("flag")?;
        assert_eq!(partial.id, "");
        assert_eq!(partial.author, "");
        assert!(partial.props().get("current_team_id").is_none());
        Ok(())
    }
    #[test]
    fn forwarding_payload() -> Result<()> {
        let url = "https://canonical.example/team/pl/abcdefghijklmnopqrstuvwxyz";
        for comment in ["", "  \t  "] {
            assert_eq!(combine(comment, url, true)?, url);
        }
        for comment in ["Context", "Context\nwith two lines"] {
            assert_eq!(combine(comment, url, true)?, format!("{comment}\n{url}"));
        }
        assert!(combine("Context", "", true).is_err());
        Ok(())
    }
    pub fn exercise(s: &Session, p: &Post, team: &str) -> Result<()> {
        let run = |request| match s.execute(crate::Command::Forward(9, request))? {
            Event::Forward(9, reply) => Ok(reply),
            _ => Err("Wrong ticket"),
        };
        let Reply::Channels(Ok(rows)) = run(Request::Channels)? else {
            return Err("channels");
        };
        let direct = rows.iter().find(|r| r.kind == "D").ok_or("direct")?;
        assert!(
            matches!(run(Request::People(direct.label.trim_start_matches('@').into()))?,Reply::People(_,Ok(users)) if !users.is_empty())
        );
        let deliver = |source: &Post, target: Target, permalink: bool| match run(Request::Deliver(
            Box::new(Delivery {
                target,
                post: source.clone(),
                team: team.into(),
                comment: "Notes".into(),
                permalink,
                pending: crate::pending_id(&s.me),
            }),
        ))? {
            Reply::Posted(result) => result,
            _ => Err("Wrong reply"),
        };
        assert!(deliver(p, Target::Person(s.me.clone()), false).is_err());
        assert!(deliver(p, Target::Channel("..".into()), false).is_err());
        let mut wrong = p.clone();
        wrong.author = "other".into();
        assert!(deliver(&wrong, direct.target.clone(), false).is_err());
        let recipient = format!("other{}", uuid::Uuid::new_v4().simple());
        let user = response(
            s.http
                .post(format!("{}/api/v4/users", s.base))
                .json(&json!({
                    "username":recipient,"email":format!("{recipient}@example.invalid"),
                    "password":format!("{}Aa!",uuid::Uuid::new_v4())
                })),
        )?;
        let person = field(&user, "id");
        response(
            s.request(Method::POST, &format!("teams/{team}/members"))
                .json(&json!({"team_id":team,"user_id":person})),
        )?;
        let message = deliver(p, Target::Person(person.clone()), false)?;
        assert!(
            s.destinations()?
                .iter()
                .any(|d| d.peer == person && d.target == Target::Channel(message.channel.clone()))
        );
        let oversized = Delivery {
            target: direct.target.clone(),
            post: p.clone(),
            comment: "x".repeat(s.config.post_limit),
            team: team.into(),
            permalink: false,
            pending: String::new(),
        };
        assert!(matches!(
            s.deliver(oversized),
            Err("Forward exceeds the message limit")
        ));
        let copy = deliver(p, direct.target.clone(), false)?;
        assert_eq!(copy.original.as_ref().ok_or("Missing source")?.id, p.id);
        assert_eq!(copy.body, format!("Notes\n\n{}", p.body));
        assert!(deliver(&copy, Target::Channel(p.channel.clone()), false).is_err());
        let mut stale = p.clone();
        stale.body = "old".into();
        assert!(deliver(&stale, direct.target.clone(), false).is_err());
        stale
            .files
            .push(crate::Attachment::local("unavailable".into()));
        assert!(deliver(&stale, direct.target.clone(), false).is_err());
        let linked = deliver(p, direct.target.clone(), true);
        if s.config.site_url.is_empty() {
            assert!(linked.is_err());
        } else {
            let sent = linked?;
            assert!(sent.body.ends_with(&format!("/pl/{}", p.id)));
            assert_eq!(sent.display_body(), "Notes");
        }
        Ok(())
    }
}
