//! Whole-message selection, local to one channel or reply pane.
//!
//! Keep only stable identifiers. Resolve text, access and authorship against
//! the current bounded timeline, including the thread starter, at action time.
use crate::{
    Action, Event, Post, Result, Session, Timeline, delivery::Source, quote::safe_id, response,
};
use std::collections::HashSet;

#[derive(Default)]
pub struct Messages {
    ids: HashSet<String>,
    anchor: String,
    cursor: String,
}

#[derive(Clone, Copy)]
pub struct Log<'a> {
    channel: &'a str,
    timeline: &'a Timeline,
}

impl Timeline {
    #[must_use]
    pub const fn log<'a>(&'a self, channel: &'a str) -> Log<'a> {
        Log {
            channel,
            timeline: self,
        }
    }
}

impl<'a> Log<'a> {
    #[must_use]
    pub fn allows(self, p: &Post) -> bool {
        p.channel == self.channel
            && !self.channel.is_empty()
            && safe_id(&p.id)
            && !p.failed
            && !p.protected()
            && p.source != Source::Deleted
            && !self.timeline.provisional(&p.id)
    }

    pub fn posts(self) -> impl DoubleEndedIterator<Item = &'a Post> {
        self.timeline
            .parent
            .iter()
            .chain(&self.timeline.rows)
            .filter(move |p| self.allows(p))
    }

    #[must_use]
    pub fn find(self, id: &str) -> Option<&'a Post> {
        self.posts().find(|p| p.id == id)
    }
}

