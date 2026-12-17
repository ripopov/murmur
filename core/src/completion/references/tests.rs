use super::*;
use crate::{
    Capabilities,
    fixture::{self, Exchange, Test},
};
use serde_json::json;

fn get(path: &str, data: Value) -> Exchange {
    Exchange::new("GET", path, data)
}
const USERS: &str = "users?page=0&per_page=40&active=true&in_channel=c";
const GROUPS: &str =
    "groups?q=ops&filter_allow_reference=true&page=0&per_page=60&include_member_count=true";

fn initial(kind: &str, constrained: bool) -> Vec<Exchange> {
    vec![
        get(
            "channels/c",
            json!({"id":"c","team_id":"t","type":kind,"group_constrained":constrained}),
        ),
        get("channels/c/stats", json!({})),
        get(
            "channels/c/members/reader",
            json!({"user_id":"reader","channel_id":"c","roles":"channel"}),
        ),
    ]
}
fn script(kind: &str, constrained: bool, rights: &[&str]) -> Vec<Exchange> {
    let mut list = initial(kind, constrained);
    list.extend([
        get("users/me", json!({"id":"reader","roles":"system_user"})),
        get(
            "teams/t/members/reader",
            json!({"team_id":"t","user_id":"reader","roles":"team"}),
        ),
        Exchange::new(
            "POST",
            "roles/names",
            json!([
                {"name":"system_user","permissions":[]},
                {"name":"channel","permissions":rights},
                {"name":"team","permissions":[]},
            ]),
        )
        .expect(json!(["channel", "system_user", "team"])),
    ]);
    list
}
fn group(id: &str, source: &str) -> Value {
    json!({"id":id,"name":id,"display_name":"Ops team","source":source,
          "delete_at":0,"allow_reference":true,"member_count":11})
}
fn enable(s: &mut Session) {
    s.config = Capabilities::parse(
        &json!({"EnableCustomGroups":"true","EnableLdap":"true"}),
        "",
    );
}

#[test]
fn roster_is_bounded_active_and_scoped_to_one_conversation() -> Test {
    let mut steps = script("O", false, &["use_channel_mentions"]);
    let mut users = vec![
        json!({"username":"alex","first_name":"Émile","last_name":"Dubois","nickname":"Duke","id":"a","roles":"system_guest"}),
        json!({"username":"gone","id":"b","delete_at":1}),
        json!({"username":"invalid","id":"../x"}),
        json!({"username":"invalid name","id":"wrong"}),
    ];
    users
        .extend((0..40).map(|i| json!({"username":format!("alex.{i}"),"id":format!("member{i}")})));
    steps.push(get(USERS, json!(users)));
    fixture::run(steps, |s| {
        let ticket = Id::new_v4();
        let Event::MentionScope(id, mut r) = s.execute(Command::Mentions(Request::Scope(
            ticket,
            "t".into(),
            "c".into(),
        )))?
        else {
            return Err("missing roster".into());
        };
        assert_eq!(id, ticket);
        assert!(r.current("t", "c") && !r.current("t", "other") && !r.current("u", "c"));
        assert_eq!(r.local("alex").len(), 25);
        assert!(r.local("guest").is_empty());
        assert!(r.local("gone").is_empty() && r.local("inv").is_empty());
        for key in ["émi", "dub", "duke", "ÉMILE D"] {
            assert_eq!(r.local(key)[0].id, "a");
        }
        assert_eq!(r.local("chan")[0].value, "channel");
        assert!(r.groups(42, "ops").is_none());
        let text = "Hey ＠Émile Dubois!";
        let token = r
            .full_name(text, text.len() - 4)
            .ok_or("international name")?;
        assert_eq!(&text[token.range], "＠Émile Dubois");
        for text in [
            "@alex ",
            "@alex thanks",
            "@alex 1",
            "alex a",
            "~alex d",
            "@Émile D!",
        ] {
            assert!(r.full_name(text, text.len()).is_none());
        }
        r.fetched -= Duration::from_secs(125);
        assert!(!r.current("t", "c"));
        Ok(())
    })
}

