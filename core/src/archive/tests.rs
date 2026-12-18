use super::*;
use crate::{
    Event,
    fixture::{self, Exchange, Test},
};
use serde_json::{Value, json};

const GET: &str = "channels/c";
const BY_NAME: &str = "teams/t/channels/name/review?include_deleted=true";
const POSTS: &str = "channels/c/posts?per_page=100&skipFetchThreads=true&collapsedThreads=false";
fn topic(deleted: i64) -> Value {
    json!({"team_id":"t","type":"O","name":"review","id":"c","display_name":"Review","delete_at":deleted})
}
fn head() -> Exchange {
    Exchange::new("GET", GET, topic(9))
}
fn post(n: usize) -> Value {
    json!({"channel_id":"c","id":format!("p{n}"),"message":format!("body {n}"),"create_at":n+1})
}
fn page(range: std::ops::Range<usize>) -> Value {
    let mut raw = json!({"posts":{}});
    for n in range {
        raw["posts"][format!("p{n}")] = post(n);
    }
    raw
}
fn answer(s: &Session, cmd: Command) -> Result<Reply> {
    let Event::Archived(r) = s.execute(cmd)? else {
        return Err("not an archive");
    };
    Ok(*r)
}
fn named(team: &str, slug: &str) -> Source {
    Source::Address {
        team: team.into(),
        slug: slug.into(),
    }
}
fn reader() -> Reader {
    Reader::new(Source::Room("c".into()), String::new())
}

pub fn exercise(s: &Session, peer: &Session, team: &str, room: &str) -> Result<()> {
    let mut book = Reader::new(named(team, "review-room"), String::new());
    let reply = answer(s, book.reload())?;
    assert!(book.accept(reply));
    assert!(book.topic().is_some_and(|t| t.archived && t.private));
    assert_eq!(book.room(), Some(room));
    assert_eq!(book.team(), Some(team));
    let first = book.rows().first().ok_or("no history")?.id.clone();
    let reply = answer(s, book.jump(first.clone()))?;
    assert!(book.accept(reply) && book.rows().iter().any(|p| p.id == first));
    let mut denied = Reader::new(Source::Room(room.into()), String::new());
    let reply = answer(peer, denied.reload())?;
    assert!(denied.accept(reply) && denied.failure().is_some() && denied.rows().is_empty());
    Ok(())
}

#[test]
fn supports_channel_addresses_stale_replies_and_restored_channels() -> Test {
    fixture::run(
        vec![
            Exchange::new("GET", BY_NAME, topic(4)),
            Exchange::new("GET", POSTS, page(0..3)),
            Exchange::new("GET", BY_NAME, topic(4)),
            Exchange::new("GET", POSTS, page(0..4)),
            Exchange::new("GET", GET, topic(0)),
        ],
        |s| {
            let mut book = Reader::new(named("t", "review"), String::new());
            assert_eq!(book.team(), Some("t"));
            assert_eq!(book.room(), None);
            let late = answer(s, book.reload())?;
            let current = answer(s, book.latest())?;
            assert!(book.loading() && !book.accept(late) && book.accept(current));
            assert_eq!(book.room(), Some("c"));
            assert!(!book.older() && !book.newer() && book.page(true).is_none());
            let mut edited = Post::parse(&post(2));
            edited.body = "Edited".into();
            assert!(book.changed(&edited, false));
            assert_eq!(book.rows()[2].body, "Edited");
            assert!(book.changed(&edited, true));
            assert_eq!(book.rows().len(), 3);
            assert!(!book.changed(&edited, false));
            edited.channel = "other".into();
            assert!(!book.changed(&edited, true));
            let reply = answer(s, book.reload())?;
            assert!(
                book.accept(reply)
                    && book.topic().is_some_and(|t| !t.archived)
                    && book.rows().is_empty()
            );
            Ok(())
        },
    )
}

