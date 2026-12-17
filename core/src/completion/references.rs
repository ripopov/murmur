//! A short-lived, per-editor roster. Never walk the account-wide address book
//! to suggest someone as a channel member.
use super::{Kind, Origin, Suggestion, Token};
use crate::{
    Command, Feature, Session, field,
    groups::Group,
    manage::{Access, Query, Scope},
    quote::safe_id,
    response,
};
use crate::{Event, transfer::Id};
use serde_json::Value;
use std::time::{Duration, Instant};

const BROADCAST: [(&str, &str); 3] = [
    ("here", "Online in this channel"),
    ("channel", "Everyone in the channel"),
    ("all", "All channel members"),
];
struct Member {
    row: Suggestion,
    nickname: String,
    full_name: String,
}
fn prefix(s: &str, term: &str) -> bool {
    let lower = s.to_lowercase();
    lower.starts_with(term)
        || lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| s.starts_with(term))
}
impl Member {
    fn parse(value: &Value) -> Option<Self> {
        let row = Suggestion::person(value, false);
        (value["delete_at"].as_i64().unwrap_or_default() == 0
            && safe_id(&row.id)
            && !row.value.is_empty()
            && !BROADCAST
                .iter()
                .any(|(name, _)| row.value.eq_ignore_ascii_case(name))
            && !row
                .value
                .chars()
                .any(|c| c.is_whitespace() || c.is_control()))
        .then(|| Self {
            row,
            nickname: field(value, "nickname"),
            full_name: format!(
                "{} {}",
                field(value, "first_name"),
                field(value, "last_name")
            ),
        })
    }
    fn matches(&self, term: &str) -> bool {
        prefix(&self.row.value, term)
            || prefix(&self.full_name, term)
            || prefix(&self.nickname, term)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Directory {
    #[default]
    None,
    All,
    Associated {
        team: bool,
        channel: bool,
    },
}

pub struct Roster {
    team: String,
    channel: String,
    fetched: Instant,
    people: Vec<Member>,
    broadcast: bool,
    groups: bool,
    directory: Directory,
    show_count: bool,
}
impl Roster {
    fn new(team: String, channel: String) -> Self {
        Self {
            team,
            channel,
            fetched: Instant::now(),
            people: vec![],
            broadcast: false,
            groups: false,
            directory: Directory::None,
            show_count: false,
        }
    }
    #[must_use]
    pub fn current(&self, team: &str, channel: &str) -> bool {
        self.team == team
            && self.channel == channel
            && self.fetched.elapsed() < Duration::from_secs(120)
    }
    #[must_use]
    pub fn local(&self, term: &str) -> Vec<Suggestion> {
        let term = term.to_lowercase();
        let mut choices = Vec::new();
        if self.broadcast {
            choices.extend(
                BROADCAST
                    .into_iter()
                    .filter(|(name, _)| name.starts_with(&term))
                    .map(|(name, label)| Suggestion {
                        origin: Origin::Broadcast,
                        value: name.into(),
                        detail: label.into(),
                        id: String::new(),
                    }),
            );
        }
        let mut users = self
            .people
            .iter()
            .filter(|p| p.matches(&term))
            .collect::<Vec<_>>();
        users.sort_by_cached_key(|m| {
            let name = m.row.value.to_lowercase();
            (name != term, !name.starts_with(&term), name)
        });
        choices.extend(users.into_iter().take(25).map(|p| p.row.clone()));
        choices
    }
    /// Full names only match known members. Never transmit the message text
    /// that follows a completed mention as a second search term.
    #[must_use]
    pub fn full_name(&self, text: &str, cursor: usize) -> Option<Token> {
        let before = text.get(..cursor)?;
        let space = before
            .char_indices()
            .rev()
            .take(80)
            .find(|(_, c)| *c == ' ')?
            .0;
        if space + 1 == cursor {
            return None;
        }
        let mut token = Token::at(text, space)?;
        let rest = &before[space + 1..];
        if token.kind != Kind::User
            || token.term.is_empty()
            || !rest
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, '-' | '’' | '\''))
        {
            return None;
        }
        token.term.push(' ');
        token.term.push_str(rest);
        let term = token.term.to_lowercase();
        if !self.people.iter().any(|m| m.matches(&term)) {
            return None;
        }
        token.range.end = text.len()
            - text[cursor..]
                .trim_start_matches(|c: char| c.is_alphabetic() || c == '-')
                .len();
        Some(token)
    }
    #[must_use]
    pub fn groups(&self, ticket: u64, term: &str) -> Option<Command> {
        self.groups.then(|| {
            Command::Mentions(Request::Groups(
                ticket,
                Lookup {
                    team: self.team.clone(),
                    channel: self.channel.clone(),
                    directory: self.directory,
                    show_count: self.show_count,
                    term: term.into(),
                },
            ))
        })
    }
}

