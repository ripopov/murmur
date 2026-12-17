//! Search and saved results are references to real posts. They never imply
//! adjacency in a conversation or change the reader's channel checkpoint.
use crate::{
    Command, Post, Profile, Result, Session,
    file_search::{Hit, Kind},
    response,
};
use jiff::{Timestamp, tz::TimeZone};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashSet;

const PAGE: usize = 20;

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Collection {
    Search(String, String),
    Files(String, String, Kind),
    Mentions(crate::mentions::Filters),
    Saved,
    Pinned(String),
    Thread(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Load {
    target: Collection,
    page: u32,
    serial: u64,
    params: Option<Params>,
}

#[derive(Clone, PartialEq, Eq)]
struct Params {
    terms: String,
    offset: i32,
}
pub struct Batch {
    highlights: Option<crate::alerts::Keywords>,
    pub rows: Vec<Post>,
    pub files: Vec<Hit>,
    pub limited: bool,
    more: bool,
    params: Option<Params>,
}

/// Account-local cursor. A second request for the same query still gets its own serial.
#[derive(Default)]
pub struct Feed {
    pub highlights: Option<crate::alerts::Keywords>,
    pub rows: Vec<Post>,
    pub files: Vec<Hit>,
    pub limited: bool,
    pub query: Option<Collection>,
    serial: u64,
    page: u32,
    params: Option<Params>,
    more: bool,
    pub loading: bool,
    pub error: Option<&'static str>,
    dismissed: HashSet<String>,
}

impl Feed {
    #[must_use]
    pub const fn count(&self) -> usize {
        self.rows.len() + self.files.len()
    }
    pub fn close(&mut self) {
        *self = Self {
            serial: self.serial,
            ..Self::default()
        };
    }
    pub fn open(&mut self, target: Collection) -> Command {
        self.close();
        self.query = Some(target.clone());
        self.load(target)
    }
    fn load(&mut self, target: Collection) -> Command {
        self.serial = self.serial.wrapping_add(1);
        self.error = None;
        self.loading = true;
        self.more = false;
        Command::Collection(Load {
            target,
            serial: self.serial,
            page: self.page,
            params: self.params.clone(),
        })
    }
    #[must_use]
    pub const fn more(&self) -> bool {
        self.more
    }
    pub fn next_page(&mut self) -> Option<Command> {
        if !self.more {
            return None;
        }
        Some(self.load(self.query.clone()?))
    }
    #[must_use]
    pub fn accepts(&self, req: &Load) -> bool {
        self.loading && req.serial == self.serial && self.query.as_ref() == Some(&req.target)
    }
    /// Returns true if this response changed the active collection.
    pub fn apply(&mut self, req: &Load, result: Result<Batch>) -> bool {
        if !self.accepts(req) {
            return false;
        }
        self.loading = false;
        let batch = match result {
            Err(message) => {
                self.error = Some(message);
                self.more = true;
                return true;
            }
            Ok(batch) => batch,
        };
        let mut seen: HashSet<_> = self.rows.iter().map(|p| p.id.clone()).collect();
        seen.extend(self.dismissed.iter().cloned());
        let before = self.count();
        self.limited |= batch.limited;
        if req.page == 0 {
            self.highlights = batch.highlights;
        }
        if !batch.files.is_empty() {
            let mut ids: HashSet<_> = self.files.iter().map(|f| f.file.id.clone()).collect();
            self.files.extend(batch.files.into_iter().filter(|hit| {
                !self.dismissed.contains(&hit.post) && ids.insert(hit.file.id.clone())
            }));
            self.files
                .sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.file.id.cmp(&a.file.id)));
        }
        self.rows
            .extend(batch.rows.into_iter().filter(|p| seen.insert(p.id.clone())));
        self.params = batch.params;
        // A legacy database search may ignore both pagination parameters.
        self.more = batch.more && self.count() > before;
        self.page = req.page.saturating_add(1);
        if matches!(req.target, Collection::Saved) && !self.dismissed.is_empty() {
            self.adjust_offset();
        }
        if matches!(req.target, Collection::Search(..)) {
            self.rows
                .sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
        }
        true
    }
    fn adjust_offset(&mut self) {
        let pages = u32::try_from(self.rows.len() / PAGE).unwrap_or(u32::MAX);
        self.page = self.page.min(pages);
    }
    pub fn remove(&mut self, id: &str) {
        if self.query.is_none() {
            return;
        }
        self.dismissed.insert(id.to_owned());
        self.rows.retain(|p| p.id != id);
        self.files.retain(|hit| hit.post != id);
        // Flagged posts use offset paging. Revisit the shifted page so removing a
        // visible bookmark cannot skip the first post of the next page.
        if self.more && self.query == Some(Collection::Saved) {
            self.adjust_offset();
        }
    }
}

