//! `MatterLeast` keeps the target in props and a readable Markdown excerpt
//! in the message for clients which don't understand that property.
use crate::{Post, Result, Session, field, response};
use serde::{Deserialize, Serialize};

pub const PROPERTY: &str = "mattermost_qt_reply_to_post_id";

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Quote {
    pub id: String,
    pub author: String,
    pub excerpt: String,
    prefix: String,
}

pub(crate) fn safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn simplify(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn name(s: &str) -> String {
    if s.trim().is_empty() {
        "deleted user".into()
    } else {
        simplify(s)
    }
}
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
}
fn unescape(s: &str) -> String {
    let mut unescaped = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' || !matches!(chars.peek(), Some('\\' | '[' | ']')) {
            unescaped.push(c);
        } else if let Some(raw) = chars.next() {
            unescaped.push(raw);
        }
    }
    unescaped
}
#[must_use]
pub fn excerpt(body: &str, files: bool, limit: usize) -> String {
    let mut s = simplify(body);
    if s.is_empty() {
        s = if files {
            "[attachment]"
        } else {
            "[empty message]"
        }
        .into();
    }
    // Match Qt's UTF-16 budget without emitting an unpaired surrogate.
    let max = limit.max(2);
    if s.encode_utf16().count() > max {
        let mut units = 0;
        if let Some((at, _)) = s.char_indices().find(|(_, ch)| {
            units += ch.len_utf16();
            units >= max
        }) {
            s.truncate(at);
            s.push('…');
        }
    }
    s
}
impl Quote {
    pub(super) fn wire(quote: Option<&Self>, body: &str) -> String {
        let mut output = quote.map_or_else(String::new, |q| q.prefix.clone());
        output.push_str(body);
        output
    }

    #[must_use]
    pub fn from_post(post: &Post, author: &str) -> Option<Self> {
        if !post.ordinary() || !safe_id(&post.id) {
            return None;
        }
        let author = name(author);
        let excerpt = excerpt(&post.body, !post.files.is_empty(), 160);
        let prefix = format!(
            "> [Replying to {}](/_redirect/pl/{})\n> {excerpt}\n>\n\n",
            escape(&author),
            post.id
        );
        Some(Self {
            id: post.id.clone(),
            author,
            excerpt,
            prefix,
        })
    }
    fn parse<'a>(wire: &'a str, id: &str) -> Option<(Self, &'a str)> {
        if !safe_id(id) {
            return None;
        }
        let (header, tail) = wire.split_once('\n')?;
        let label = header
            .strip_prefix("> [Replying to ")?
            .strip_suffix(&format!("](/_redirect/pl/{id})"))?;
        let (line, body) = tail.strip_prefix("> ")?.split_once("\n>\n\n")?;
        if line.contains(['\n', '\r']) || label.contains('\r') {
            return None;
        }
        let prefix = wire[..wire.len() - body.len()].to_owned();
        Some((
            Self {
                id: id.into(),
                author: unescape(label),
                excerpt: line.into(),
                prefix,
            },
            body,
        ))
    }
    pub(super) fn split(v: &serde_json::Value) -> (Option<Box<Self>>, String) {
        let wire = field(v, "message");
        if let Some((q, body)) = v["props"][PROPERTY]
            .as_str()
            .and_then(|id| Self::parse(&wire, id))
        {
            return (Some(Box::new(q)), body.to_owned());
        }
        (None, wire)
    }
    #[must_use]
    pub fn length(&self) -> usize {
        self.prefix.chars().count()
    }
    /// Insert rendered text at the cursor. Preserve any selected draft and
    /// return the UTF-8 byte position for the caret before the trailing gap.
    #[must_use]
    pub fn selection(&self, selected: &str, draft: &str, at: usize) -> Option<(String, usize)> {
        if selected.trim().is_empty() {
            return None;
        }
        let before = draft.get(..at)?;
        let gap = if before.is_empty() || before.ends_with("\n\n") {
            ""
        } else if before.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        let mut text = format!(
            "{gap}> [{}](/_redirect/pl/{})",
            escape(&self.author),
            self.id
        );
        let plain = selected
            .replace("\r\n", "\n")
            .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
        for line in plain.split('\n') {
            text.push_str("\n> ");
            for c in line.chars() {
                if "\\\x60*_{}[]<>#+-.!~|".contains(c) {
                    text.push('\\');
                }
                text.push(c);
            }
        }
        text.push_str("\n\n");
        let cursor = at + text.len();
        if at < draft.len() {
            text.push_str("\n\n");
        }
        Some((text, cursor))
    }
}
impl Post {
    #[must_use]
    pub fn wire(&self, body: &str) -> String {
        Quote::wire(self.quote.as_deref(), body)
    }
}
/// Only the active account's server (including its base path) can supply an
/// absolute in-app post link. Other hosts open as ordinary external links.
#[must_use]
pub fn linked_post<'a>(host: &str, link: &'a str) -> Option<&'a str> {
    let path = if let Some(relative) = link.strip_prefix("/_redirect/pl/") {
        relative
    } else {
        let prefix = crate::origin(host).ok()?;
        let path = link.strip_prefix(&prefix)?.strip_prefix('/')?;
        let (team, id) = path.split_once("/pl/")?;
        if !safe_id(team) {
            return None;
        }
        id
    };
    let id = path.split(['?', '#']).next()?;
    safe_id(id).then_some(id)
}
impl Session {
    pub(super) fn locate(&self, id: &str) -> Result<Box<Post>> {
        if !safe_id(id) {
            return Err("Invalid message link");
        }
        let v = response(self.get(&format!("posts/{id}")))
            .map_err(|_| "Message unavailable. It may have been deleted or require access.")?;
        let post = Post::parse(&v);
        if post.id != id
            || post.channel.is_empty()
            || v["delete_at"].as_i64().unwrap_or_default() > 0
        {
            return Err("Message unavailable");
        }
        Ok(Box::new(post))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Command, Event, Revision, RevisionResult, Workspace, outgoing};
    use serde_json::json;

