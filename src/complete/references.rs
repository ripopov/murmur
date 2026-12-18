use super::{Completion, Kind, Murmur, Origin, Suggestion, Token};
use gpui_kit::Context;
use murmur_core::{
    Command, Event,
    manage::{Change, Scope},
    references::{Request, Roster},
    transfer::Id,
};

impl Completion {
    pub fn invalidate_members(&mut self) {
        self.roster = None;
        self.fetching = None;
        if self.token.as_ref().is_some_and(|t| t.kind == Kind::User) {
            self.clear();
        }
    }

    fn rank(&mut self, term: &str) {
        let term = term.to_lowercase();
        let selected = self
            .moved
            .then(|| self.suggestions.get(self.selected).map(|s| s.value.clone()))
            .flatten();
        self.suggestions.sort_by_cached_key(|row| {
            let name = row.value.to_lowercase();
            let priority = match row.origin {
                Origin::Member => 0,
                Origin::Broadcast => 2,
                Origin::Group => 1,
                Origin::Outside => 3,
                Origin::Standard => 4,
            };
            (name != term, !name.starts_with(&term), priority)
        });
        if let Some(value) = selected
            && let Some(i) = self.suggestions.iter().position(|row| row.value == value)
        {
            self.selected = i;
        }
    }

    pub(super) fn sort(&mut self) {
        if let Some(term) = self
            .token
            .as_ref()
            .filter(|t| t.kind == Kind::User)
            .map(|t| t.term.clone())
        {
            self.rank(&term);
        }
    }
}

impl Murmur {
    pub fn observe_membership(&mut self, event: &Event) {
        let changed = match event {
            Event::Access(Change::Members(scope) | Change::Removed(scope)) => Some(scope),
            Event::Access(_)
            | Event::GroupsChanged
            | Event::SignedOut
            | Event::Expired(_)
            | Event::Disconnected(_)
            | Event::Reconnected(_) => None,
            _ => return,
        };
        let reset = |v: &mut Self| {
            if changed.is_none_or(|scope| match scope {
                Scope::Team(t) => t == &v.team,
                Scope::Channel(c) => c == &v.channel,
            }) {
                v.completion.invalidate_members();
            }
        };
        self.for_panes(reset);
        reset(self);
    }

    pub(super) fn active_token(&self, cx: &Context<Self>) -> Option<Token> {
        let input = self.composer.read(cx);
        let text = input.value();
        let cursor = input.cursor();
        Token::at(&text, cursor).or_else(|| {
            self.completion
                .roster
                .as_ref()
                .filter(|r| r.current(&self.team, &self.channel))?
                .full_name(&text, cursor)
        })
    }

    pub(super) fn prepare_mentions(&mut self, token: &Token) {
        if let Some(r) = self
            .completion
            .roster
            .as_ref()
            .filter(|r| r.current(&self.team, &self.channel))
        {
            self.completion.suggestions = r.local(&token.term);
            return;
        }
        self.completion.roster = None;
        if self.completion.fetching.is_none() {
            let id = Id::new_v4();
            self.completion.fetching = Some(id);
            self.request(Command::Mentions(Request::Scope(
                id,
                self.team.clone(),
                self.channel.clone(),
            )));
        }
    }
    pub fn receive_members(&mut self, id: Id, roster: Box<Roster>, cx: &Context<Self>) {
        if self.completion.fetching != Some(id) {
            return;
        }
        self.completion.fetching = None;
        if !roster.current(&self.team, &self.channel) {
            return;
        }
        self.completion.roster = Some(roster);
        let Some(token) = self
            .completion
            .token
            .as_ref()
            .filter(|t| t.kind == Kind::User)
        else {
            // A second name may have been typed while the roster was loading.
            if self.completion.allow_name
                && self.active_token(cx).is_some_and(|t| t.term.contains(' '))
            {
                self.complete(cx);
            }
            return;
        };
        if let Some(r) = &self.completion.roster {
            let rows = r.local(&token.term);
            self.suggestions(self.completion.generation, rows);
        }
        if self.completion.sent {
            self.search_groups();
        }
    }
    pub(super) fn search_groups(&self) {
        let choices = &self.completion;
        if let Some(t) = choices.token.as_ref().filter(|t| t.kind == Kind::User)
            && let Some(r) = choices
                .roster
                .as_ref()
                .filter(|r| r.current(&self.team, &self.channel))
            && let Some(query) = r.groups(choices.generation, &t.term)
        {
            self.request(query);
        }
    }

    pub(super) fn local_channels(&self, token: &Token) -> Vec<Suggestion> {
        if self.team != self.state.team {
            return vec![];
        }
        let term = token.term.to_lowercase();
        let mut rows: Vec<_> = self
            .channels
            .iter()
            .filter(|r| {
                self.browser.members.get(&r.id).is_some_and(|m| !m.direct())
                    && !r.slug.is_empty()
                    && (r.slug.starts_with(&term)
                        || r.name
                            .to_lowercase()
                            .split_whitespace()
                            .any(|s| s.starts_with(&term)))
            })
            .map(|r| Suggestion {
                id: r.id.clone(),
                value: r.slug.clone(),
                detail: r.name.clone(),
                origin: Origin::Standard,
            })
            .collect();
        rows.sort_by_cached_key(|s| {
            (
                s.value != term,
                !s.value.starts_with(&term),
                s.value.clone(),
            )
        });
        rows.truncate(20);
        rows
    }
}
