use super::*;
use crate::{
    Command, Event, Result, Session,
    fixture::{self, Exchange, Test},
    transfer::Id,
};
use serde_json::json;

fn end(text: &str) -> Result<Token> {
    Token::at(text, text.len()).ok_or("missing filter")
}

#[test]
fn edit_unicode_filter_at_the_caret_without_changing_later_words() -> Result<()> {
    let before = "🎯 -FrOM:   @jo";
    let full = format!("{before}sh in:ops");
    let filter = Token::at(&full, before.len()).ok_or("from")?;
    assert!(filter.field == Filter::From);
    assert_eq!(filter.term, "@jo");
    let (text, caret) = filter.replace(&full, "jordan").ok_or("edit")?;
    assert_eq!(text, "🎯 -FrOM:jordan in:ops");
    assert_eq!(&text[caret..], "in:ops");
    assert!(filter.replace(&full, "jordan in:elsewhere").is_none());
    let (value, at) = Filter::On.insert(&text, caret..caret).ok_or("insert")?;
    assert_eq!(&value[..at], "🎯 -FrOM:jordan on:");
    let (value, index) = Token::at(&value, at)
        .ok_or("on")?
        .replace(&value, "2026-03-19")
        .ok_or("date")?;
    assert_eq!(value, "🎯 -FrOM:jordan on:2026-03-19 in:ops");
    assert_eq!(&value[index..], "in:ops");
    let (next, pos) = Filter::In.insert("α", 2..2).ok_or("suffix")?;
    assert_eq!(next, "α in:");
    assert_eq!(pos, next.len());
    assert!(Filter::In.insert("α", 1..2).is_none());
    assert!(Token::at("🎯", 1).is_none());
    assert!(end("channel:~design").is_ok_and(|t| t.field == Filter::In));
    assert_eq!(
        end("channel:~design")?
            .replace("channel:~design", "design")
            .ok_or("channel")?
            .0,
        "channel:design "
    );
    Ok(())
}
#[test]
fn suggestions_exclude_phrases_urls_and_unsupported_filters() -> Result<()> {
    for s in [
        "https://host/from:user",
        "placein:design",
        "\"in:design",
        "on:2026-10-10 ",
        "message",
        "has:link",
        "in:foo:bar",
    ] {
        assert!(end(s).is_err(), "{s}");
    }
    for s in [
        "from:https/",
        "from:foo#bar",
        "from:bar?",
        "on:2020-02-02",
        "ext:ps",
    ] {
        assert!(end(s)?.lookup("team").is_none());
    }
    assert!(end("from:a")?.lookup("").is_none());
    assert!(end("from:a")?.lookup("bad/path").is_none());
    assert!(end("from:a")?.extensions().is_empty());
    assert_eq!(
        end("ext:.PPT")?
            .extensions()
            .iter()
            .map(|r| &*r.value)
            .collect::<Vec<_>>(),
        ["ppt", "pptx"]
    );
    Ok(())
}
#[test]
fn calendar_accepts_unpadded_dates_and_rejects_bad_days() -> Result<()> {
    assert_eq!(
        end("After:2024-2-29")?.day().ok_or("leap day")?.to_string(),
        "2024-02-29"
    );
    for term in [
        "on:",
        "on:2024-05",
        "on:2026-02-29",
        "before:20-1-2",
        "after:2022-1-1-2",
        "in:2020-01-03",
    ] {
        assert!(end(term)?.day().is_none(), "{term}");
    }
    Ok(())
}

#[test]
fn highlighting_excludes_filters_and_negation_and_preserves_phrases() -> Result<()> {
    let terms = r#""two words" -not -"left out" #launch révi* -in:secret BEFORE: 2020-01-01 from:jane in: ops *@owner [a]"#;
    let highlights = highlights(terms).ok_or("no highlights")?;
    let text = "Two words. two separate words not left out #Launch révision secret 2020-01-01 jane ops @owner [a] a";
    let matched = highlights
        .ranges(text)
        .map(|r| &text[r])
        .collect::<Vec<_>>();
    assert_eq!(
        matched,
        ["Two words", "#Launch", "révision", "@owner", "[a]"]
    );
    assert!(super::highlights("from:alice -topic *").is_none());
    let many = "word ".repeat(120);
    assert_eq!(
        super::highlights(&many)
            .ok_or("keywords")?
            .ranges("word")
            .count(),
        1
    );
    Ok(())
}
fn search(s: &Session, text: &str) -> Result<Vec<Choice>> {
    let id = Id::new_v4();
    let request = end(text)?.lookup("t").ok_or("invalid query")?;
    let Event::SearchHints(ticket, result) = s.execute(Command::SearchHints(id, request))? else {
        return Err("event");
    };
    assert_eq!(ticket, id);
    result
}
#[test]
fn scoped_suggestions_are_active_deduplicated_and_never_include_query_prose() -> Test {
    let channels = json!([
        {"id":"d","type":"D","display_name":"dara"},
        {"id":"o","type":"O","name":"d-1.x_2","display_name":"Design","team_id":"t"},
        {"id":"p","type":"P","name":"docs","display_name":"Documentation","team_id":"t"},
        {"id":"p","type":"P","name":"other","team_id":"t"},
        {"id":"x","type":"P","name":"docs","team_id":"wrong"},
        {"id":"j","type":"P","name":"oops in:private","team_id":"t"},
        {"id":"g","type":"G","display_name":"dara, @dion, dara2"},
        {"id":"hidden","type":"G","display_name":"injected user"},
        {"id":"z","type":"O","name":"archived","team_id":"t","delete_at":4},
        {"id":"f","type":"?"}
    ]);
    let rooms = || {
        Exchange::new(
            "GET",
            "teams/t/channels/search_autocomplete?name=d",
            channels.clone(),
        )
    };
    fixture::run(
        vec![
            Exchange::new(
                "GET",
                "users/autocomplete?in_team=t&name=an&limit=40",
                json!({"users":[
                    {"id":"a","username":"annie","first_name":"Annie"},
                    {"id":"b","username":"ang","delete_at":7},
                    {"id":"c","username":"not safe"},
                    {"id":"../d","username":"an"}
                ]}),
            ),
            rooms(),
            rooms(),
            Exchange::new(
                "GET",
                "teams/t/channels/search_autocomplete?name=d",
                json!({}),
            ),
        ],
        |s| {
            let users = search(s, "a private sentence from:  @an")?;
            assert_eq!(users.len(), 1);
            assert!(users[0].kind == Kind::User && users[0].title == "Annie");
            let choices = search(s, "no leak in:~d")?;
            assert_eq!(
                choices.iter().map(|r| r.value.as_str()).collect::<Vec<_>>(),
                ["d-1.x_2", "docs", "@dara", "@dara,dion,dara2"]
            );
            let direct = search(s, "in:@d")?;
            assert_eq!(direct.len(), 2);
            assert!(search(s, "in:d").is_err());
            Ok(())
        },
    )
}
