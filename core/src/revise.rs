//! Prepare a post edit against its actual content. A reaction, pin or update
//! to a thread counter must not make an otherwise valid edit stale.
use crate::{Attachment, Post, Result, Session, Timeline, origin, response};
use reqwest::Method;
use serde_json::json;

pub struct Revision {
    id: String,
    original: String,
    files: Vec<String>,
    keep: Vec<String>,
    body: String,
    delete: bool,
}

pub enum RevisionResult {
    Saved(Post),
    Conflict(Post),
    Deleted(Post),
}

fn ids(files: &[Attachment]) -> Vec<String> {
    files.iter().map(|f| f.id.clone()).collect()
}
impl Post {
    #[must_use]
    pub fn ordinary(&self) -> bool {
        !self.id.is_empty()
            && !self.kind.starts_with("system_")
            && !self.protected()
            && !self.deleted()
    }
    #[must_use]
    pub fn redirect(&self, server: &str) -> Option<String> {
        self.permalink(server, "_redirect")
    }
    #[must_use]
    pub fn permalink(&self, server: &str, team_name: &str) -> Option<String> {
        if self.id.is_empty()
            || !self.id.bytes().all(|c| c.is_ascii_alphanumeric())
            || team_name.is_empty()
            || !team_name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return None;
        }
        Some(format!(
            "{}/{team_name}/pl/{}",
            origin(server).ok()?,
            self.id
        ))
    }
}
impl Timeline {
    /// In a thread, the parent stays actionable when no replies remain.
    #[must_use]
    pub fn last_message(&self, channel: &str, root: &str, author: Option<&str>) -> Option<&Post> {
        if self.detached() {
            return None;
        }
        self.rows
            .iter()
            .rev()
            .chain(self.parent.iter())
            .find(|post| {
                post.ordinary()
                    && post.channel == channel
                    && (root.is_empty() || post.root == root || post.id == root)
                    && author.is_none_or(|u| post.author == u)
            })
    }
}
impl Revision {
    #[must_use]
    pub fn new(post: &Post, body: &str, keep: &[Attachment]) -> Self {
        Self {
            id: post.id.clone(),
            original: post.wire(&post.body),
            files: ids(&post.files),
            keep: ids(keep),
            body: if body.trim().is_empty() && keep.is_empty() {
                String::new()
            } else {
                post.wire(body)
            },
            delete: false,
        }
    }
    #[must_use]
    pub fn changed(&self) -> bool {
        self.original != self.body || self.files != self.keep
    }
    /// Only call after a separate confirmation, never on a blank save alone.
    #[must_use]
    pub fn confirm_delete(mut self) -> Self {
        self.delete = self.body.trim().is_empty() && self.keep.is_empty();
        self
    }
    fn matches(&self, current: &Post) -> bool {
        (&self.id, &self.original, &self.files)
            == (
                &current.id,
                &current.wire(&current.body),
                &ids(&current.files),
            )
    }
}
impl Session {
    pub(super) fn react_to(
        &self,
        post: &Post,
        job: &crate::Invocation,
    ) -> Result<crate::CommandReply> {
        let (name, add) = reaction_expression(&job.text).ok_or("Malformed reaction")?;
        if post.protected()
            || post.channel != job.channel
            || (!job.root.is_empty() && ![&post.root, &post.id].contains(&&job.root))
        {
            return Err("Invalid reaction target");
        }
        // Explicit +/- expressions are idempotent on the server. An earlier
        // change may still be in flight when the next expression is entered.
        self.set_reaction(&post.id, name, add)?;
        Ok(crate::CommandReply::default())
    }
    pub(super) fn revise(&self, edit: &Revision) -> Result<RevisionResult> {
        if (!edit.delete && edit.body.trim().is_empty() && edit.keep.is_empty())
            || !self.config.fits(&edit.body)
            || edit.keep.iter().any(|id| !edit.files.contains(id))
        {
            return Err("Invalid message or attachments");
        }
        let path = format!("posts/{}", edit.id);
        let post = Post::parse(&response(self.get(&path))?);
        if post.protected() || !edit.matches(&post) {
            return Ok(RevisionResult::Conflict(post));
        }
        if edit.delete {
            return self.delete_post(&post).map(RevisionResult::Deleted);
        }
        let mut fields = json!({"message":edit.body});
        if edit.files != edit.keep {
            fields["file_ids"] = json!(edit.keep);
        }
        let reply = response(
            self.request(Method::PUT, &format!("{path}/patch"))
                .json(&fields),
        )?;
        Ok(RevisionResult::Saved(Post::parse(&reply)))
    }
}
/// Recognize a single reaction expression. The caller must additionally
/// check the account's emoji catalog before consuming a draft.
#[must_use]
pub fn reaction_expression(text: &str) -> Option<(&str, bool)> {
    let (name, add) = if let Some(name) = text.strip_prefix("+:") {
        (name, true)
    } else {
        (text.strip_prefix("-:")?, false)
    };
    let name = name.trim_end().strip_suffix(':')?;
    (!name.is_empty() && !name.contains([':', ' ', '\n', '\t', '\r'])).then_some((name, add))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{Command, Event, outgoing};
    #[test]
    fn only_a_whole_reaction_token_is_an_action() {
        assert_eq!(reaction_expression("+:+1:  "), Some(("+1", true)));
        assert_eq!(reaction_expression("-:wave:\n"), Some(("wave", false)));
        for s in [
            "hello +:wave:",
            "+:a: :b:",
            "+:a b:",
            "+:wave",
            "-::",
            " :a:",
            "+:wave: hello",
            ":fire:",
        ] {
            assert!(reaction_expression(s).is_none());
        }
    }
    fn message(id: &str, user: &str) -> Post {
        let mut p = outgoing("c".into(), user.into(), "hi".into(), String::new());
        p.id = id.into();
        p
    }
    #[test]
    fn links_use_the_team_slug_and_preserve_the_base_path() {
        let p = message("postid", "me");
        assert_eq!(
            p.permalink("https://chat.example.com/sub/", "my-team")
                .as_deref(),
            Some("https://chat.example.com/sub/my-team/pl/postid")
        );
        assert!(p.permalink("file:///etc", "team").is_none());
        let target = message("abcdefghijklmnopqrstuvwxyz", "me");
        let host = "https://mattermost.example.test/";
        let link = target.redirect(host).unwrap_or_default();
        assert_eq!(
            link,
            "https://mattermost.example.test/_redirect/pl/abcdefghijklmnopqrstuvwxyz"
        );
        assert_eq!(
            crate::quote::linked_post(host, &link),
            Some(target.id.as_str())
        );
        assert!(crate::quote::linked_post("https://another.example.test", &link).is_none());
        assert!(message("", "me").redirect(host).is_none());
        assert!(p.permalink("https://chat.example.com", "../a").is_none());
    }
    #[test]
    fn last_message_ignores_pending_and_system_posts() -> Result<()> {
        let mut t = Timeline::default();
        t.rows.push(message("a", "me"));
        t.rows.push(message("b", "you"));
        let mut p = message("c", "me");
        p.kind = "system_join_channel".into();
        t.rows.push(p);
        t.rows.push(message("", "me"));
        assert_eq!(t.last_message("c", "", None).ok_or("last")?.id, "b");
        assert_eq!(t.last_message("c", "", Some("me")).ok_or("own")?.id, "a");
        assert!(t.last_message("x", "", None).is_none());
        t.parent = Some(message("r", "me"));
        assert_eq!(t.last_message("c", "r", None).ok_or("root")?.id, "r");
        Ok(())
    }
    #[test]
    fn expression_is_scoped_to_the_originating_thread() -> crate::fixture::Test {
        let p = message("a", "peer");
        let mut job = crate::Invocation {
            team: "dev".into(),
            channel: "c".into(),
            root: "other".into(),
            text: "-:eyes:".into(),
        };
        crate::fixture::run(vec![], |s| {
            assert!(s.react_to(&p, &job).is_err());
            job.root.clear();
            job.channel = "other".into();
            assert!(s.react_to(&p, &job).is_err());
            assert!(s.set_reaction("../a", "eyes", false).is_err());
            Ok(())
        })
    }
    pub fn exercise(session: &Session, p: &Post) -> Result<()> {
        let react = |post: &Post, body: &str| {
            session.execute(Command::ReactTo(
                Box::new(post.clone()),
                crate::Invocation {
                    text: body.into(),
                    channel: p.channel.clone(),
                    root: String::new(),
                    team: String::new(),
                },
            ))
        };
        assert!(matches!(react(p, "+:eyes:")?, Event::Executed(_, Ok(_))));
        let fetched = Post::parse(&response(session.get(&format!("posts/{}", p.id)))?);
        assert!(fetched.reactions.iter().any(|(k, _)| k == "eyes"));
        assert!(matches!(
            react(&fetched, "+:eyes:")?,
            Event::Executed(_, Ok(_))
        ));
        assert!(matches!(
            react(&fetched, "-:eyes:")?,
            Event::Executed(_, Ok(_))
        ));
        assert!(matches!(
            react(&fetched, "+:../:")?,
            Event::Executed(_, Err(_))
        ));
        // A stale local row still has eyes even after the last removal.
        assert!(matches!(
            react(&fetched, "+:eyes:")?,
            Event::Executed(_, Ok(_))
        ));
        let on_server = || {
            response(session.get(&format!("posts/{}", p.id))).map(|v| {
                Post::parse(&v)
                    .reactions
                    .iter()
                    .any(|(key, user)| key == "eyes" && user == &session.me)
            })
        };
        assert!(on_server()?);
        // Immediately remove from the stale row without waiting for a refresh.
        assert!(matches!(react(p, "-:eyes:")?, Event::Executed(_, Ok(_))));
        assert!(!on_server()?);
        let revision = |text: &str| Revision::new(p, text, &p.files);
        assert!(revision("Changed").changed());
        assert!(!revision(&p.body).changed());
        let send = |text: &str| match session.execute(Command::Revise(8, revision(text)))? {
            Event::Revised(8, result) => result,
            _ => Err("Wrong revision"),
        };
        assert!(matches!(send("Changed")?,RevisionResult::Saved(row) if row.body=="Changed"));
        assert!(
            matches!(send("Stale draft")?,RevisionResult::Conflict(row) if row.body=="Changed")
        );
        assert!(send("").is_err());
        let stale = revision("").confirm_delete();
        assert!(matches!(
            session.revise(&stale)?,
            RevisionResult::Conflict(_)
        ));
        Ok(())
    }
}