#[test]
fn only_referenceable_and_associated_groups_are_suggested() -> Test {
    let mut steps = script(
        "P",
        true,
        &["use_group_mentions", "manage_private_channel_members"],
    );
    let mut group1 = group("ops-us", "custom");
    group1["channel_member_count"] = json!(4);
    let mut archived = group("old", "custom");
    archived["delete_at"] = json!(2);
    let mut hidden = group("secret", "custom");
    hidden["allow_reference"] = json!(false);
    let mut other = group("elsewhere", "custom");
    other["display_name"] = json!("Finance");
    let dir = group("ops-uk", "ldap");
    let team = group("ops-de", "ldap");
    steps.extend([
        get(USERS, json!([])),
        get(
            "teams/t",
            json!({"id":"t","delete_at":0,"group_constrained":true}),
        ),
        get(
            &format!("{GROUPS}&include_channel_member_count=c"),
            json!([
                group1,
                archived,
                hidden,
                other,
                group("unrelated", "ldap"),
                group("all", "custom"),
                group("plugin", "plugin_source"),
                group("../outside", "custom"),
                group("A B", "custom")
            ]),
        ),
        get(&format!("channels/c/{GROUPS}"), json!({"groups":[dir]})),
        get(&format!("teams/t/{GROUPS}"), json!({"groups":[dir,team]})),
    ]);
    fixture::run(steps, |s| {
        enable(s);
        let scope = s.mention_scope("t".into(), "c".into());
        assert!(scope.local("cha").is_empty());
        let Event::Suggestions(22, rows) =
            s.execute(scope.groups(22, "ops").ok_or("missing group request")?)?
        else {
            return Err("no group suggestions".into());
        };
        assert!(rows.iter().all(|r| r.origin == Origin::Group));
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["ops-de", "ops-uk", "ops-us"]
        );
        assert!(rows[2].detail.contains("4 of 11"));
        Ok(())
    })
}

#[test]
fn direct_mentions_require_assigned_permissions_and_invalid_rooms_are_ignored() -> Test {
    let mut steps = initial("D", false);
    steps.extend([
        get("users/me", json!({"id":"reader","roles":"system_user"})),
        Exchange::new(
            "POST",
            "roles/names",
            json!([
                {"name":"system_user","permissions":[]},
                {"name":"channel","permissions":[]}
            ]),
        ),
        get(USERS, json!([{"id":"peer","username":"alex"}])),
    ]);
    steps.extend(script("P", false, &["use_group_mentions"]));
    steps.push(get("channels/c", json!({})).status(403));
    fixture::run(steps, |s| {
        enable(s);
        let dm = s.mention_scope("t".into(), "c".into());
        assert!(dm.groups(0, "").is_none() && dm.local("here").is_empty());
        assert_eq!(dm.local("al")[0].id, "peer");
        let mismatch = s.mention_scope("wrong".into(), "c".into());
        assert!(mismatch.groups(1, "ops").is_none());
        assert!(s.mention_scope("t".into(), "c".into()).local("").is_empty());
        assert!(
            s.mention_scope("t".into(), "..".into())
                .local("")
                .is_empty()
        );
        Ok(())
    })
}

#[test]
fn permitted_direct_and_group_threads_offer_directory_names() -> Test {
    for kind in ["D", "G"] {
        let mut steps = initial(kind, false);
        steps.extend([
            get("users/me", json!({"id":"reader","roles":"system_user"})),
            Exchange::new(
                "POST",
                "roles/names",
                json!([
                    {"name":"system_user","permissions":[]},
                    {"name":"channel","permissions":["use_group_mentions"]}
                ]),
            )
            .expect(json!(["channel", "system_user"])),
            get(USERS, json!([])),
            get("teams/t", json!({"id":"t","delete_at":0})),
            get(GROUPS, json!([group("ops", "ldap")])),
        ]);
        fixture::run(steps, |s| {
            enable(s);
            let dm = s.mention_scope("t".into(), "c".into());
            let Event::Suggestions(3, choices) =
                s.execute(dm.groups(3, "ops").ok_or("missing DM lookup")?)?
            else {
                return Err("unexpected".into());
            };
            assert_eq!(choices[0].value, "ops");
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn unconstrained_groups_and_failure_do_not_replace_user_suggestions() -> Test {
    let mut sole = group("ops-1", "ldap");
    sole["member_count"] = json!(1);
    let mut unknown = group("ops-2", "custom");
    unknown["member_count"] = Value::Null;
    let mut steps = script("O", false, &["use_group_mentions"]);
    steps.extend([
        get(USERS, json!([])),
        get("teams/t", json!({"id":"t","delete_at":0})),
        get(GROUPS, json!([sole, unknown])),
        get(GROUPS, json!({})),
        get(GROUPS, json!({})).status(403),
    ]);
    fixture::run(steps, |s| {
        enable(s);
        let r = s.mention_scope("t".into(), "c".into());
        for n in [2, 0, 0] {
            let Event::Suggestions(77, choices) = s.execute(r.groups(77, "ops").ok_or("query")?)?
            else {
                return Err("failed lookup".into());
            };
            assert_eq!(choices.len(), n);
        }
        Ok(())
    })
}
