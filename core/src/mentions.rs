//! Server-authoritative Recent Mentions. Keep modifiers outside of quoted
//! keywords, and never search with just a channel or date filter.
use crate::{Feature, Profile, Result, Session, field, response};
use jiff::{Timestamp, ToSpan, tz::TimeZone};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Direct,
    Keyword,
    Group,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DateRange {
    #[default]
    Any,
    Today,
    Week,
}

#[derive(Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Filters {
    pub team: String,
    pub channels: BTreeSet<String>,
    pub kinds: BTreeSet<Kind>,
    pub date: DateRange,
}
fn valid(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric())
}
fn quote(keys: &[&str]) -> String {
    keys.iter()
        .map(|key| format!("\"{}\"", key.replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(" ")
}
impl Profile {
    #[must_use]
    pub fn mention_terms(&self) -> String {
        Filters::default().keys(self, &[])
    }
}
impl Filters {
    pub fn team(&mut self, team: String) {
        if self.team != team {
            self.team = team;
            self.channels.clear();
        }
    }
    #[must_use]
    pub fn count(&self) -> usize {
        self.channels.len()
            + self.kinds.len()
            + usize::from(!self.team.is_empty())
            + usize::from(self.date != DateRange::Any)
    }
    #[must_use]
    pub fn accepts(&self, kind: Kind) -> bool {
        self.kinds.is_empty() || self.kinds.contains(&kind)
    }
    fn keys(&self, profile: &Profile, groups: &[String]) -> String {
        let handle = format!("@{}", profile.username);
        let first = profile
            .alerts
            .mentions
            .mention_first
            .then_some(profile.details.first.as_str());
        let direct = (!profile.username.is_empty()).then_some(handle.as_str());
        let mut keys = vec![];
        for raw in profile
            .alerts
            .mentions
            .mention_keys
            .split(',')
            .chain(first)
            .chain(direct)
        {
            let key = raw.trim();
            let kind = if key == handle {
                Kind::Direct
            } else {
                Kind::Keyword
            };
            if self.accepts(kind)
                && !key.is_empty()
                && !matches!(key, "@channel" | "@all" | "@here")
                && !keys.contains(&key)
            {
                keys.push(key);
            }
        }
        if self.accepts(Kind::Group) {
            for name in groups {
                let key = name.as_str();
                if !matches!(key, "@channel" | "@all" | "@here") && !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        quote(&keys)
    }
    fn terms(&self, profile: &Profile, groups: &[String], now: Timestamp) -> Result<String> {
        if (!self.team.is_empty() && !valid(&self.team))
            || !self.channels.iter().all(|id| valid(id))
        {
            return Err("Invalid mention filter");
        }
        let keys = self.keys(profile, groups);
        if keys.is_empty() {
            return Ok(keys);
        }
        let mut parts = vec![keys];
        parts.extend(self.channels.iter().map(|id| format!("in:{id}")));
        let tz = TimeZone::get(&profile.timezone).unwrap_or_else(|_| TimeZone::system());
        let date = now.to_zoned(tz).date();
        match self.date {
            DateRange::Today => parts.push(format!("on:{date}")),
            DateRange::Week => {
                let start = date
                    .checked_sub(7.days())
                    .map_err(|_| "Invalid date range")?;
                parts.push(format!("after:{start}"));
            }
            DateRange::Any => {}
        }
        Ok(parts.join(" "))
    }
}
impl Session {
    pub(super) fn mentions(&self, profile: &Profile, q: &Filters) -> Result<String> {
        let mut groups = Vec::new();
        if self.config.enabled(Feature::GroupMentions) && q.accepts(Kind::Group) {
            let raw = response(self.get("users/me/groups"));
            if raw.is_err() && q.kinds.len() == 1 {
                return Err("Could not load your groups");
            }
            if let Some(rows) = raw.as_ref().ok().and_then(serde_json::Value::as_array) {
                for g in rows {
                    let name = field(g, "name");
                    if g["allow_reference"] == true && g["delete_at"] == 0 && !name.is_empty() {
                        groups.push(format!("@{name}"));
                    }
                }
            }
        }
        q.terms(profile, &groups, Timestamp::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Capabilities, Collection, Command, Event,
        collections::Feed,
        fixture::{self, Exchange, Test},
    };
    use serde_json::json;
    #[test]
    fn only_query_matching_keys_and_safely_quote_modifiers() -> Test {
        let now: Timestamp = "2026-03-01T22:30:00Z".parse()?;
        let profile = Profile::parse(
            &json!({"username":"alex","notify_props":{"mention_keys":"@all,@alex,on:call,year-end"},"timezone":{"automaticTimezone":"Asia/Tokyo"}}),
        );
        let mut f = Filters::default();
        assert_eq!(f.count(), 0);
        f.date = DateRange::Today;
        f.channels.extend(["c1".into(), "c2".into()]);
        f.kinds.insert(Kind::Keyword);
        assert_eq!(
            f.terms(&profile, &[], now)?,
            r#""on:call" "year-end" in:c1 in:c2 on:2026-03-02"#
        );
        f.kinds.clear();
        f.kinds.insert(Kind::Group);
        assert_eq!(f.terms(&profile, &[], now)?, "");
        f.team("t".into());
        assert_eq!(f.count(), 3);
        assert!(f.channels.is_empty());
        f.channels.insert("one".into());
        f.team("t".into());
        f.date = DateRange::Week;
        f.kinds.insert(Kind::Direct);
        assert_eq!(
            f.terms(&profile, &["@review".into(), "@review".into()], now)?,
            r#""@alex" "@review" in:one after:2026-02-23"#
        );
        f.channels.insert("a in:secret".into());
        assert!(f.terms(&profile, &[], now).is_err());
        Ok(())
    }
    #[test]
    fn active_mentionable_groups_and_empty_keywords() -> Test {
        let user = || {
            Exchange::new(
                "GET",
                "users/me",
                json!({"id":"reader","username":"amy","timezone":{"automaticTimezone":"UTC"}}),
            )
        };
        fixture::run(vec![user(),user(),
            Exchange::new("GET","users/me/groups",json!([
                {"name":"live","allow_reference":true,"delete_at":0},
                {"name":"archived","allow_reference":true,"delete_at":2},
                {"name":"secret","allow_reference":false,"delete_at":0}
            ])),
            Exchange::new("POST","teams/t/posts/search",json!({"order":[],"posts":{}})).expect(json!({
                "terms":"\"@live\" in:c","is_or_search":true,"time_zone_offset":0,"page":0,"per_page":20,"include_deleted_channels":true
            })),user(),Exchange::new("GET","users/me/groups",json!({})).status(403)],|s|{
            s.config=Capabilities::parse(&json!({"EnableCustomGroups":"true"}),"");
            let run=|kind|->Result<bool>{
                let mut f=Filters::default();
                f.team("t".to_owned());
                f.channels.insert("c".into());
                f.kinds.insert(kind);
                let cmd=Feed::default().open(Collection::Mentions(f));
                let Command::Collection(q)=cmd else{return Err("Wrong command");};
                let Event::Collection(_,res)=s.execute(Command::Collection(q))? else{return Err("Wrong response");};
                Ok(res?.rows.is_empty())
            };
            assert!(run(Kind::Keyword)?);
            assert!(run(Kind::Group)?);
            assert!(run(Kind::Group).is_err());
            Ok(())
        })
    }
}
