use super::*;
use crate::{
    Event, Membership, People, Session,
    discover::Reply,
    fixture::{self, Exchange, Test},
};
use serde_json::json;

fn update(s: &Session, cmd: Command) -> Result<Update> {
    match s.execute(cmd)? {
        Event::Discovered(reply) => match *reply {
            Reply::Chats(u) => Ok(u),
            _ => Err("wrong page"),
        },
        _ => Err("missing directory"),
    }
}

fn first(s: &Session, c: &mut Chats) -> Result<Update> {
    update(
        s,
        c.demand(&[], &Memberships::new(), false)
            .pop()
            .ok_or("no request")?,
    )
}
pub fn exercise(
    s: &Session,
    peer: &Session,
    other: &Session,
    team: &str,
    name: &str,
) -> Result<()> {
    let mut list = Chats::new(team, &s.me);
    let known = People::default();
    list.search(name);
    let result = first(s, &mut list)?;
    assert!(list.resolve(result));
    let found = list.rows(&[], &Memberships::new(), &known);
    let user = found.first().ok_or("no person")?;
    assert_eq!(user.target, Target::Person(peer.me.clone()));
    let start = list.start(Some(user)).ok_or("no direct action")?;
    let Event::Discovered(reply) = s.execute(start.command())? else {
        return Err("no direct reply");
    };
    let Reply::Opened(_, Ok(dm)) = *reply else {
        return Err("no direct");
    };
    let group = s.direct(&[peer.me.clone(), other.me.clone()])?;
    assert_eq!(s.direct(&[other.me.clone(), peer.me.clone()])?, group);
    let Event::Channels(_, _, rooms, members, _) = s.channels(0, team.into())? else {
        return Err("no rooms");
    };
    list.search("");
    assert!(list.demand(&rooms, &members, false).is_empty());
    let visible = list.rows(&rooms, &members, &known);
    assert!(visible.iter().any(|r| r.room.as_ref() == Some(&dm)));
    let row = visible
        .iter()
        .find(|r| r.room.as_ref() == Some(&group))
        .ok_or("no group")?;
    let load = list.select(row).ok_or("no roster")?;
    assert_eq!(list.intent(Some(row)), Intent::Checking);
    assert!(list.resolve(update(s, load)?));
    assert!(list.participants().contains(&peer.me) && list.participants().contains(&other.me));
    assert_eq!(list.intent(Some(row)), Intent::Open(group));
    Ok(())
}

