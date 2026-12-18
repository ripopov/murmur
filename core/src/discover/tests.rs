use super::*;
use crate::{
    Membership,
    fixture::{self, Exchange, Test},
};
use serde_json::{Value, json};

fn room(id: &str, title: &str) -> Value {
    json!({"team_id":"t","id":id,"name":id,"display_name":title,"type":"O","purpose":"Planning"})
}
const BROWSE: &str = "teams/t/channels?page=0&per_page=50";
const SEARCH: &str = "teams/t/channels/search";
const COUNT: &str = "channels/stats/member_count";

fn read(s: &Session, cmd: Command) -> Result<Reply> {
    let Event::Discovered(reply) = s.execute(cmd)? else {
        return Err("no discovery");
    };
    Ok(*reply)
}
fn accept(list: &mut Channels, reply: Reply) -> Result<bool> {
    let Reply::Channels {
        ticket,
        source,
        data,
    } = reply
    else {
        return Err("not a page");
    };
    assert_eq!(list.source, source);
    Ok(list.resolve(ticket, data))
}
fn next(s: &Session, list: &mut Channels) -> Result<()> {
    let request = list.more().pop().ok_or("no page")?;
    assert!(accept(list, read(s, request)?)?);
    Ok(())
}

#[test]
fn public_results_are_retained_across_replaced_and_cancelled_searches() -> Test {
    let room_a = room("one", "Review");
    let mut restricted = room("two", "Policy");
    restricted["policy_enforced"] = json!(true);
    let mut wrong = room("wrong", "Elsewhere");
    wrong["team_id"] = json!("another");
    fixture::run(
        vec![
            Exchange::new("GET", BROWSE, json!([room_a, room_a, restricted, wrong])),
            Exchange::new("POST", COUNT, json!({"one":42,"two":-1,"extra":2}))
                .expect(json!(["one", "two"])),
            Exchange::new("POST", SEARCH, json!([room("old", "First")]))
                .expect(json!({"term":"old"})),
            Exchange::new("POST", COUNT, json!({})).status(403),
            Exchange::new(
                "POST",
                SEARCH,
                json!([
                    room("beta", "Gamma"),
                    room("x", "Beta plan"),
                    room("y", "Beta")
                ]),
            )
            .expect(json!({"term":"beta"})),
            Exchange::new("POST", COUNT, json!({"y":17})).expect(json!(["y", "x", "beta"])),
        ],
        |s| {
            let mut list = Channels::new("t", Source::Public);
            next(s, &mut list)?;
            assert!(list.join("two").is_err());
            assert_eq!(list.current().rows().count(), 2);
            let first = list.current().rows().next().ok_or("missing first")?;
            assert!(first.matches("planning") && first.matches("one") && first.matches("view"));
            assert_eq!(first.members, Some(42));
            assert_eq!(first.rank("view"), 2);
            assert_eq!(first.rank("on"), 4);
            assert_eq!(first.rank("ne"), 5);
            assert_eq!(first.rank("other"), 6);
            list.search("old");
            let old = read(s, list.more().pop().ok_or("first search")?)?;
            list.search(" #Beta ");
            next(s, &mut list)?;
            assert!(!accept(&mut list, old)?);
            assert_eq!(
                list.current()
                    .rows()
                    .map(|r| r.item.id.as_str())
                    .collect::<Vec<_>>(),
                ["y", "x", "beta"]
            );
            assert_eq!(
                list.current().rows().next().ok_or("beta")?.members,
                Some(17)
            );
            list.search("");
            assert_eq!(list.current().rows().count(), 2);
            list.remove("one");
            assert!(list.join("one").is_err() && !list.current().more());
            Ok(())
        },
    )
}

#[test]
fn joined_entries_and_archive_pages_cannot_be_joined_again() -> Test {
    let mut archived = room("archive", "Archived room");
    archived["delete_at"] = json!(5);
    archived["type"] = json!("P");
    let mut private = archived.clone();
    private["delete_at"] = json!(0);
    fixture::run(
        vec![
            Exchange::new(
                "GET",
                "teams/t/channels/deleted?page=0&per_page=50",
                json!([archived, private]),
            ),
            Exchange::new("POST", COUNT, json!({"archive":4})),
            Exchange::new("GET", BROWSE, json!([private])),
        ],
        |s| {
            let mut list = Channels::new("t", Source::Archived);
            list.search("ignore");
            next(s, &mut list)?;
            assert!(list.join("archive").is_err());
            let c = list.current().rows().next().ok_or("no archived channel")?;
            let mut m = Membership {
                kind: "P".into(),
                ..Membership::default()
            };
            assert!(c.private && c.archived && !c.joinable());
            assert!(Channel::from_member(&c.item, &m).is_some_and(|r| r.private));
            m.kind = "G".into();
            assert!(Channel::from_member(&c.item, &m).is_none());
            let mut main = Channels::new("t", Source::Public);
            next(s, &mut main)?;
            assert_eq!(main.current().rows().count(), 0);
            Ok(())
        },
    )
}