impl Params {
    fn new(profile: &Profile, terms: String) -> Result<Self> {
        let zone = TimeZone::get(&profile.timezone).unwrap_or_else(|_| TimeZone::system());
        let offset = zone.to_offset(Timestamp::now()).seconds();
        if terms.trim().is_empty() {
            return Err("No search terms");
        }
        Ok(Self { terms, offset })
    }
}
impl Load {
    fn parse(&self, raw: &Value, params: Option<Params>) -> Result<Batch> {
        if matches!(self.target, Collection::Files(..)) {
            let (files, count) = crate::file_search::page(raw)?;
            return Ok(Batch {
                highlights: None,
                rows: vec![],
                files,
                more: count == PAGE,
                params,
                limited: raw["first_inaccessible_file_time"]
                    .as_i64()
                    .is_some_and(|t| t > 0),
            });
        }
        let posts = raw["posts"].as_object().ok_or("Malformed results")?;
        let order = raw["order"].as_array().filter(|o| !o.is_empty());
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        if let Some(keys) = order {
            ids.extend(keys.iter().filter_map(Value::as_str));
        } else {
            ids.extend(posts.keys().map(String::as_str));
        }
        let count = ids.len();
        let mut rows: Vec<_> = ids
            .into_iter()
            .filter(|id| !id.is_empty() && seen.insert(*id))
            .filter_map(|id| posts.get(id).filter(|post| post["id"] == id))
            .map(Post::parse)
            .filter(|p| !p.channel.is_empty())
            .collect();
        if matches!(self.target, Collection::Thread(_)) {
            rows.sort_by_key(|r| r.time);
        } else if order.is_none() || matches!(self.target, Collection::Pinned(_)) {
            rows.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
        }
        let more = matches!(
            self.target,
            Collection::Search(..) | Collection::Mentions(_) | Collection::Saved
        ) && count == PAGE;
        Ok(Batch {
            highlights: match &self.target {
                Collection::Search(_, text) if self.page == 0 => crate::search::highlights(text),
                _ => None,
            },
            rows,
            files: vec![],
            limited: raw["first_inaccessible_post_time"]
                .as_i64()
                .is_some_and(|t| t > 0),
            more,
            params,
        })
    }
}