fn recent() -> (Vec<Item>, Memberships) {
    let mut rooms = vec![];
    let mut members = Memberships::default();
    for (id, peer, label, slug, last_post) in [
        ("mine", "reader", "@reader", "", 36),
        ("direct", "a", "@alice", "", 4),
        ("bob", "b", "@bob", "", 6),
        (
            "together",
            "",
            "Alice, Bob",
            "769e4a4ebd1632cd3bb7a1254a8999b9e45490c1",
            13,
        ),
        (
            "others",
            "",
            "Alice, Bob, Charlie",
            "190f8536f0184c31443388d38b17c633d0f049e2",
            28,
        ),
    ] {
        rooms.push(Item {
            id: id.into(),
            name: label.into(),
            slug: slug.into(),
        });
        members.insert(
            id.into(),
            Membership {
                kind: if peer.is_empty() { "G" } else { "D" }.into(),
                peer: peer.into(),
                last_post,
                ..Membership::default()
            },
        );
    }
    (rooms, members)
}
fn roster(room: &str, ids: &[&str]) -> Exchange {
    Exchange::new(
        "GET",
        &format!("channels/{room}/members?page=0&per_page=9"),
        json!(
            ids.iter()
                .map(|id| json!({"channel_id":room,"user_id":id}))
                .collect::<Vec<_>>()
        ),
    )
}
#[test]
fn chips_filter_groups_by_id_and_never_redirect_to_a_superset() -> Test {
    fixture::run(
        vec![
            roster("together", &["reader", "b", "a"]),
            roster("others", &["a", "b", "c", "reader"]),
        ],
        |s| {
            let (rooms, members) = recent();
            let mut c = Chats::new("t", &s.me);
            let rows = |c: &Chats| c.rows(&rooms, &members, &People::default());
            let shown = rows(&c);
            assert_eq!(shown.len(), 4);
            assert!(c.demand(&rooms, &members, false).is_empty());
            assert_eq!(c.intent(shown.first()), Intent::Open("others".into()));
            let a = shown.last().ok_or("no DM")?;
            assert!(c.select(a).is_none());
            c.select(a);
            assert_eq!(c.participants(), ["a"]);
            assert_eq!(rows(&c).len(), 1);
            let requests = c.demand(&rooms, &members, false);
            assert_eq!(requests.len(), 2);
            assert!(c.demand(&rooms, &members, false).is_empty());
            for cmd in requests {
                assert!(c.resolve(update(s, cmd)?));
            }
            assert_eq!(rows(&c).len(), 3);
            c.search("@BOB");
            let filtered = rows(&c);
            assert_eq!(filtered.len(), 3);
            assert_eq!(filtered[0].username, "bob");
            c.select(&filtered[0]);
            c.search("");
            let matches = rows(&c);
            assert_eq!(matches.len(), 2);
            assert_eq!(c.intent(matches.first()), Intent::Open("together".into()));
            assert!(c.start(matches.first()).is_none());
            assert_eq!(
                c.intent(matches.last()),
                Intent::Create(vec!["a".into(), "b".into()])
            );
            c.search("Charlie");
            assert_eq!(rows(&c).len(), 1);
            c.select(&matches[1]);
            assert_eq!(c.participants(), ["a", "b", "c"]);
            assert_eq!(c.group("others").map(<[String]>::len), Some(3));
            c.remove("c");
            c.clear();
            assert_eq!(c.intent(None), Intent::Empty);
            Ok(())
        },
    )
}

#[test]
fn incomplete_or_retired_rosters_cannot_add_anyone() -> Test {
    let ab = &["a", "b", "reader"];
    fixture::run(
        vec![
            roster("others", ab),
            roster("others", &["a", "b", "c", "reader"]),
            roster("together", ab),
        ],
        |s| {
            let (rooms, members) = recent();
            let mut c = Chats::new("t", &s.me);
            let entries = c.rows(&rooms, &members, &People::default());
            let g = &entries[0];
            let first = c.select(g).ok_or("no group lookup")?;
            assert!(c.select(g).is_none());
            assert!(c.resolve(update(s, first)?));
            assert!(c.failure().is_some() && c.participants().is_empty());
            assert!(c.group("others").is_none());
            c.retry();
            let next = c
                .demand(&rooms, &members, true)
                .pop()
                .ok_or("missing group retry")?;
            c.forget("others");
            assert!(!c.expanding() && !c.resolve(update(s, next)?));
            let req = c.select(&entries[1]).ok_or("lookup")?;
            c.retain(&Memberships::default());
            assert!(!c.resolve(update(s, req)?) && c.participants().is_empty());
            Ok(())
        },
    )
}

