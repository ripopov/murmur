use super::*;
use crate::fixture::Test;
use std::fs;

fn words(source: &str) -> Vec<&str> {
    ranges(source).into_iter().map(|r| &source[r]).collect()
}
#[test]
fn utf8_bytes_identify_unicode_words_and_hyphens() {
    let text = "Hello мир typo";
    assert_eq!(ranges(text), [0..5, 6..12, 13..17]);
    assert_eq!(
        words("🫑 école cafe\u{301} — l’amour don't co-operate 28 R2D2 code_point"),
        ["école", "cafe\u{301}", "l’amour", "don't", "co-operate"]
    );
    assert_eq!(ranges("").len(), 0);
}
#[test]
fn chat_syntax_and_code_do_not_become_misspellings() {
    assert_eq!(
        words("Hello ~channel @contact :bad_emoji: \u{60}code\u{60} https://web.site"),
        ["Hello"]
    );
    let source = "wrold \u{60}incorrect\u{60} https://example.org/incorrect @someone :custom_emoji: [label](https://example.org/wrong) finish";
    assert_eq!(words(source), ["wrold", "label", "finish"]);
    assert_eq!(
        words(
            "/plan A ~release-day hello@company.org @first.last www.example.org :+1: **bold**\n\n[words][ref]\n\n[ref]: https://example.test/a"
        ),
        ["A", "bold", "words"]
    );
    assert_eq!(
        words(
            "Outside\n\u{60}\u{60}\u{60}rust\nfn mispelled() {}\n\u{60}\u{60}\u{60}\nAfter\n\n    not text\n\nEnd \u{60}unfinished code\nNew line"
        ),
        ["Outside", "After", "End", "New", "line"]
    );
    assert_eq!(
        words("first &amp; second <https://server.example.test/demo>"),
        ["first", "second"]
    );
}
fn engine() -> std::result::Result<Engine, Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let put = |name: &str, data: &[u8]| fs::write(dir.path().join(name), data);
    put(
        "en_US.aff",
        b"SET UTF-8\nTRY esiarntoludcgyphm\nSFX S Y 1\nSFX S 0 s .\n",
    )?;
    put(
        "en_US.dic",
        b"6\nhello\nworld\nword/S\nfriend\ntry\ncorrect\n",
    )?;
    put("fr.aff", b"SET ISO8859-1\nTRY acfe\n")?;
    put("fr.dic", b"2\nbonjour\ncaf\xe9\n")?;
    put("broken.aff", b"SET UTF-8\n")?;
    put("broken.dic", b"2\n\xff\n")?;
    put("incomplete.dic", b"1\nword\n")?;
    put("bad locale.aff", b"")?;
    put("bad locale.dic", b"")?;
    let mut catalog = Catalog::default();
    catalog.scan(&dir.path().join("missing"));
    catalog.scan(std::path::Path::new("relative/path"));
    catalog.scan(dir.path());
    assert_eq!(catalog.languages(), ["broken", "en_US", "fr"]);
    let mut engine = Engine::new(catalog);
    assert!(engine.dictionary("broken").is_none());
    assert!(engine.dictionary("en_US").is_some());
    assert!(engine.dictionary("fr").is_some());
    Ok(engine)
}

#[test]
fn real_dictionaries_check_each_word_across_languages() -> Test {
    let mut checker = engine()?;
    let mut options = Settings::default();
    let installed = checker.catalog.languages();
    assert!(
        options
            .selected(&installed)
            .iter()
            .any(|tag| tag == "en_US")
    );
    options.languages = vec![
        "en-US".into(),
        "missing".into(),
        "fr".into(),
        "broken".into(),
    ];
    let text = "hello wrold words café bonjour wrold";
    let result = checker.evaluate(&options, text);
    assert_eq!(result.active, ["en_US", "fr"]);
    assert_eq!(result.misses.len(), 2);
    assert_eq!(result.at(6).map(|m| m.word.as_str()), Some("wrold"));
    assert_eq!(result.at(10), result.misses.first());
    assert!(result.at(11).is_none());
    assert!(result.at(text.len()).is_none());
    let choices = checker.corrections(&result.active, "wrold");
    assert!(choices.iter().any(|s| s == "world"), "{choices:?}");
    assert_eq!(checker.corrections(&result.active, "bad input").len(), 0);
    options.remember("Wrold", false);
    assert_eq!(checker.evaluate(&options, text).misses.len(), 0);
    options.languages = vec!["broken".into()];
    let no_dictionary = checker.evaluate(&options, "word");
    assert!(no_dictionary.active.is_empty() && no_dictionary.misses.is_empty());
    Ok(())
}