#[test]
fn reads_context_and_both_directions_without_marking_read_or_joining() -> Test {
    fixture::run(
        vec![
            head(),
            Exchange::new("GET", "posts/p101", post(101)),
            Exchange::new("GET", &format!("{POSTS}&before=p101"), page(1..101)),
            Exchange::new("GET", &format!("{POSTS}&after=p101"), page(102..202)),
            head(),
            Exchange::new("GET", &format!("{POSTS}&before=p1"), page(0..1)),
            head(),
            Exchange::new("GET", &format!("{POSTS}&after=p201"), page(202..203)),
            head(),
            Exchange::new("GET", POSTS, json!({})).status(403),
            head(),
            Exchange::new("GET", POSTS, page(0..1)),
        ],
        |s| {
            let mut book = reader();
            let reply = answer(s, book.jump("p101".into()))?;
            assert!(book.accept(reply) && book.older() && book.newer());
            assert_eq!(book.focus(), "p101");
            assert_eq!(book.rows().len(), 201);
            for newer in [false, true] {
                let cmd = book.page(newer).ok_or("no page")?;
                assert!(book.page(newer).is_none());
                assert!(book.accept(answer(s, cmd)?));
                assert!(book.page(newer).is_none());
            }
            assert_eq!(book.rows().len(), 203);
            let denied = answer(s, book.latest())?;
            assert!(
                book.accept(denied)
                    && book.failure().is_some()
                    && book.rows().is_empty()
                    && book.topic().is_none()
            );
            let retry = answer(s, book.reload())?;
            assert!(book.accept(retry) && book.failure().is_none());
            assert_eq!(book.rows().len(), 1);
            Ok(())
        },
    )
}
#[test]
fn rejects_stale_identity_broken_cursors_and_cross_channel_results() -> Test {
    let mut changed = topic(1);
    changed["team_id"] = json!("t2");
    let mut wrong = topic(2);
    wrong["id"] = json!("d");
    fixture::run(
        vec![
            Exchange::new("GET", BY_NAME, changed),
            Exchange::new("GET", GET, wrong),
            head(),
            head(),
            Exchange::new("GET", POSTS, page(0..100)),
            head(),
            Exchange::new("GET", &format!("{POSTS}&before=p0"), page(0..1)),
            head(),
            Exchange::new("GET", "posts/x", json!({"id":"x","channel_id":"d"})),
        ],
        |s| {
            for source in [
                named("t", "bad/addr"),
                Source::Room("../".into()),
                named("t", "review"),
                Source::Room("c".into()),
            ] {
                let mut r = Reader::new(source, String::new());
                let denied = answer(s, r.reload())?;
                assert!(r.accept(denied) && r.failure().is_some());
            }
            let mut r = reader();
            let broken = answer(s, r.jump("../bad".into()))?;
            assert!(r.accept(broken) && r.failure().is_some());
            let initial = answer(s, r.latest())?;
            assert!(r.accept(initial));
            let cmd = r.page(false).ok_or("no next")?;
            assert!(r.accept(answer(s, cmd)?) && r.failure().is_some());
            let bad = answer(s, r.jump("x".into()))?;
            assert!(r.accept(bad) && r.failure().is_some());
            Ok(())
        },
    )
}

#[test]
fn explicit_latest_jump_does_not_fill_the_gap_to_old_pages() -> Test {
    fixture::run(
        vec![
            head(),
            Exchange::new("GET", POSTS, page(0..10)),
            head(),
            Exchange::new("GET", POSTS, page(800..900)),
        ],
        |s| {
            let mut book = reader();
            let reply = answer(s, book.reload())?;
            assert!(book.accept(reply));
            let reply = answer(s, book.latest())?;
            assert!(book.accept(reply) && book.failure().is_none() && book.older());
            assert_eq!(book.rows().len(), 100);
            assert_eq!(book.rows()[0].id, "p800");
            Ok(())
        },
    )
}
