use super::*;
use crate::{
    Command,
    fixture::{self, Exchange},
    transfer::Id,
};
use serde_json::{Value, json};

fn raw(id: &str) -> Value {
    json!({"id":id,"channel_id":"c","user_id":"reader","message":format!("Message {id}"),"create_at":1_234_567_890,"update_at":12})
}
fn post(id: &str) -> Post {
    Post::parse(&raw(id))
}
fn five() -> Timeline {
    let mut t = Timeline::default();
    t.parent = Some(post("a"));
    t.rows = ["b", "c", "d", "e"].map(post).to_vec();
    t
}

fn ids(s: &Messages, t: &Timeline) -> String {
    t.log("c")
        .posts()
        .filter(|p| s.contains(&p.id))
        .map(|p| p.id.as_str())
        .collect()
}

#[test]
fn forward_backward_shrinking_and_missing_endpoints() {
    let t = five();
    let log = t.log("c");
    let mut s = Messages::default();
    for (from, to, expected) in [
        ("a", "e", "abcde"),
        ("e", "b", "bcde"),
        ("c", "a", "abc"),
        ("c", "e", "cde"),
        ("c", "c", "c"),
        ("z", "d", "c"),
        ("b", "x", "c"),
    ] {
        s.range(log, from, to);
        assert_eq!(ids(&s, &t), expected);
    }
    s.extend(log, "a");
    assert_eq!(ids(&s, &t), "abc");
    s.extend(log, "b");
    assert_eq!(ids(&s, &t), "bc");
    s.toggle(log, "c");
    s.toggle(log, "e");
    s.toggle(log, "no");
    assert_eq!(ids(&s, &t), "be");
    assert_eq!(s.count(), 2);
    s.toggle(log, "b");
    s.toggle(log, "e");
    assert!(!s.active());
    assert_eq!(s.cursor(), "");
}

#[test]
fn keyboard_skips_hidden_posts_and_reconciles_live_mutations() {
    let mut t = five();
    t.rows[1] = Post::placeholder(&raw("c"));
    t.rows[2].id.clear();
    t.rows.push(Post::parse(
        &json!({"id":"f","channel_id":"other","message":"secret"}),
    ));
    t.rows.push(Post::parse(
        &json!({"id":"g","channel_id":"c","delete_at":2}),
    ));
    t.rows.push(post("../bad"));
    let mut s = Messages::default();
    s.sync(t.log("c"));
    s.all(t.log("c"));
    assert_eq!(ids(&s, &t), "abe");
    s.step(t.log("c"), true, true);
    assert_eq!(ids(&s, &t), "ab");
    s.step(t.log("c"), true, false);
    assert_eq!(s.cursor(), "a");
    s.step(t.log("c"), false, true);
    s.step(t.log("c"), false, true);
    assert_eq!(ids(&s, &t), "abe");
    t.delete(&post("e"));
    t.parent = None;
    s.sync(t.log("c"));
    assert_eq!(s.cursor(), "b");
    assert_eq!(s.count(), 1);
    t.merge(Post::placeholder(&raw("b")));
    s.sync(t.log("c"));
    assert!(!s.active());
    t.seed(&[post("h")]);
    assert!(t.log("c").find("h").is_none());
    t.merge(post("h"));
    assert!(t.log("c").find("h").is_some());
}

#[test]
fn transcript_uses_current_order_visible_files_and_fresh_text() {
    let mut t = five();
    let mut s = Messages::default();
    s.toggle(t.log("c"), "e");
    s.toggle(t.log("c"), "b");
    s.toggle(t.log("c"), "a");
    t.rows[0].body = "Edited\n**yes**".into();
    let mut row = raw("e");
    row["file_ids"] = json!(["visible", "hidden"]);
    row["metadata"] = json!({"files":[{"id":"visible","name":"🐕.jpg"},{"id":"hidden","name":"secret.txt","restricted":true}]});
    row["message"] = json!("");
    t.rows[3] = Post::parse(&row);
    let text = s.transcript(t.log("c"), |p| format!("User\n{}", p.id));
    assert!(text.starts_with("User a\t["));
    assert!(text.contains("]\n Message a\n\nUser b\t["));
    assert!(text.contains("]\n Edited\n**yes**\n\nUser e\t["));
    assert!(text.ends_with("]\n 🐕.jpg"));
    assert_eq!(s.transcript(t.log("different"), |_| String::new()), "");
    t.rows[0] = Post::placeholder(&raw("b"));
    assert!(
        !s.transcript(t.log("c"), |_| String::new())
            .contains("Edited")
    );
}

