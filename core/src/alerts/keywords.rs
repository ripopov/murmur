//! Match the rendered text, with literal account preferences. The regular
//! expressions are compiled once per private profile on the session worker.
use crate::Profile;
use regex::{Regex, RegexBuilder};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone)]
pub struct Keywords(Arc<Regex>);

impl Keywords {
    pub(crate) fn compile(profile: &Profile) -> Option<Self> {
        let options = &profile.alerts.mentions;
        let mut words = options
            .mention_keys
            .split(',')
            .chain(options.highlights.split(','))
            .map(str::trim)
            .filter(|word| !word.is_empty() && word.len() <= 256)
            .take(128)
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        if !profile.username.is_empty() {
            words.push(format!("@{}", profile.username));
        }
        if options.channel {
            words.extend(["@all", "@here", "@channel"].map(str::to_owned));
        }
        words.sort_unstable_by_key(|s| std::cmp::Reverse(s.len()));
        let mut names: Vec<_> = words.into_iter().map(|name| regex::escape(&name)).collect();
        if options.mention_first && !profile.details.first.is_empty() {
            names.push(format!("(?-i:{})", regex::escape(&profile.details.first)));
        }
        Self::patterns(&names)
    }
    pub(crate) fn patterns(names: &[String]) -> Option<Self> {
        if names.is_empty() {
            return None;
        }
        let re = RegexBuilder::new(&names.join("|"))
            .case_insensitive(true)
            .size_limit(1024 * 1024)
            .build()
            .ok()?;
        Some(Self(Arc::new(re)))
    }
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.as_str() == other.0.as_str()
    }
    pub fn ranges<'a>(&'a self, text: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        self.0
            .find_iter(text)
            .filter(move |m| super::incoming::complete_word(text, m.range()))
            .map(|m| m.range())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn literal_and_unicode_word_ranges() -> crate::Result<()> {
        let me = Profile::parse(
            &json!({"username":"alex","first_name":"Ada","notify_props":{
            "first_name":"true","mention_keys":"Plan,test message","highlight_keys":"[1],привет,こんにちは,안녕하세요,你好,test,++"}}),
        );
        let words = Keywords::compile(&me).ok_or("missing")?;
        let text = "Ada ada @Alex.dev @alex, @channel @allied @here planning Plan. TEST message [1] Привет こんにちは 안녕하세요 你好 test ++";
        assert_eq!(
            words.ranges(text).map(|r| &text[r]).collect::<Vec<_>>(),
            [
                "Ada",
                "@alex",
                "@channel",
                "@here",
                "Plan",
                "TEST message",
                "[1]",
                "Привет",
                "こんにちは",
                "안녕하세요",
                "你好",
                "test",
                "++"
            ]
        );
        assert!(words.same(&words.clone()));
        assert!(Keywords::compile(&Profile::default()).is_none());
        Ok(())
    }
}
