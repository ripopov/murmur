use super::*;
use crate::{
    Membership,
    fixture::{Exchange, Test, run},
};
use serde_json::json;

fn timeline() -> Timeline {
    let mut timeline = Timeline::default();
    timeline.merge(Post::parse(
        &json!({"id":"first", "channel_id":"room", "create_at":1}),
    ));
    timeline
}

fn watching() -> Watches {
    let mut watches = Watches::new(false);
    watches.include("room", &timeline());
    watches.include("room", &Timeline::default());
    watches.include("../other", &timeline());
    watches
}

#[test]
fn settings_bound_stored_intervals_and_preserve_defaults() -> Test {
    let s = Intervals::default();
    assert_eq!((s.posts(), s.activity()), (5, 300));
    assert_eq!(serde_json::from_str::<Intervals>("{}")?, s);
    let s: Intervals = serde_json::from_str(r#"{"posts":0,"activity":90000}"#)?;
    assert_eq!((s.posts(), s.activity()), (1, 86_400));
    Ok(())
}

#[test]
fn one_channel_poll_per_interval_with_a_shared_delivery_identity() -> Test {
    let page = "channels/room/posts?per_page=100&skipFetchThreads=true&collapsedThreads=false";
    let p = |id: &str, author: &str, time: u64| json!({"channel_id":"room","id":id,"user_id":author,"create_at":time});
    run(
        vec![
            Exchange::new(
                "GET",
                &format!("{page}&after=first"),
                json!({"posts":{
                    "first":p("first","writer",1),
                    "second":p("second","writer",2),
                    "already":p("already","writer",3),
                    "own":p("own","reader",4),
                    "deleted":{"channel_id":"room","id":"deleted","delete_at":7},
                    "other":{"channel_id":"elsewhere","id":"other","create_at":9},
                    "bad":{"id":"../x","channel_id":"room"}
                }}),
            ),
            Exchange::new("GET", &format!("{page}&after=own"), json!({"posts":{}})),
        ],
        |session| {
            let link = session.http.connection();
            assert!(link.fresh("already"));
            let mut poller = Poller::default();
            let watches = watching();
            let now = Instant::now();
            let later = now + Duration::from_secs(8);
            let mut rows = poller.due(link, &watches, Intervals::default(), now);
            assert_eq!(rows.len(), 1);
            assert!(
                poller
                    .due(link, &watches, Intervals::default(), later)
                    .is_empty()
            );
            let reply = rows.pop().ok_or("Missing poll")?.execute(session);
            let mut m = Memberships::default();
            let events = poller.finish(reply, link, &watches, &mut m);
            assert!(
                matches!(events.as_slice(), [Event::Activity(p), Event::Posts(channel,posts)] if p.id=="second" && channel=="room" && posts.len()==3)
            );
            assert!(!link.fresh("second"));
            assert!(
                poller
                    .due(link, &watches, Intervals::default(), now)
                    .is_empty()
            );
            let request = poller
                .due(link, &watches, Intervals::default(), later)
                .pop()
                .ok_or("No follow up")?;
            assert!(
                poller
                    .finish(request.execute(session), link, &watches, &mut m)
                    .is_empty()
            );
            Ok(())
        },
    )
}

#[test]
fn initial_snapshot_and_failed_cursor_rebase_avoid_spurious_alerts() -> Test {
    let page = "channels/room/posts?per_page=100&skipFetchThreads=true&collapsedThreads=false";
    let initial = json!({"posts":{"b":{"id":"b","channel_id":"room","create_at":2}}});
    run(
        vec![
            Exchange::new("GET", page, initial.clone()),
            Exchange::new("GET", &format!("{page}&after=b"), json!({})).status(404),
            Exchange::new("GET", page, initial),
        ],
        |session| {
            let mut watches = Watches::new(false);
            watches.include("room", &Timeline::default());
            let link = session.http.connection();
            let mut poller = Poller::default();
            let now = Instant::now();
            for n in 0..3 {
                let at = now + Duration::from_secs(n * 5);
                let request = poller
                    .due(link, &watches, Intervals::default(), at)
                    .pop()
                    .ok_or("Expected poll")?;
                let replies = poller.finish(
                    request.execute(session),
                    link,
                    &watches,
                    &mut Memberships::new(),
                );
                if n == 1 {
                    assert!(replies.is_empty());
                } else {
                    assert!(matches!(replies.as_slice(), [Event::Posts(..)]));
                }
            }
            Ok(())
        },
    )
}

#[test]
fn close_reopen_recovery_and_stop_cancel_pending_polls() -> Test {
    run(vec![], |session| {
        let link = session.http.connection();
        let mut poller = Poller::default();
        let watches = watching();
        let now = Instant::now();
        let settings = Intervals::default();
        let old = poller
            .due(link, &watches, settings, now)
            .pop()
            .ok_or("First")?;
        assert!(
            poller
                .due(link, &Watches::default(), settings, now)
                .is_empty()
        );
        let new = poller
            .due(link, &watches, settings, now)
            .pop()
            .ok_or("Second")?;
        let mut members = Memberships::default();
        assert_eq!(old.owner.strong_count(), 0);
        assert!(
            poller
                .finish(old.execute(session), link, &watches, &mut members)
                .is_empty()
        );
        assert_eq!(new.owner.strong_count(), 1);
        link.verified();
        assert!(
            poller
                .finish(new.execute(session), link, &watches, &mut members)
                .is_empty()
        );
        assert!(poller.due(link, &watches, settings, now).is_empty());
        link.schedule();
        let old = poller
            .due(link, &watches, settings, now)
            .pop()
            .ok_or("Missing retry")?;
        link.verified();
        link.schedule();
        assert!(old.fetch(session).is_err());
        link.close();
        assert!(poller.due(link, &watches, settings, now).is_empty());
        Ok(())
    })
}

#[test]
fn slow_counter_refresh_uses_memberships_only_and_skips_active_unknown_or_stale_rooms() -> Test {
    let channels = ["new", "old", "open", "missing", "newerread"].map(|id| {
        json!({
        "id":id,"type":"O","delete_at":0,"name":id,"last_post_at":5,"total_msg_count":10})
    });
    let members = channels.clone().map(|r| {
        json!({"channel_id":r["id"],"user_id":"reader",
        "last_viewed_at":3,"msg_count":6,"mention_count":2})
    });
    run(
        vec![
            Exchange::new("GET", "users/me/channels", json!(channels)),
            Exchange::new(
                "GET",
                "users/me/channel_members?page=0&per_page=200",
                json!(members),
            ),
        ],
        |session| {
            let mut watches = Watches::new(true);
            let link = session.http.connection();
            let mut poller = Poller::default();
            let now = Instant::now();
            let settings = Intervals::new(1, 2);
            assert!(poller.due(link, &watches, settings, now).is_empty());
            let request = poller
                .due(link, &watches, settings, now + Duration::from_secs(2))
                .pop()
                .ok_or("Count poll")?;
            let mut catalog = Memberships::from([
                ("new".into(), Membership::default()),
                ("open".into(), Membership::default()),
                (
                    "old".into(),
                    Membership {
                        last_post: 10,
                        ..Membership::default()
                    },
                ),
                (
                    "newerread".into(),
                    Membership {
                        last_viewed: 10,
                        ..Membership::default()
                    },
                ),
            ]);
            watches.include("open", &Timeline::default());
            let events = poller.finish(request.execute(session), link, &watches, &mut catalog);
            assert!(matches!(events.as_slice(),[Event::Counts(id,4,2)] if id=="new"));
            assert_eq!(catalog["old"].last_post, 10);
            assert_eq!(catalog["open"].last_post, 0);
            assert_eq!(catalog["new"].last_post, 5);
            assert!(!catalog.contains_key("missing"));
            Ok(())
        },
    )
}