pub enum Request {
    Scope(Id, String, String),
    Groups(u64, Lookup),
}
impl Request {
    pub(crate) fn execute(self, session: &Session) -> Event {
        match self {
            Self::Scope(ticket, team, channel) => {
                Event::MentionScope(ticket, Box::new(session.mention_scope(team, channel)))
            }
            Self::Groups(ticket, lookup) => Event::Suggestions(ticket, lookup.find(session)),
        }
    }
}

impl Session {
    pub(crate) fn mention_scope(&self, team: String, channel: String) -> Roster {
        let mut roster = Roster::new(team, channel);
        if !safe_id(&roster.team) || !safe_id(&roster.channel) {
            return roster;
        }
        let scope = Scope::Channel(roster.channel.clone());
        let Ok(info) = self.inspect(&scope, &format!("channels/{}", roster.channel)) else {
            return roster;
        };
        if info.archived
            || info.access == Access::Outside
            || (info.channel() && info.team_id != roster.team)
        {
            return roster;
        }
        if let Ok(rows) = Query::default().fetch(&scope, self)
            && let Some(data) = rows.as_array()
        {
            roster.people = data.iter().take(40).filter_map(Member::parse).collect();
        }
        roster.broadcast = info.permitted("use_channel_mentions");
        roster.groups =
            self.config.enabled(Feature::GroupMentions) && info.permitted("use_group_mentions");
        if roster.groups {
            roster.show_count = info.channel()
                && info.permitted(if info.kind == "P" {
                    "manage_private_channel_members"
                } else {
                    "manage_public_channel_members"
                });
            if self.config.enabled(Feature::DirectoryGroups) {
                let team = response(self.get(&format!("teams/{}", roster.team))).ok();
                if let Some(t) = team.filter(|t| t["id"] == roster.team && t["delete_at"] == 0) {
                    let team = t["group_constrained"] == true;
                    roster.directory = if info.grouped || team {
                        Directory::Associated {
                            team,
                            channel: info.grouped,
                        }
                    } else {
                        Directory::All
                    };
                }
            }
        }
        roster
    }
}

pub struct Lookup {
    team: String,
    channel: String,
    term: String,
    directory: Directory,
    show_count: bool,
}
impl Lookup {
    fn page(&self, session: &Session, path: &str, associated: bool, choices: &mut Vec<Suggestion>) {
        let mut request = session.get(path).query(&[
            ("q", self.term.as_str()),
            ("filter_allow_reference", "true"),
            ("page", "0"),
            ("per_page", "60"),
            ("include_member_count", "true"),
        ]);
        if self.show_count && !associated {
            request = request.query(&[("include_channel_member_count", &self.channel)]);
        }
        let Ok(rows) = response(request) else {
            return;
        };
        let Some(data) = (if associated {
            rows["groups"].as_array()
        } else {
            rows.as_array()
        }) else {
            return;
        };
        let term = self.term.to_lowercase();
        for group in data.iter().take(60).filter_map(Group::parse) {
            let visible = if group.custom() {
                !associated && session.config.enabled(Feature::CustomGroups)
            } else {
                associated || self.directory == Directory::All
            };
            if !visible
                || !group.references
                || !prefix(&group.name, &term) && !prefix(&group.display, &term)
                || choices
                    .iter()
                    .any(|s| s.id == group.id || group.name.eq_ignore_ascii_case(&s.value))
            {
                continue;
            }
            let count = match (group.here, group.count) {
                (Some(n), Some(total)) => format!(" · {n} of {total} in channel"),
                (_, Some(1)) => " · 1 member".into(),
                (_, Some(total)) => format!(" · {total} members"),
                _ => String::new(),
            };
            choices.push(Suggestion {
                id: group.id,
                value: group.name,
                detail: format!("{}{count}", group.display),
                origin: Origin::Group,
            });
        }
    }
    pub(crate) fn find(&self, session: &Session) -> Vec<Suggestion> {
        let mut choices = vec![];
        if session.config.enabled(Feature::CustomGroups) || self.directory == Directory::All {
            self.page(session, "groups", false, &mut choices);
        }
        if let Directory::Associated { team, channel } = self.directory {
            if channel {
                self.page(
                    session,
                    &format!("channels/{}/groups", self.channel),
                    true,
                    &mut choices,
                );
            }
            if team {
                self.page(
                    session,
                    &format!("teams/{}/groups", self.team),
                    true,
                    &mut choices,
                );
            }
        }
        choices.sort_by_cached_key(|m| (m.value != self.term, m.value.clone()));
        choices.truncate(20);
        choices
    }
}
#[cfg(test)]
mod tests;