#[test]
fn invalid_rows_partial_failures_and_manual_retry() -> Test {
    let mut broken = room("bad/id", "Bad");
    broken["policy_actions"] = json!({"membership":true});
    fixture::run(
        vec![
            Exchange::new("GET", BROWSE, json!({})),
            Exchange::new("GET", BROWSE, json!(vec![room("one", "First"); 51])),
            Exchange::new("GET", BROWSE, json!([broken])),
            Exchange::new("GET", BROWSE, json!([])),
        ],
        |s| {
            let mut list = Channels::new("t", Source::Public);
            for _ in 0..3 {
                let ticket = list.demand(0..10).pop().ok_or("already pending")?;
                assert!(accept(&mut list, read(s, ticket)?)?);
                assert!(list.current().failure().is_some() && list.current().more());
                list.retry();
            }
            next(s, &mut list)?;
            assert!(!list.current().more());
            assert!(
                s.discover_channels("bad/id", Source::Public, "", 0)
                    .is_err()
            );
            Ok(())
        },
    )
}
#[test]
fn creation_checks_every_field_and_verifies_the_reply() -> Test {
    let mut form = Creation::default();
    assert!(form.validate().is_err());
    form.display = "Product design".into();
    assert_eq!(form.address(), "product-design");
    form.slug = "Bad uppercase".into();
    assert!(form.validate().is_err());
    form.slug = "design_team".into();
    form.purpose = "字".repeat(251);
    assert!(form.validate().is_err());
    form.purpose = "A new feature".into();
    form.private = true;
    let payload = json!({"name":"design_team","display_name":"Product design","type":"P","team_id":"t","purpose":"A new feature"});
    let mut created = payload.clone();
    created["id"] = json!("new");
    fixture::run(
        vec![
            Exchange::new("POST", "channels", json!({"id":"wrong"})).expect(payload.clone()),
            Exchange::new("POST", "channels", json!({}))
                .status(403)
                .expect(payload.clone()),
            Exchange::new("POST", "channels", created).expect(payload),
        ],
        |s| {
            let list = Channels::new("t", Source::Public);
            assert!(s.create_room("../t", &form).is_err());
            for ok in [false, false, true] {
                let request = list.create(form.clone())?;
                let id = request.id();
                let Reply::Opened(receipt, result) = read(s, request.command())? else {
                    return Err("missing response".into());
                };
                assert_eq!(id, receipt);
                assert_eq!(result.is_ok(), ok);
            }
            Ok(())
        },
    )
}
#[test]
fn join_rechecks_room_identity_constraints_and_receipt() -> Test {
    let public = room("one", "Room");
    let mut private = public.clone();
    private["type"] = json!("P");
    let mut policy = public.clone();
    policy["policy_actions"] = json!({"membership":true});
    let get = |v: Value| Exchange::new("GET", "channels/one", v);
    let post = |user: &str| {
        Exchange::new(
            "POST",
            "channels/one/members",
            json!({"channel_id":"one","user_id":user}),
        )
        .expect(json!({"user_id":"reader"}))
    };
    fixture::run(
        vec![
            Exchange::new("GET", BROWSE, json!([public])),
            Exchange::new("POST", COUNT, json!({})),
            get(room("another", "Other")),
            get(private),
            get(policy),
            get(public.clone()),
            post("other"),
            get(public.clone()),
            Exchange::new("POST", "channels/one/members", json!({})).status(403),
            get(public),
            post("reader"),
        ],
        |s| {
            assert!(s.join_public("t", "bad/id").is_err());
            let mut list = Channels::new("t", Source::Public);
            next(s, &mut list)?;
            for ok in [false, false, false, false, false, true] {
                let request = list.join("one")?;
                let Reply::Opened(_, result) = read(s, request.command())? else {
                    return Err("no join".into());
                };
                assert_eq!(result.is_ok(), ok);
            }
            Ok(())
        },
    )
}

pub fn exercise(admin: &Session, peer: &Session, team: &str) -> Result<()> {
    let form = Creation {
        display: "Discover design".into(),
        purpose: "For all the reviewers".into(),
        ..Creation::default()
    };
    let id = admin.create_room(team, &form)?;
    let mut list = Channels::new(team, Source::Public);
    next(peer, &mut list)?;
    let find = |list: &Channels| {
        list.current()
            .rows()
            .find(|r| r.item.id == id)
            .and_then(|r| r.members)
    };
    assert_eq!(find(&list), Some(1));
    let Reply::Opened(_, result) = read(peer, list.join(&id)?.command())? else {
        return Err("no join");
    };
    assert_eq!(result?, id);
    list.search("discover");
    next(peer, &mut list)?;
    assert_eq!(find(&list), Some(2));
    Ok(())
}