#[test]
fn paged_directory_retries_without_losing_main_rows_or_accepting_retired_queries() -> Test {
    let page0 = "users?page=0&per_page=50&active=true";
    let page1 = "users?page=1&per_page=50&active=true";
    let user = json!({"id":"a","username":"alice","nickname":"Design"});
    let users = vec![&user; 50];
    fixture::run(
        vec![
            Exchange::new("GET", page0, json!(users)),
            Exchange::new("GET", page1, json!({"error":"missing"})),
            Exchange::new(
                "GET",
                page1,
                json!([{"id":"reader","username":"me"},{"id":"x","username":"inactive","delete_at":4},{"id":"b","username":"bob"}]),
            ),
            Exchange::new("POST", "users/search", json!([user]))
                .expect(json!({"term":"old","limit":100,"allow_inactive":false})),
            Exchange::new(
                "POST",
                "users/search",
                json!([{"id":"../x","username":"bob"}]),
            ),
            Exchange::new("POST", "users/search", json!([user])),
        ],
        |s| {
            let mut c = Chats::new("team", &s.me);
            let m = Memberships::new();
            let p = People::default();
            c.list_people(true);
            assert!(c.everyone() && c.more());
            let page = first(s, &mut c)?;
            assert!(c.loading() && c.resolve(page));
            assert_eq!(c.rows(&[], &m, &p).len(), 1);
            let next = |c: &mut Chats| -> Result<Update> {
                update(s, c.demand(&[], &m, true).pop().ok_or("no next page")?)
            };
            let bad = next(&mut c)?;
            assert!(c.resolve(bad) && c.failure().is_some());
            assert!(c.demand(&[], &m, true).is_empty());
            c.retry();
            let page = next(&mut c)?;
            assert!(c.resolve(page) && !c.more());
            assert_eq!(c.rows(&[], &m, &p).len(), 2);
            c.search(" Old");
            let retired = first(s, &mut c)?;
            c.search("design");
            assert!(!c.resolve(retired));
            let invalid = first(s, &mut c)?;
            assert!(c.resolve(invalid) && c.failure().is_some());
            c.retry();
            let result = first(s, &mut c)?;
            assert!(c.resolve(result));
            let (rooms, members) = recent();
            let rows = c.rows(&rooms, &members, &p);
            assert_eq!(rows.len(), 1);
            assert_eq!(c.intent(rows.first()), Intent::Open("direct".into()));
            c.search("");
            assert_eq!(c.rows(&[], &m, &p).len(), 2);
            c.list_people(false);
            assert!(c.rows(&[], &m, &p).is_empty());
            Ok(())
        },
    )
}

#[test]
fn refuse_overflow_duplicates_invalid_peers_wrong_rooms_and_accidental_creation() -> Test {
    fixture::run(
        vec![
            Exchange::new(
                "POST",
                "channels/group",
                json!({"id":"wrong","type":"G","name":"wrong"}),
            )
            .expect(json!(["a", "b", "reader"])),
            Exchange::new(
                "POST",
                "channels/direct",
                json!({"id":"id","name":"a__reader","type":"D","delete_at":3}),
            ),
        ],
        |s| {
            let mut c = Chats::new("t", &s.me);
            for id in ["a", "b", "c", "d", "e", "f", "g", "h"] {
                c.add(id);
            }
            assert_eq!(c.intent(None), Intent::TooMany);
            assert!(c.start(None).is_none());
            assert!(s.direct(c.participants()).is_err());
            c.remove("g");
            assert!(c.start(None).is_some());
            for ids in [
                vec![],
                vec!["a", "reader"],
                vec!["b", "b"],
                vec!["../bad"],
                vec!["a", "b"],
                vec!["a"],
            ] {
                assert!(
                    s.direct(&ids.into_iter().map(str::to_owned).collect::<Vec<_>>())
                        .is_err()
                );
            }
            Ok(())
        },
    )
}

#[test]
fn filter_work_is_bounded_and_double_click_shares_a_pending_request() -> Result<()> {
    let mut rooms = vec![];
    let mut members = Memberships::new();
    for i in 0..=WINDOW {
        let id = i.to_string();
        rooms.push(Item {
            id: id.clone(),
            slug: "gm".into(),
            name: id.clone(),
        });
        members.insert(
            id,
            Membership {
                kind: "G".into(),
                ..Membership::default()
            },
        );
    }
    let mut c = Chats::new("t", "reader");
    let rows = c.rows(&rooms, &members, &People::default());
    c.add("a");
    for _ in 0..WINDOW / IN_FLIGHT {
        let jobs = c.demand(&rooms, &members, false);
        assert_eq!(jobs.len(), IN_FLIGHT);
        for cmd in jobs {
            let Command::Discover(req) = cmd else {
                return Err("no request");
            };
            let Action::Roster { ref room, .. } = req.action else {
                return Err("no roster");
            };
            if room == "0" {
                assert!(c.select(&rows[0]).is_none() && c.expanding());
            }
            assert!(c.resolve(Update::Group(
                req.id(),
                room.clone(),
                Ok(vec!["a".into(), "b".into()])
            )));
        }
    }
    assert_eq!(c.participants(), ["a", "b"]);
    assert!(c.more() && c.demand(&rooms, &members, false).is_empty());
    assert_eq!(c.demand(&rooms, &members, true).len(), 1);
    Ok(())
}

