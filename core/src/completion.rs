//! Only send the active prefix for completion. Executing a slash command is
//! a separate operation and never posts command text automatically.
use crate::{Command, Feature, Result, Session, Workspace, field, response};
use reqwest::Method;
use serde_json::{Value, json};
use std::ops::Range;
pub mod references;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    User,
    Channel,
    Emoji,
    Command,
}
impl Kind {
    const fn accepts(self, c: char) -> bool {
        match c {
            '+' if matches!(self, Self::Emoji) => true,
            '.' if matches!(self, Self::Emoji | Self::User) => true,
            '-' | '_' => true,
            _ => c.is_ascii_alphanumeric() || !c.is_ascii(),
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub term: String,
    pub range: Range<usize>,
}
impl Token {
    #[must_use]
    pub fn at(text: &str, cursor: usize) -> Option<Self> {
        let before = text.get(..cursor)?;
        let (start, c) = before
            .char_indices()
            .rev()
            .take(100)
            .find(|(_, c)| matches!(c, '@' | '＠' | '~' | ':' | '/'))?;
        let react = start == 1 && c == ':' && matches!(before.as_bytes()[0], b'+' | b'-');
        if start > 0
            && !react
            && before[..start].chars().next_back().is_some_and(|c| {
                !c.is_whitespace() && !matches!(c, '(' | '[' | '{' | '>' | '"' | '\'' | '*' | '_')
            })
        {
            return None;
        }
        let kind = match c {
            '@' | '＠' => Kind::User,
            '~' => Kind::Channel,
            ':' => Kind::Emoji,
            '/' if start == 0 => Kind::Command,
            _ => return None,
        };
        let term = &before[start + c.len_utf8()..];
        if (kind == Kind::Emoji && term.len() < 2)
            || !term.chars().all(|v| kind.accepts(v) && !v.is_whitespace())
        {
            return None;
        }
        // A URL, email address, closing colon, or verbatim code span is not a query.
        if before.matches('`').count() % 2 == 1
            || before
                .lines()
                .filter(|l| l.trim_start().starts_with("~~~"))
                .count()
                % 2
                == 1
        {
            return None;
        }
        let tail =
            text[cursor..].trim_start_matches(|v: char| kind.accepts(v) && !v.is_whitespace());
        let mut end = text.len() - tail.len();
        if kind == Kind::Emoji && tail.starts_with(':') {
            end += 1;
        }
        while end > cursor && text[..end].ends_with('.') {
            end -= 1;
        }
        Some(Self {
            kind,
            term: term.into(),
            range: start..end,
        })
    }
    #[must_use]
    pub fn replacement(&self, text: &str, value: &str) -> String {
        let mut word = match self.kind {
            Kind::User => format!("@{value}"),
            Kind::Channel => format!("~{value}"),
            Kind::Emoji => format!(":{value}:"),
            Kind::Command => format!("/{value}"),
        };
        if self.range.end == text.len() {
            word.push(' ');
        }
        word
    }
    #[must_use]
    pub fn request(&self, serial: u64, team: &str, channel: &str, root: &str) -> Command {
        Command::Complete(Query {
            serial,
            team: team.into(),
            channel: channel.into(),
            root: root.into(),
            kind: self.kind,
            term: self.term.clone(),
        })
    }
}

pub struct Query {
    pub serial: u64,
    pub team: String,
    pub channel: String,
    pub root: String,
    pub kind: Kind,
    pub term: String,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    #[default]
    Standard,
    Member,
    Outside,
    Group,
    Broadcast,
}

#[derive(Clone, Default)]
pub struct Suggestion {
    pub origin: Origin,
    pub value: String,
    pub detail: String,
    pub id: String,
}
impl Suggestion {
    fn prefix(row: &Value, term: &str) -> bool {
        let term = term.to_lowercase();
        term.is_empty()
            || ["username", "first_name", "last_name", "nickname"]
                .iter()
                .any(|key| {
                    let value = field(row, key).to_lowercase();
                    value.starts_with(&term)
                        || value
                            .split(|c: char| !c.is_alphanumeric())
                            .any(|part| part.starts_with(&term))
                })
    }
    pub(crate) fn person(row: &Value, outsider: bool) -> Self {
        let mut name = format!("{} {}", field(row, "first_name"), field(row, "last_name"))
            .trim()
            .to_owned();
        if name.is_empty() {
            name = field(row, "nickname");
        }
        let mut labels = Vec::new();
        if !name.is_empty() {
            labels.push(name.as_str());
        }
        if row["is_bot"] == true {
            labels.push("Bot");
        } else if field(row, "roles")
            .split_ascii_whitespace()
            .any(|r| r == "system_guest")
        {
            labels.push("Guest");
        }
        if outsider {
            labels.push("Outside this channel");
        }
        Self {
            origin: if outsider {
                Origin::Outside
            } else {
                Origin::Member
            },
            value: field(row, "username"),
            detail: labels.join(" · "),
            id: field(row, "id"),
        }
    }
}
impl Session {
    pub(super) fn complete(&self, q: &Query) -> Result<Vec<Suggestion>> {
        let mut list = Vec::new();
        let term = q.term.as_str();
        match q.kind {
            Kind::User => {
                let data = response(self.get("users/autocomplete").query(&[
                    ("in_team", q.team.as_str()),
                    ("in_channel", q.channel.as_str()),
                    ("name", term),
                    ("limit", "10"),
                ]))?;
                for field in ["users", "out_of_channel"] {
                    for user in data[field].as_array().into_iter().flatten() {
                        if user["delete_at"].as_i64().unwrap_or_default() == 0
                            && crate::quote::safe_id(&crate::field(user, "id"))
                            && Suggestion::prefix(user, term)
                        {
                            list.push(Suggestion::person(user, field != "users"));
                        }
                    }
                }
            }
            Kind::Channel | Kind::Emoji => {
                let path = if q.kind == Kind::Channel {
                    format!("teams/{}/channels/autocomplete", q.team)
                } else {
                    if !self.config.enabled(Feature::CustomEmoji) {
                        return Ok(list);
                    }
                    "emoji/autocomplete".into()
                };
                let rows = response(self.get(&path).query(&[("name", term)]))?;
                for row in rows.as_array().into_iter().flatten() {
                    if q.kind == Kind::Channel && row["delete_at"].as_i64().unwrap_or_default() != 0
                    {
                        continue;
                    }
                    list.push(Suggestion {
                        origin: Origin::Standard,
                        value: field(row, "name"),
                        id: field(row, "id"),
                        detail: field(row, "display_name"),
                    });
                }
            }
            Kind::Command => {
                if !self.config.enabled(Feature::Commands) {
                    return Ok(list);
                }
                let data = response(
                    self.get(&format!(
                        "teams/{}/commands/autocomplete_suggestions",
                        q.team
                    ))
                    .query(&[
                        ("user_input", format!("/{term}")),
                        ("channel_id", q.channel.clone()),
                        ("root_id", q.root.clone()),
                    ]),
                )?;
                for row in data.as_array().into_iter().flatten() {
                    list.push(Suggestion {
                        origin: Origin::Standard,
                        value: field(row, "Complete"),
                        detail: format!("{} {}", field(row, "Hint"), field(row, "Description"))
                            .trim()
                            .into(),
                        id: String::new(),
                    });
                }
            }
        }
        list.retain(|v| !v.value.is_empty() && !v.value.chars().any(char::is_control));
        list.truncate(25);
        Ok(list)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Invocation {
    pub team: String,
    pub channel: String,
    pub root: String,
    pub text: String,
}
impl Invocation {
    pub const UNKNOWN: &'static str = "Unknown slash command.";

    #[must_use]
    pub fn slot(&self) -> String {
        Workspace::slot(&self.channel, &self.root)
    }
    /// Move the submitted command into the encrypted workspace before clearing
    /// the editor. Interrupted commands are never replayed automatically.
    pub fn hold(&self, workspace: &mut Workspace) -> bool {
        let slot = self.slot();
        if self.text.is_empty() || workspace.drafts.get(&slot) != Some(&self.text) {
            return false;
        }
        workspace.drafts.remove(&slot);
        workspace
            .unconfirmed
            .entry(slot.clone())
            .or_default()
            .push(self.text.clone());
        workspace.changed_draft(&slot);
        true
    }
    /// Return true only if a rejected command was restored to an empty editor.
    pub fn finish(&self, workspace: &mut Workspace, success: bool) -> bool {
        let slot = self.slot();
        let Some(index) = workspace
            .unconfirmed
            .get(&slot)
            .and_then(|list| list.iter().position(|v| v == &self.text))
        else {
            return false;
        };
        workspace.release_command(&slot, index, !success) && !success
    }
}
impl Workspace {
    #[must_use]
    pub fn unconfirmed_command(&self, slot: &str) -> Option<&str> {
        self.unconfirmed.get(slot)?.first().map(String::as_str)
    }
    pub fn resolve_command(&mut self, slot: &str, restore: bool) -> bool {
        self.release_command(slot, 0, restore)
    }
    fn release_command(&mut self, slot: &str, index: usize, restore: bool) -> bool {
        if restore && (self.draft(slot).is_some() || self.conflict(slot).is_some()) {
            return false;
        }
        let Some(list) = self
            .unconfirmed
            .get_mut(slot)
            .filter(|list| list.len() > index)
        else {
            return false;
        };
        let text = list.remove(index);
        if list.is_empty() {
            self.unconfirmed.remove(slot);
        }
        if restore {
            self.edit(slot, text);
            self.changed_draft(slot);
        }
        true
    }
}
#[derive(Default)]
pub struct CommandReply {
    pub message: String,
    pub redirect: String,
    pub trigger: String,
}
impl Session {
    pub(super) fn invoke(&self, job: &Invocation) -> Result<CommandReply> {
        if !self.config.enabled(Feature::Commands) {
            return Err("Commands are disabled on this server");
        }
        let request = self.request(Method::POST, "commands/execute").json(&json!({
            "team_id":job.team,"channel_id":job.channel,"root_id":job.root,"command":job.text,
        }));
        let reply = request.send().map_err(|_| "Cannot reach server")?;
        if reply.status() == reqwest::StatusCode::NOT_FOUND {
            // Other 404s (hidden channels, missing API routes) must never
            // offer to disclose the content as a public post.
            return Err(
                if reply.json::<Value>().is_ok_and(|error| {
                    error["id"] == "api.command.execute_command.not_found.app_error"
                }) {
                    Invocation::UNKNOWN
                } else {
                    "Server rejected the request"
                },
            );
        }
        let result = crate::decode_response(reply)?;
        let redirect = field(&result, "goto_location");
        Ok(CommandReply {
            trigger: field(&result, "trigger_id"),
            message: if result["response_type"] == "in_channel" {
                String::new()
            } else {
                field(&result, "text")
            },
            redirect: if crate::links::web_url(&redirect, 8192) {
                redirect
            } else {
                String::new()
            },
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::Event;
    #[test]
    fn late_ack_and_rejection_preserve_same_text_edits_and_recover_after_restart()
    -> crate::fixture::Test {
        let job = Invocation {
            channel: "channel".into(),
            root: "thread".into(),
            team: "team".into(),
            text: "/test private".into(),
        };
        let mut state = Workspace::default();
        for success in [true, false] {
            state.edit(&job.slot(), job.text.clone());
            assert!(job.hold(&mut state));
            assert!(state.draft(&job.slot()).is_none());
            assert!(state.unconfirmed_command("channel").is_none());
            state.edit(&job.slot(), job.text.clone());
            assert!(!job.finish(&mut state, success));
            assert_eq!(state.drafts[&job.slot()], job.text);
            assert_eq!(state.unconfirmed_command(&job.slot()).is_none(), success);
        }
        let mut state: Workspace = serde_json::from_slice(&serde_json::to_vec(&state)?)?;
        assert!(!state.resolve_command(&job.slot(), true));
        state.discard_draft(&job.slot());
        assert!(state.resolve_command(&job.slot(), true));
        assert_eq!(state.drafts[&job.slot()], job.text);
        assert!(job.hold(&mut state));
        assert!(job.finish(&mut state, false));
        assert_eq!(state.drafts[&job.slot()], job.text);
        assert!(!job.finish(&mut state, false));
        assert!(job.hold(&mut state));
        assert!(state.resolve_command(&job.slot(), false));
        assert!(!state.resolve_command(&job.slot(), false));
        assert!(state.draft(&job.slot()).is_none());
        Ok(())
    }
    #[test]
    fn username_nickname_and_name_word_prefixes() {
        let row = json!({"username":"rick.target-user","first_name":"Alice","last_name":"Example Person","nickname":"The Boss"});
        for term in [
            "rick", "target", "user", "ali", "exa", "person", "boss", "RICK.T",
        ] {
            assert!(Suggestion::prefix(&row, term));
        }
        for term in ["arget", "lice"] {
            assert!(!Suggestion::prefix(&row, term));
        }
        let guest = json!({"first_name":"Sam","roles":"system_guest"});
        assert_eq!(
            Suggestion::person(&guest, true).detail,
            "Sam · Guest · Outside this channel"
        );
        assert_eq!(
            Suggestion::person(&json!({"is_bot":true}), false).detail,
            "Bot"
        );
    }
    #[test]
    fn exact_range_follows_cursor_and_preserves_surrounding_text() -> Result<()> {
        let mut s = "hello @aliXce later".to_owned();
        let token = Token::at(&s, 10).ok_or("mention")?;
        assert_eq!(token.term, "ali");
        s.replace_range(token.range.clone(), &token.replacement(&s, "alice"));
        assert_eq!(s, "hello @alice later");
        let text = ":thinking_face:,";
        let emoji = Token::at(text, 6).ok_or("emoji")?;
        assert_eq!(emoji.term, "think");
        assert_eq!(&text[emoji.range.clone()], ":thinking_face:");
        assert_eq!(emoji.replacement(text, "smile"), ":smile:");
        for invalid in [
            "email@example",
            ":thinking_face:",
            "https://example",
            "hello /test",
            "~~~\n@joe",
            "`@alice",
            ":a",
            "@two words",
            "~a b",
            "a:hi",
        ] {
            assert!(Token::at(invalid, invalid.len()).is_none(), "{invalid}");
        }
        assert!(Token::at("🙂", 1).is_none());
        let international = "Hey ＠alice";
        let at = Token::at(international, international.len()).ok_or("fullwidth")?;
        assert_eq!(at.term, "alice");
        assert_eq!(at.replacement(international, "alice"), "@alice ");
        assert_eq!(Token::at("+:he", 4).ok_or("react")?.range, 1..4);
        assert_eq!(Token::at(":+1", 3).ok_or("thumb")?.term, "+1");
        assert_eq!(Token::at("@alex.s.", 3).ok_or("name")?.range, 0..7);
        let ch = Token::at("~town", 5).ok_or("channel")?;
        assert_eq!(ch.replacement("~town", "town-square"), "~town-square ");
        let slash = Token::at("/sh", 3).ok_or("command")?;
        assert_eq!(slash.replacement("/sh", "shrug"), "/shrug ");
        assert_eq!(
            Suggestion::person(&json!({"nickname":"A"}), true).detail,
            "A · Outside this channel"
        );
        Ok(())
    }
    pub fn exercise(s: &Session, team: &str, channel: &str, user: &str) -> Result<()> {
        let query = |text: &str| -> Result<Vec<Suggestion>> {
            let command = Token::at(text, text.len())
                .ok_or("completion")?
                .request(12, team, channel, "");
            let Event::Suggestions(12, items) = s.execute(command)? else {
                return Err("missing suggestions");
            };
            Ok(items)
        };
        assert!(query(&format!("@{user}"))?.iter().any(|row| row.id == s.me));
        let roster = s.mention_scope(team.into(), channel.into());
        assert!(roster.local(user).iter().any(|r| r.id == s.me));
        assert!(roster.local("chan").iter().any(|r| r.value == "channel"));
        assert!(query("~town")?.iter().any(|row| row.value == "town-square"));
        assert!(query("/shru")?.iter().any(|row| row.value == "shrug"));
        let _ = query(":murmur")?;
        let mut job = Invocation {
            team: team.into(),
            channel: channel.into(),
            root: String::new(),
            text: "/shrug Sent from Murmur".into(),
        };
        let mut state = Workspace::default();
        state.edit(channel, job.text.clone());
        assert!(matches!(
            s.execute(Command::Invoke(job.clone()))?,
            Event::Executed(_, Ok(_))
        ));
        assert!(job.hold(&mut state));
        assert!(!job.finish(&mut state, true));
        state.edit(channel, "new draft".into());
        assert!(!job.hold(&mut state));
        job.text = "/murmur_unknown_command".into();
        assert!(matches!(
            s.execute(Command::Invoke(job))?,
            Event::Executed(_, Err(Invocation::UNKNOWN))
        ));
        Ok(())
    }
}
