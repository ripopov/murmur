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
    /// Locate literal @mentions in ordinary Markdown text without touching
    /// code, links, images, HTML, escaped names or notification delivery.
    #[must_use]
    pub fn mentions(&self, source: &str) -> Vec<Range<usize>> {
        let mut spans = Vec::new();
        if source.len() > 65_536 || !source.contains('@') || !self.0.is_match(source) {
            return spans;
        }
        super::incoming::visit_message(source, |node| {
            let Some(pos) = &node.position else { return };
            let start = pos.start.offset;
            let Some(raw) = source.get(start..pos.end.offset) else {
                return;
            };
            if !raw.contains('@') || spans.len() >= 128 {
                return;
            }
            for range in self.ranges(raw) {
                let name = &raw[range.clone()];
                if !name.starts_with('@')
                    || !(2..=65).contains(&name.len())
                    || !name[1..]
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
                    || raw[..range.start]
                        .bytes()
                        .rev()
                        .take_while(|c| *c == b'\\')
                        .count()
                        % 2
                        == 1
                {
                    continue;
                }
                spans.push(start + range.start..start + range.end);
                if spans.len() >= 128 {
                    break;
                }
            }
        });
        spans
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
    fn mention_spans_are_bounded_plain_text_offsets() -> crate::Result<()> {
        let words = Keywords::patterns(&["@alex".into(), "@team".into(), "orbit".into()])
            .ok_or("missing")?;
        let source = "✨ **@Alex** @team and orbit @alex-b @alex.dev \\@alex [@alex](https://a) ![@alex](x) a@alex `@alex`\n\n```\n@alex\n```";
        let spans = words.mentions(source);
        assert_eq!(
            spans.iter().map(|r| &source[r.clone()]).collect::<Vec<_>>(),
            ["@Alex", "@team"]
        );
        for quiet in [
            "plain",
            "@person",
            "<https://a/@alex>",
            "    @alex",
            "[@alex][id]\n\n[id]: https://example.com",
        ] {
            assert_eq!(words.mentions(quiet), Vec::<Range<usize>>::new());
        }
        assert_eq!(words.mentions(&"@alex ".repeat(140)).len(), 128);
        assert_eq!(
            words.mentions(&"@alex ".repeat(12000)),
            Vec::<Range<usize>>::new()
        );
        Ok(())
    }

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