    fn original() -> Post {
        Post::parse(&json!({"id":"post-id","message":"first line\nsecond line","channel_id":"c"}))
    }
    #[test]
    fn builds_official_client_fallback() -> Result<()> {
        let q = Quote::from_post(&original(), "Alice").ok_or("quote")?;
        assert_eq!(
            q.prefix,
            "> [Replying to Alice](/_redirect/pl/post-id)\n> first line second line\n>\n\n"
        );
        assert_eq!(q.length(), q.prefix.len());
        Ok(())
    }
    #[test]
    fn strips_only_our_generated_fallback() -> Result<()> {
        let mut p = original();
        p.quote = Quote::from_post(&p, "Alice").map(Box::new);
        let wire = p.wire("my answer");
        let (q, body) = Quote::parse(&wire, "post-id").ok_or("parse")?;
        assert_eq!(body, "my answer");
        assert_eq!(q.prefix, p.wire(""));
        for s in [
            "> ordinary quote\n\nanswer",
            "> [Replying to Alice](/_redirect/pl/post-id)\n> quote\n> quote\n>\n\nanswer",
        ] {
            assert!(Quote::parse(s, "post-id").is_none());
            assert_eq!(Post::parse(&json!({"message":s})).body, s);
        }
        Ok(())
    }
    #[test]
    fn fallback_requires_matching_reply_identity() -> Result<()> {
        let mut p = original();
        p.body = "quoted body".into();
        let q = Quote::from_post(&p, r"A [B] \ C").ok_or("quote")?;
        let wire = format!("{}answer", q.prefix);
        let (decoded, body) = Quote::parse(&wire, "post-id").ok_or("parse")?;
        assert_eq!(decoded.author, r"A [B] \ C");
        assert_eq!(decoded.excerpt, "quoted body");
        assert_eq!(body, "answer");
        for bad in ["different", "", "../post-id"] {
            assert!(Quote::parse(&wire, bad).is_none());
            let other = Post::parse(&json!({"message":wire,"props":{PROPERTY:bad}}));
            assert_eq!(other.body, wire);
            assert!(other.quote.is_none());
        }
        Ok(())
    }
    #[test]
    fn partial_selection_preserves_lines_and_draft() -> Result<()> {
        let mut post = original();
        let q = Quote::from_post(&post, "User [A]").ok_or("quote")?;
        let selected = "first *line*\u{2029}> second\n\nlast";
        let quote =
            "> [User \\[A\\]](/_redirect/pl/post-id)\n> first \\*line\\*\n> \\> second\n> \n> last";
        let (a, cursor) = q.selection(selected, "before", 6).ok_or("empty")?;
        assert_eq!(a, format!("\n\n{quote}\n\n"));
        assert_eq!(cursor, 6 + a.len());
        let draft = format!("before{a}answer");
        assert_eq!(
            q.selection(selected, &draft, draft.len()).ok_or("empty")?.0,
            a
        );
        let (mid, point) = q.selection(selected, "beforeafter", 6).ok_or("empty")?;
        assert_eq!(point, cursor);
        assert_eq!(mid, format!("{a}\n\n"));
        assert!(q.selection(" \n", "", 0).is_none());
        assert!(q.selection("valid", "🌙", 1).is_none());
        assert!(Quote::parse(quote, "post-id").is_none());
        post.id = "bad)id".into();
        assert!(Quote::from_post(&post, "").is_none());
        Ok(())
    }
    #[test]
    fn compacts_long_quoted_text() {
        let short = excerpt(&"x".repeat(400), false, 40);
        assert_eq!(short.chars().count(), 40);
        assert!(short.ends_with('…'));
        assert_eq!(excerpt("  \n", true, 160), "[attachment]");
        assert_eq!(excerpt("", false, 160), "[empty message]");
        assert_eq!(excerpt("a 🌙 b", false, 4), "a …");
    }
    #[test]
    fn links_cannot_switch_accounts_or_traverse() {
        let host = "https://chat.test/a/";
        assert_eq!(
            linked_post(host, "https://chat.test/a/dev/pl/abc?src=link"),
            Some("abc")
        );
        assert_eq!(linked_post(host, "/_redirect/pl/abc"), Some("abc"));
        for url in [
            "https://chat.test/b/dev/pl/abc",
            "https://chat.test.evil/a/dev/pl/abc",
            "/_redirect/pl/../../foo",
            "/_redirect/pl/abc%20",
            "https://other/a/dev/pl/abc",
        ] {
            assert_eq!(linked_post(host, url), None);
        }
    }
    pub fn exercise(session: &Session, p: &Post) -> Result<()> {
        let quote = Quote::from_post(p, "Alice").ok_or("no original")?;
        let mut state = Workspace::default();
        let slot = Workspace::slot(&p.channel, &p.id);
        state.quotes.insert(slot, Box::new(quote));
        assert!(state.has_draft(&p.channel));
        let mut answer = outgoing(
            p.channel.clone(),
            session.me.clone(),
            "Reply".into(),
            p.id.clone(),
        );
        state.submit(&mut answer);
        assert!(!state.has_draft(&p.channel));
        assert!(state.pending(&p.channel).any(|p| p.quote.is_some()));
        session.send(&mut answer)?;
        assert_eq!(answer.body, "Reply");
        assert_eq!(answer.quote.as_ref().ok_or("lost quote")?.id, p.id);
        let changed = session.revise(&Revision::new(&answer, "New text", &[]))?;
        assert!(
            matches!(changed,RevisionResult::Saved(row) if row.body=="New text" && row.quote==answer.quote)
        );
        assert!(
            matches!(session.execute(Command::Locate(4,answer.id.clone()))?,
            Event::Located(4,Ok(row)) if row.body=="New text" && row.quote==answer.quote)
        );
        assert!(session.locate("..").is_err());
        assert!(matches!(
            session.action(answer, crate::Action::Delete)?,
            Event::Deleted(_)
        ));
        Ok(())
    }
}