impl Messages {
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.ids.contains(id)
    }
    #[must_use]
    pub fn count(&self) -> usize {
        self.ids.len()
    }
    #[must_use]
    pub fn active(&self) -> bool {
        !self.ids.is_empty()
    }
    #[must_use]
    pub fn cursor(&self) -> &str {
        &self.cursor
    }
    pub fn clear(&mut self) {
        self.ids.clear();
        self.cursor.clear();
        self.anchor.clear();
    }
    /// Reconcile removal, redaction, history eviction and account changes.
    pub fn sync(&mut self, log: Log<'_>) {
        if self.ids.is_empty() {
            return;
        }
        let visible: HashSet<_> = log.posts().map(|p| p.id.as_str()).collect();
        self.ids.retain(|id| visible.contains(id.as_str()));
        if self.ids.is_empty() {
            self.clear();
        } else if let Some(first) = log.posts().find(|p| self.contains(&p.id)) {
            if !visible.contains(self.cursor.as_str()) {
                self.cursor.clone_from(&first.id);
            }
            if !visible.contains(self.anchor.as_str()) {
                self.anchor.clone_from(&first.id);
            }
        }
    }

    pub fn toggle(&mut self, log: Log<'_>, id: &str) {
        if log.find(id).is_none() {
            return;
        }
        if !self.ids.remove(id) {
            self.ids.insert(id.into());
        }
        if self.ids.is_empty() {
            self.clear();
        } else {
            id.clone_into(&mut self.anchor);
            id.clone_into(&mut self.cursor);
        }
    }
    pub fn all(&mut self, log: Log<'_>) {
        if let (Some(first), Some(last)) = (log.posts().next(), log.posts().next_back()) {
            self.range(log, &first.id, &last.id);
        }
    }

    /// Replace the range on each drag update so it also shrinks when the
    /// pointer reverses. A missing endpoint cannot select unrelated posts.
    pub fn range(&mut self, log: Log<'_>, from: &str, to: &str) {
        let find = |id: &str| log.posts().position(|p| p.id == id);
        let (Some(a), Some(b)) = (find(from), find(to)) else {
            return;
        };
        self.ids.clear();
        self.ids.extend(
            log.posts()
                .skip(a.min(b))
                .take(a.abs_diff(b) + 1)
                .map(|p| p.id.clone()),
        );
        from.clone_into(&mut self.anchor);
        to.clone_into(&mut self.cursor);
    }

    pub fn extend(&mut self, log: Log<'_>, to: &str) {
        self.range(log, &self.anchor.clone(), to);
    }
    /// Arrows move the focus ring. Shift+arrow also extends the range.
    pub fn step(&mut self, log: Log<'_>, previous: bool, extend: bool) {
        let mut posts = log.posts();
        let id = self.cursor();
        let target = if previous {
            posts.rfind(|p| p.id == id).and_then(|_| posts.next_back())
        } else {
            posts.find(|p| p.id == id).and_then(|_| posts.next())
        };
        if let Some(post) = target {
            if extend {
                self.extend(log, &post.id);
            } else {
                self.cursor.clone_from(&post.id);
                self.anchor.clone_from(&post.id);
            }
        }
    }

    /// Same author, local date/time and visible Markdown order as `MatterLeast`.
    /// Include visible filenames for attachment-only posts. Never expose
    /// signed URLs, hidden file metadata or action payloads.
    #[must_use]
    pub fn transcript(&self, log: Log<'_>, mut author: impl FnMut(&Post) -> String) -> String {
        let zone = jiff::tz::TimeZone::system();
        log.posts()
            .filter(|p| self.contains(&p.id))
            .map(|p| {
                let when = jiff::Timestamp::from_millisecond(p.time).map_or_else(
                    |_| String::new(),
                    |t| {
                        t.to_zoned(zone.clone())
                            .strftime("%Y-%m-%d %H:%M")
                            .to_string()
                    },
                );
                let name = author(p).replace(['\t', '\n', '\r'], " ");
                let mut body = p.body.clone();
                for file in &p.files {
                    if !body.is_empty() {
                        body.push('\n');
                    }
                    body.push_str(&file.name);
                }
                format!("{name}\t[{when}]\n {body}")
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    #[must_use]
    pub fn own_count(&self, log: Log<'_>, me: &str) -> usize {
        log.posts()
            .filter(|p| self.contains(&p.id) && p.authored_by(me) && p.ordinary())
            .count()
    }

    /// Deleting a root also deletes its replies on Mattermost. Only send the
    /// root request in that case, with the reply count shown at confirmation.
    #[must_use]
    pub fn removals(&self, log: Log<'_>, me: &str) -> Vec<Removal> {
        let own = |p: &&Post| self.contains(&p.id) && p.authored_by(me) && p.ordinary();
        let roots: HashSet<_> = log
            .posts()
            .filter(own)
            .filter(|p| p.root.is_empty())
            .map(|p| p.id.as_str())
            .collect();
        log.posts()
            .filter(own)
            .filter(|p| !roots.contains(p.root.as_str()))
            .map(Removal::from)
            .collect()
    }
}

#[derive(PartialEq, Eq)]
pub struct Removal {
    id: String,
    channel: String,
    root: String,
    edited: i64,
    replies: u64,
}

impl From<&Post> for Removal {
    fn from(p: &Post) -> Self {
        Self {
            id: p.id.clone(),
            channel: p.channel.clone(),
            root: p.root.clone(),
            edited: p.edited,
            replies: if p.root.is_empty() { p.replies } else { 0 },
        }
    }
}

const CHANGED: &str = "A selected message or thread changed. Review the remaining selection.";
impl Removal {
    #[must_use]
    pub const fn replies(&self) -> u64 {
        self.replies
    }
    #[must_use]
    pub fn matches(&self, log: Log<'_>, me: &str) -> bool {
        log.find(&self.id)
            .is_some_and(|p| p.ordinary() && p.authored_by(me) && *self == Self::from(p))
    }
    pub(crate) fn execute(&self, session: &Session) -> Result<Post> {
        if !safe_id(&self.id) {
            return Err(CHANGED);
        }
        let post = if self.root.is_empty() {
            let Event::Parent(post) = session.parent(&self.id)? else {
                return Err(CHANGED);
            };
            post
        } else {
            Post::parse(&response(session.get(&format!("posts/{}", self.id)))?)
        };
        if !post.authored_by(&session.me) || !post.ordinary() || Self::from(&post) != *self {
            return Err(CHANGED);
        }
        let Event::Deleted(post) = session.action(post, Action::Delete)? else {
            return Err(CHANGED);
        };
        Ok(post)
    }
}

#[cfg(test)]
mod tests;