impl Session {
    fn search_params(&self, request: &Load) -> Result<Option<Params>> {
        if let Some(params) = &request.params {
            return Ok(Some(params.clone()));
        }
        // users/ids omits private notification settings even for the current user.
        let profile = Profile::parse(&response(self.get("users/me"))?);
        if profile.id != self.me {
            return Err("Could not load your search settings");
        }
        let terms = match &request.target {
            Collection::Search(_, terms) => terms.clone(),
            Collection::Files(_, terms, kind) => kind.terms(terms),
            Collection::Mentions(f) => self.mentions(&profile, f)?,
            _ => return Err("Expected message search"),
        };
        if terms.is_empty() {
            return Ok(None);
        }
        Params::new(&profile, terms).map(Some)
    }
    pub(super) fn collection(&self, request: &Load) -> Result<Batch> {
        let page = request.page;
        let mut params = None;
        let builder = match &request.target {
            Collection::Search(..) | Collection::Mentions(_) | Collection::Files(..) => {
                let (team, kind) = match &request.target {
                    Collection::Search(team, _)
                    | Collection::Mentions(crate::mentions::Filters { team, .. }) => {
                        (team, "posts")
                    }
                    Collection::Files(team, _, _) => {
                        if !self.config.enabled(crate::Feature::FileSearch)
                            || !self.config.enabled(crate::Feature::Uploads)
                        {
                            return Err("File search is disabled on this server");
                        }
                        (team, "files")
                    }
                    _ => return Err("Expected search"),
                };
                let path = if team.is_empty() {
                    format!("{kind}/search")
                } else if crate::quote::safe_id(team) {
                    format!("teams/{team}/{kind}/search")
                } else {
                    return Err("Invalid team");
                };
                let Some(p) = self.search_params(request)? else {
                    return Ok(Batch {
                        highlights: None,
                        rows: vec![],
                        files: vec![],
                        limited: false,
                        more: false,
                        params: None,
                    });
                };
                let body = json!({"terms":p.terms,"is_or_search":matches!(request.target, Collection::Mentions(_)),
                    "include_deleted_channels":true, "time_zone_offset":p.offset,
                    "page":page,"per_page":PAGE});
                params = Some(p);
                self.request(Method::POST, &path).json(&body)
            }
            Collection::Saved => self.get(&format!(
                "users/me/posts/flagged?page={page}&per_page={PAGE}"
            )),
            Collection::Pinned(id) => self.get(&format!("channels/{id}/pinned")),
            Collection::Thread(id) => self.get(&format!("posts/{id}/thread")),
        };
        request.parse(&response(builder)?, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Event,
        fixture::{self, Exchange, Test},
    };

    fn load(command: Command) -> Result<Load> {
        if let Command::Collection(q) = command {
            Ok(q)
        } else {
            Err("Expected collection")
        }
    }
    fn page(base: usize, n: usize) -> Value {
        let keys: Vec<_> = (base..base + n).map(|i| format!("id{i}")).collect();
        let mut v = json!({"order":keys, "posts":{}});
        for (i, key) in keys.iter().enumerate() {
            v["posts"][key] =
                json!({"id": key, "channel_id":"c", "create_at":base+i,"message":key});
        }
        v
    }

    #[test]
    fn personal_keys_follow_profile_and_exclude_broadcasts() {
        for flag in [json!("true"), json!(true)] {
            let p = Profile::parse(
                &json!({"username":"alice","first_name":"Alice","notify_props":{"mention_keys":" custom-hyphen, @channel,@here,@all,,@alice,custom-hyphen", "first_name":flag}}),
            );
            assert_eq!(p.mention_terms(), r#""custom-hyphen" "@alice" "Alice""#);
        }
        let p = Profile::parse(
            &json!({"username":"alice","first_name":"Alice","notify_props":{"first_name":"false"}}),
        );
        assert_eq!(p.mention_terms(), r#""@alice""#);
        assert!(Params::new(&Profile::default(), String::new()).is_err());
    }
    #[test]
    fn scoped_paging_uses_same_timezone_and_terms_even_during_live_traffic() -> Test {
        let user = json!({"id":"reader","username":"amy","timezone":{"useAutomaticTimezone":false,"manualTimezone":"Asia/Tokyo"},
            "notify_props":{"mention_keys":"day-one,@all"}});
        let search = |n, body| {
            Exchange::new("POST","posts/search",body)
            .expect(json!({"terms":r#""day-one" "@amy""#,"is_or_search":true,"include_deleted_channels":true,
                "time_zone_offset":32400,"page":n,"per_page":20}))
        };
        fixture::run(
            vec![
                Exchange::new("GET", "users/me", user),
                search(0, page(0, PAGE)),
                search(1, page(PAGE - 1, 4)),
            ],
            |session| {
                let mut feed = Feed::default();
                let first = feed.open(Collection::Mentions(crate::mentions::Filters::default()));
                assert!(feed.loading && feed.next_page().is_none());
                let Event::Collection(q, b) = session.execute(first)? else {
                    return Err("Missing list".into());
                };
                assert!(feed.apply(&q, b));
                assert_eq!(feed.rows[0].body, "id0");
                assert!(feed.more());
                let cmd = feed.next_page().ok_or("Missing page")?;
                let Event::Collection(q, b) = session.execute(cmd)? else {
                    return Err("Missing continuation".into());
                };
                assert!(feed.apply(&q, b));
                assert_eq!(feed.rows.len(), PAGE + 3);
                assert!(!feed.more());
                Ok(())
            },
        )
    }

    #[test]
    fn retry_reopen_and_stale_answers() -> Result<()> {
        let mut feed = Feed::default();
        let old = load(feed.open(Collection::Saved))?;
        let current = load(feed.open(Collection::Saved))?;
        assert!(!feed.apply(&old, Err("stale")));
        assert!(feed.apply(&current, Err("failed")));
        assert_eq!(feed.error, Some("failed"));
        let retry = load(feed.next_page().ok_or("no retry")?)?;
        assert_eq!(retry.page, 0);
        assert!(feed.apply(&retry, retry.parse(&page(0, PAGE), None)));
        assert!(feed.error.is_none());
        feed.remove("id3");
        let shifted = load(feed.next_page().ok_or("missing shifted page")?)?;
        assert_eq!(shifted.page, 0);
        let mut changed = page(0, PAGE + 1);
        changed["order"].as_array_mut().ok_or("order")?.remove(3);
        assert!(feed.apply(&shifted, shifted.parse(&changed, None)));
        assert!(feed.rows.iter().all(|p| p.id != "id3"));
        assert_eq!(feed.rows.len(), PAGE);
        let next = load(feed.next_page().ok_or("missing next")?)?;
        assert_eq!(next.page, 1);
        // Older database servers can repeat the first page forever.
        assert!(feed.apply(&next, next.parse(&changed, None)));
        assert!(!feed.more());
        feed.close();
        feed.remove("id0");
        assert!(!feed.apply(&next, Err("late")));
        assert!(feed.rows.is_empty() && feed.query.is_none());
        Ok(())
    }

    #[test]
    fn search_sorting_duplicates_and_omitted_results() -> Result<()> {
        let mut feed = Feed::default();
        let request = load(feed.open(Collection::Search(String::new(), "hi".into())))?;
        let mut v = page(0, PAGE + 2);
        v["order"][0] = json!("absent");
        v["order"][1] = json!("id2");
        v["posts"]["id3"]["id"] = json!("mismatched");
        assert!(feed.apply(&request, request.parse(&v, None)));
        assert!(!feed.more());
        assert_eq!(feed.rows.len(), PAGE - 1);
        assert_eq!(feed.rows[0].id, "id21");
        let req = load(feed.open(Collection::Search("a".into(), "terms".into())))?;
        assert!(feed.apply(&req, req.parse(&page(0, PAGE), None)));
        let next = load(feed.next_page().ok_or("Missing more")?)?;
        assert!(feed.apply(&next, next.parse(&page(PAGE, 2), None)));
        assert_eq!(feed.rows[0].id, "id21");
        assert_eq!(
            feed.highlights
                .as_ref()
                .ok_or("lost query")?
                .ranges("hi terms")
                .collect::<Vec<_>>(),
            vec![3..8]
        );
        let saved = load(feed.open(Collection::Saved))?;
        assert!(feed.apply(&saved, saved.parse(&page(0, 1), None)));
        assert!(feed.highlights.is_none());
        let mut raw = page(0, 3);
        raw["order"] = Value::Null;
        assert_eq!(next.parse(&raw, None)?.rows[0].id, "id2");
        assert!(next.parse(&Value::Null, None).is_err());
        Ok(())
    }
    #[test]
    fn avoid_searching_another_account() -> Test {
        fixture::run(
            vec![Exchange::new("GET", "users/me", json!({"id":"stranger"}))],
            |session| {
                let req = load(
                    Feed::default().open(Collection::Mentions(crate::mentions::Filters::default())),
                )?;
                assert!(session.collection(&req).is_err());
                Ok(())
            },
        )
    }
}