#[test]
fn review_excludes_webhooks_others_system_and_covered_replies() -> fixture::Test {
    let mut t = five();
    t.parent.as_mut().ok_or("missing")?.replies = 3;
    t.rows[0].root = "a".into();
    t.rows[1].source = Source::Webhook;
    t.rows[2].kind = "system_join".into();
    t.rows[3].author = "someone".into();
    let mut s = Messages::default();
    s.all(t.log("c"));
    assert_eq!(s.own_count(t.log("c"), "reader"), 2);
    let targets = s.removals(t.log("c"), "reader");
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].replies(), 3);
    assert!(targets[0].matches(t.log("c"), "reader"));
    assert!(!targets[0].matches(t.log("c"), "other"));
    t.parent.as_mut().ok_or("missing")?.replies += 1;
    assert!(!targets[0].matches(t.log("c"), "reader"));
    Ok(())
}

#[test]
fn recheck_author_access_edits_and_replies_before_delete() -> fixture::Test {
    let id = Id::new_v4();
    let root = |p: Value| {
        Exchange::new(
            "GET",
            "posts/a/thread?perPage=1&collapsedThreads=true",
            json!({"posts":{"a":p}}),
        )
    };
    let mut exchanges = vec![];
    for (key, value) in [
        ("reply_count", json!(3)),
        ("edit_at", json!(2)),
        ("user_id", json!("peer")),
        ("channel_id", json!("other")),
        ("restricted", json!(true)),
        ("delete_at", json!(1)),
    ] {
        let mut p = raw("a");
        p[key] = value;
        exchanges.push(root(p));
    }
    let mut reply = raw("b");
    reply["root_id"] = json!("a");
    let target = Post::parse(&reply);
    exchanges.extend([
        root(raw("a")),
        Exchange::new("DELETE", "posts/a", json!({})),
        Exchange::new("GET", "posts/b", reply),
        Exchange::new("DELETE", "posts/b", json!({})).status(403),
    ]);
    fixture::run(exchanges, |s| {
        assert_eq!(
            Removal::from(&post("../oops")).execute(s).err(),
            Some(CHANGED)
        );
        for _ in 0..6 {
            assert_eq!(Removal::from(&post("a")).execute(s).err(), Some(CHANGED));
        }
        let event = s.execute(Command::RemoveSelected(id, Removal::from(&post("a"))))?;
        assert!(matches!(event,Event::SelectionRemoved(ticket,Ok(p)) if ticket==id && p.id=="a"));
        assert!(Removal::from(&target).execute(s).is_err());
        Ok(())
    })
}

#[test]
fn reconcile_visible_selection_and_copy_attachment_captions() {
    let mut t = five();
    let mut s = Messages::default();
    s.toggle(t.log("c"), "b");
    s.toggle(t.log("c"), "b");
    s.toggle(t.log("c"), "d");
    s.toggle(t.log("c"), "c");
    s.step(t.log("c"), true, false);
    s.sync(t.log("c"));
    assert_eq!(s.cursor(), "b");
    s.step(t.log("c"), false, false);
    s.step(t.log("c"), false, false);
    s.step(t.log("c"), false, false);
    s.step(t.log("c"), false, false);
    assert_eq!(s.cursor(), "e");
    let mut next = raw("c");
    next["create_at"] = json!(i64::MAX);
    next["file_ids"] = json!(["one"]);
    next["metadata"] = json!({"files":[{"id":"one","name":"captioned.svg"}]});
    t.rows[1] = Post::parse(&next);
    let text = s.transcript(t.log("c"), |p| p.author.clone());
    assert!(text.contains("reader\t[]\n Message c\ncaptioned.svg"));
    t.rows.clear();
    s.sync(t.log("c"));
    assert!(!s.active());
}
