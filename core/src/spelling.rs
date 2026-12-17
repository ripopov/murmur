//! Offline spelling. The process shares only read-only language dictionaries.
//! Settings, ignored words, suggestions and the draft belong to the caller.
mod catalog;
#[cfg(test)]
mod tests;
mod words;

use crate::Result;
use catalog::{Catalog, Checker};
use lru::LruCache;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    num::NonZeroUsize,
    ops::Range,
    rc::Rc,
    sync::{OnceLock, mpsc},
};
pub use words::ranges;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub languages: Vec<String>,
    personal: BTreeSet<String>,
    #[serde(skip)]
    ignored: BTreeSet<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            languages: Vec::new(),
            personal: BTreeSet::new(),
            ignored: BTreeSet::new(),
        }
    }
}
fn normalize(tag: &str) -> String {
    tag.replace('_', "-").to_ascii_lowercase()
}
fn base(tag: &str) -> &str {
    tag.split_once('-').map_or(tag, |(l, _)| l)
}

impl Settings {
    /// An empty preference tracks the system language and the two
    /// `MatterLeast` fallbacks. An explicit selection never substitutes a region.
    #[must_use]
    pub fn selected(&self, available: &[String]) -> Vec<String> {
        let mut wanted = self.languages.clone();
        if wanted.is_empty() {
            wanted.extend(sys_locale::get_locale());
            wanted.extend(["en_US".into(), "ru_RU".into()]);
        }
        let mut result = Vec::new();
        for locale in &wanted {
            let tag = normalize(locale);
            let exact = available.iter().find(|l| normalize(l) == tag);
            let item = if self.languages.is_empty() {
                exact.or_else(|| available.iter().find(|l| base(&normalize(l)) == base(&tag)))
            } else {
                exact
            };
            if let Some(item) = item
                && !result.contains(item)
            {
                result.push(item.clone());
            }
        }
        result
    }
    pub fn toggle(&mut self, language: &str, available: &[String]) {
        if !available.iter().any(|l| l == language) {
            return;
        }
        let mut next = self.selected(available);
        if next.iter().any(|l| l == language) {
            next.retain(|l| l != language);
            if next.is_empty() {
                self.enabled = false;
                self.languages = vec![language.into()];
                return;
            }
        } else {
            next.push(language.to_owned());
        }
        self.enabled = true;
        self.languages = next;
    }
    pub fn remember(&mut self, word: &str, permanent: bool) {
        if !words::valid(word) {
            return;
        }
        let word = word.to_lowercase();
        if permanent {
            self.ignored.remove(&word);
            self.personal.insert(word);
        } else {
            self.ignored.insert(word);
        }
    }
    pub fn forget(&mut self, word: &str) {
        let key = word.to_lowercase();
        self.personal.remove(&key);
        self.ignored.remove(&key);
    }
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        let key = word.to_lowercase();
        self.personal.contains(&key) || self.ignored.contains(&key)
    }
    #[must_use]
    pub const fn personal(&self) -> &BTreeSet<String> {
        &self.personal
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Miss {
    pub range: Range<usize>,
    pub word: String,
}

#[derive(Default)]
pub struct Report {
    pub available: Vec<String>,
    pub active: Vec<String>,
    pub misses: Vec<Miss>,
}
impl Report {
    #[must_use]
    pub fn at(&self, index: usize) -> Option<&Miss> {
        let i = self.misses.partition_point(|m| m.range.end <= index);
        self.misses.get(i).filter(|m| m.range.contains(&index))
    }
}

struct Engine {
    catalog: Catalog,
    cache: LruCache<String, Option<Rc<Checker>>>,
}
impl Engine {
    fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            cache: LruCache::new(NonZeroUsize::new(6).expect("positive dictionary cache size")),
        }
    }
    fn dictionary(&mut self, key: &str) -> Option<Rc<Checker>> {
        let catalog = &self.catalog;
        self.cache
            .get_or_insert_ref(key, || catalog.open(key).map(Rc::new))
            .clone()
    }
    fn evaluate(&mut self, settings: &Settings, source: &str) -> Report {
        let mut report = Report {
            available: self.catalog.languages(),
            ..Report::default()
        };
        if !settings.enabled || source.is_empty() {
            return report;
        }
        let mut dictionaries = Vec::new();
        for tag in settings.selected(&report.available) {
            if let Some(dict) = self.dictionary(&tag) {
                dictionaries.push(dict);
                report.active.push(tag);
            }
        }
        if dictionaries.is_empty() {
            return report;
        }
        let mut known = HashMap::new();
        for range in ranges(source) {
            let word = &source[range.clone()];
            let accepted = known.entry(word).or_insert_with(|| {
                settings.contains(word) || dictionaries.iter().any(|dict| dict.accepts(word))
            });
            if !*accepted {
                report.misses.push(Miss {
                    range,
                    word: word.to_owned(),
                });
            }
        }
        report
    }
    fn corrections(&mut self, languages: &[String], word: &str) -> Vec<String> {
        let mut result = Vec::new();
        if !words::valid(word) {
            return result;
        }
        for key in languages {
            if let Some(dict) = self.dictionary(key) {
                for text in dict.suggest(word) {
                    if !text.is_empty()
                        && !text.chars().any(char::is_control)
                        && text != word
                        && !result.contains(&text)
                    {
                        result.push(text);
                        if result.len() == 6 {
                            return result;
                        }
                    }
                }
            }
        }
        result
    }
}

// Native Windows checkers are thread-affine. Never construct or call them on
// the UI thread, and drop superseded jobs before doing a dictionary lookup.
type Job = Box<dyn FnOnce(&mut Engine) + Send>;
const UNAVAILABLE: &str = "Spelling service unavailable";
async fn dispatch<T: Send + 'static>(
    work: impl FnOnce(&mut Engine) -> T + Send + 'static,
) -> Result<T> {
    static TASKS: OnceLock<Option<mpsc::Sender<Job>>> = OnceLock::new();
    let queue = TASKS
        .get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            std::thread::Builder::new()
                .name("murmur-spelling".into())
                .spawn(move || {
                    let mut engine = Engine::new(Catalog::discover());
                    for job in rx {
                        job(&mut engine);
                    }
                })
                .ok()?;
            Some(tx)
        })
        .as_ref()
        .ok_or(UNAVAILABLE)?;
    let (tx, rx) = async_channel::bounded(1);
    queue
        .send(Box::new(move |engine| {
            if !tx.is_closed() {
                let _ = tx.try_send(work(engine));
            }
        }))
        .map_err(|_| UNAVAILABLE)?;
    rx.recv().await.map_err(|_| UNAVAILABLE)
}

/// # Errors
/// Returns an error when the local worker is unavailable.
pub async fn check(settings: Settings, source: String) -> Result<Report> {
    dispatch(move |engine| engine.evaluate(&settings, &source)).await
}
/// # Errors
/// Returns an error when the local worker is unavailable.
pub async fn suggest(active: Vec<String>, word: String) -> Result<Vec<String>> {
    dispatch(move |engine| engine.corrections(&active, &word)).await
}