#[test]
fn preferences_are_account_local_and_ignores_are_not_persistent() -> Test {
    let mut options = Settings::default();
    let available = vec!["en_GB".into(), "it".into()];
    assert!(options.selected(&available).contains(&"en_GB".to_owned()));
    options.languages = vec!["en-GB".into()];
    options.toggle("it", &available);
    assert_eq!(options.languages, available);
    options.toggle("missing", &available);
    options.toggle("en_GB", &available);
    assert_eq!(options.languages, ["it"]);
    options.toggle("it", &available);
    assert!(!options.enabled);
    options.remember("murmur", true);
    options.remember("channel", false);
    options.remember("no spaces", true);
    assert!(options.contains("MURMUR") && options.contains("channel"));
    assert!(!Settings::default().contains("murmur"));
    let mut saved: Settings = serde_json::from_slice(&serde_json::to_vec(&options)?)?;
    assert_eq!(saved.personal().len(), 1);
    assert!(!saved.contains("channel"));
    saved.forget("Murmur");
    assert!(saved.personal().is_empty());
    let mut checker = engine()?;
    assert_eq!(checker.evaluate(&options, "unknown").misses.len(), 0);
    Ok(())
}

#[test]
fn portable_dictionary_is_relative_to_the_binary_and_preserves_user_choices() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Murmur portable");
    let fallback = root.join("share/hunspell");
    fs::create_dir_all(&fallback)?;
    fs::write(fallback.join("en_US.aff"), b"SET UTF-8\n")?;
    fs::write(fallback.join("en_US.dic"), b"1\nbundled\n")?;
    let mut catalog = Catalog::default();
    catalog.scan_portable(&root.join("murmur"));
    let mut engine = Engine::new(catalog);
    let prefs = Settings {
        languages: vec!["en_US".into()],
        ..Settings::default()
    };
    let report = engine.evaluate(&prefs, "bundled local");
    assert_eq!(report.active, ["en_US"]);
    assert_eq!(report.misses[0].word, "local");
    fs::write(root.join("en_US.aff"), b"SET UTF-8\n")?;
    fs::write(root.join("en_US.dic"), b"1\nlocal\n")?;
    let mut preferred = Catalog::default();
    preferred.scan(&root);
    preferred.scan_portable(&root.join("murmur.exe"));
    let report = Engine::new(preferred).evaluate(&prefs, "bundled local");
    assert_eq!(report.misses[0].word, "bundled");
    Ok(())
}

#[test]
fn worker_does_not_require_a_system_dictionary() -> Test {
    let report = futures_lite::future::block_on(check(Settings::default(), String::new()))?;
    assert_eq!(report.active.len(), 0);
    assert_eq!(
        futures_lite::future::block_on(suggest(vec![], "test".into()))?.len(),
        0
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn installed_english_dictionary_accepts_inflections_and_suggests() {
    let mut engine = Engine::new(Catalog::discover());
    if !engine.catalog.languages().iter().any(|s| s == "en_US") {
        return;
    }
    let options = Settings {
        languages: vec!["en_US".into()],
        ..Settings::default()
    };
    let report = engine.evaluate(
        &options,
        "The developers shared the document with thier team.",
    );
    assert_eq!(report.active, ["en_US"]);
    assert_eq!(
        report.misses.iter().map(|m| &*m.word).collect::<Vec<_>>(),
        ["thier"]
    );
    let suggestions = engine.corrections(&report.active, "thier");
    assert!(suggestions.iter().any(|s| s == "their"), "{suggestions:?}");
}
