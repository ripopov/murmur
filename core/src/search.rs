//! Search-box terms are edited at the caret. Never send surrounding text to
//! a suggestion endpoint. Result highlighting belongs to the submitted query.
mod choices;
#[cfg(test)]
mod tests;

use crate::alerts::Keywords;
pub use choices::{Choice, Kind, Lookup};
use jiff::civil::Date;
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    From,
    In,
    On,
    Before,
    After,
    Extension,
}
impl Filter {
    pub const ALL: [Self; 6] = [
        Self::From,
        Self::In,
        Self::On,
        Self::Before,
        Self::After,
        Self::Extension,
    ];

    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::From => "from:",
            Self::In => "in:",
            Self::On => "on:",
            Self::Before => "before:",
            Self::After => "after:",
            Self::Extension => "ext:",
        }
    }
    #[must_use]
    pub const fn date(self) -> bool {
        matches!(self, Self::On | Self::Before | Self::After)
    }
    fn parse(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("channel") {
            return Some(Self::In);
        }
        Self::ALL
            .into_iter()
            .find(|f| f.prefix().trim_end_matches(':').eq_ignore_ascii_case(name))
    }
    #[must_use]
    pub fn insert(self, text: &str, selection: Range<usize>) -> Option<(String, usize)> {
        let prefix = text.get(..selection.start)?;
        let suffix = text.get(selection.end..)?;
        let mut next = prefix.to_owned();
        if !prefix.is_empty() && !prefix.ends_with(char::is_whitespace) {
            next.push(' ');
        }
        next.push_str(self.prefix());
        let index = next.len();
        if !suffix.is_empty() && !suffix.starts_with(char::is_whitespace) {
            next.push(' ');
        }
        next.push_str(suffix);
        Some((next, index))
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Token {
    pub field: Filter,
    pub term: String,
    span: Range<usize>,
}
impl Token {
    #[must_use]
    pub fn at(text: &str, caret: usize) -> Option<Self> {
        static PREFIX: LazyLock<Option<Regex>> = LazyLock::new(|| {
            Regex::new(r#"(?i)(?:^|\s)-?(from|in|channel|on|before|after|ext):\s*([^\s":]*)$"#).ok()
        });
        let before = text.get(..caret)?;
        if before.matches('"').count() % 2 == 1 {
            return None;
        }
        let capture = PREFIX.as_ref()?.captures(before)?;
        let field = Filter::parse(capture.get(1)?.as_str())?;
        let term = capture.get(2)?.as_str();
        let start = capture.get(1)?.end() + 1;
        let suffix = text.get(caret..)?;
        let end = caret + suffix.find(char::is_whitespace).unwrap_or(suffix.len());
        Some(Self {
            field,
            term: term.into(),
            span: start..end,
        })
    }

    /// Keep a suffix intact when a filter in the middle of a sentence changes.
    #[must_use]
    pub fn replace(&self, text: &str, value: &str) -> Option<(String, usize)> {
        if value.is_empty() || value.contains(char::is_whitespace) {
            return None;
        }
        let mut next = text.get(..self.span.start)?.to_owned();
        let tail = text.get(self.span.end..)?;
        next.push_str(value);
        let cursor = if tail.is_empty() {
            next.push(' ');
            next.len()
        } else {
            next.len() + tail.chars().next()?.len_utf8()
        };
        next.push_str(tail);
        Some((next, cursor))
    }
    #[must_use]
    pub fn day(&self) -> Option<Date> {
        if !self.field.date() {
            return None;
        }
        let mut parts = self.term.split('-');
        let year = parts.next()?;
        let month = parts.next()?;
        let day = parts.next()?;
        if year.len() != 4 || month.len() > 2 || day.len() > 2 || parts.next().is_some() {
            return None;
        }
        Date::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?).ok()
    }
}

pub(crate) fn highlights(terms: &str) -> Option<Keywords> {
    static WORD: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"-?"[^"]*"|[^\s"]+"#).ok());
    let mut tokens = WORD.as_ref()?.find_iter(terms);
    let mut positive = Vec::new();
    while let Some(hit) = tokens.next() {
        let text = hit.as_str();
        if let Some((key, value)) = text.trim_start_matches('-').split_once(':')
            && Filter::parse(key).is_some()
        {
            if value.is_empty() {
                tokens.next();
            }
            continue;
        }
        if text.starts_with('-') || text.len() > 256 {
            continue;
        }
        let value = text.trim_matches('"');
        let (stem, wildcard) = value
            .strip_suffix('*')
            .map_or((value, false), |s| (s, true));
        let stem = stem.trim_start_matches('*');
        if stem.is_empty() {
            continue;
        }
        let mut pattern = regex::escape(stem);
        if wildcard {
            pattern.push_str(r"[\p{L}\p{N}\p{M}_]*");
        }
        positive.push(pattern);
        if positive.len() >= 64 {
            break;
        }
    }
    positive.sort_unstable_by_key(|s| std::cmp::Reverse(s.len()));
    Keywords::patterns(&positive)
}