#[test]
fn cancel_pending_group_selection_preserves_the_result_for_later() -> Result<()> {
    let (rooms, members) = recent();
    let mut c = Chats::new("t", "reader");
    let rows = c.rows(&rooms, &members, &People::default());
    let Command::Discover(req) = c.select(&rows[0]).ok_or("no selection")? else {
        return Err("no group");
    };
    c.clear();
    assert!(c.resolve(Update::Group(
        req.id(),
        "others".into(),
        Ok(vec!["a".into(), "b".into(), "c".into()])
    )));
    assert_eq!(c.participants(), Vec::<String>::new());
    c.select(&rows[0]);
    assert_eq!(c.participants(), ["a", "b", "c"]);
    assert_eq!(c.group("others").map(<[String]>::len), Some(3));
    let mut fresh = Chats::new("t", "reader");
    assert!(fresh.select(&rows[0]).is_some());
    fresh.retain(&members);
    assert!(fresh.expanding());
    fresh.remove("a");
    fresh.retain(&Memberships::new());
    assert!(!fresh.loading());
    fresh.forget("others");
    fresh.add("a");
    assert_eq!(fresh.demand(&rooms, &members, true).len(), IN_FLIGHT);
    assert!(fresh.loading());
    Ok(())
}

#[test]
fn directory_results_are_retired_on_a_changed_search_and_do_not_create_empty_chats() -> Test {
    let profile = json!({"id":"paul","username":"paul","first_name":"Paul","last_name":"Smith"});
    fixture::run(
        vec![Exchange::new("POST", "users/search", json!([profile]))],
        |s| {
            let mut c = Chats::new("t", &s.me);
            c.search("Paul");
            let u = first(s, &mut c)?;
            assert!(c.resolve(u));
            let rows = c.rows(&[], &Memberships::new(), &People::default());
            let p = rows.first().ok_or("missing person")?;
            assert_eq!(p.label, "Paul Smith");
            assert_eq!(c.intent(Some(p)), Intent::Create(vec!["paul".into()]));
            c.search("Pavel");
            assert!(
                c.rows(&[], &Memberships::new(), &People::default())
                    .is_empty()
            );
            assert!(c.start(None).is_none());
            Ok(())
        },
    )
}

#[test]
fn previous_direct_stays_readable_but_deactivated_people_cannot_be_added() -> Test {
    let inactive = json!({"id":"a","username":"alice","first_name":"Former","delete_at":20});
    fixture::run(
        vec![
            Exchange::new("POST", "users/ids", json!([inactive])).expect(json!(["a"])),
            Exchange::new("POST", "users/status/ids", json!([])),
        ],
        |s| {
            let mut people = People::default();
            let cmd = people.queue(["a"], false).pop().ok_or("no profile")?;
            let Event::Profiles(batch) = s.execute(cmd)? else {
                return Err("no batch".into());
            };
            people.resolve(batch)?;
            let (rooms, members) = recent();
            let mut c = Chats::new("t", &s.me);
            c.search("former");
            let matches = c.rows(&rooms, &members, &people);
            let row = matches.first().ok_or("missing inactive direct")?;
            assert!(!row.active);
            c.select(row);
            assert_eq!(c.participants(), Vec::<String>::new());
            assert_eq!(c.intent(Some(row)), Intent::Open("direct".into()));
            Ok(())
        },
    )
}

#[test]
fn retrying_after_access_loss_never_restores_a_group() -> Result<()> {
    let (rooms, members) = recent();
    for revoked in [true, false] {
        let mut c = Chats::new("t", "reader");
        let row = c.rows(&rooms, &members, &People::default()).remove(0);
        let Some(Command::Discover(req)) = c.select(&row) else {
            return Err("no request");
        };
        assert!(c.resolve(Update::Group(req.id(), "others".into(), Err("denied"))));
        if revoked {
            c.forget("others");
        }
        c.retry();
        assert!(c.demand(&[], &Memberships::default(), true).is_empty() && !c.expanding());
        assert_eq!(c.intent(None), Intent::Empty);
    }
    Ok(())
}
