use super::*;
use crate::{
    Capabilities, Command, Event,
    fixture::{self, Exchange, Test},
    transfer::Id,
};
use serde_json::json;

fn get(route: &str, data: Value) -> Exchange {
    Exchange::new("GET", route, data)
}
fn config(s: &mut Session) {
    s.config = Capabilities::parse(&json!({"EnableCustomGroups":true,"EnableLdap":true}), "");
}
fn group() -> Value {
    json!({"id":"g","name":"ops","display_name":"Operations","description":"Our team",
        "source":"custom","allow_reference":true,"delete_at":0,"member_count":2,"member_ids":["reader","b"]})
}
fn grants(steps: &mut Vec<Exchange>, allowed: &[&str]) {
    steps.extend([
        get("users/me", json!({"id":"reader","roles":"system_user"})),
        Exchange::new(
            "POST",
            "roles/names",
            json!([{"name":"system_user","permissions":allowed}]),
        )
        .expect(json!(["system_user"])),
    ]);
}
fn permission(steps: &mut Vec<Exchange>, current: &Value, change: Change) {
    steps.push(get("groups/g", current.clone()));
    grants(steps, &[change.permission()]);
}
fn execute(s: &Session, job: Request) -> Result<Reply> {
    let id = Id::new_v4();
    let Event::Groups(ticket, r) = s.execute(Command::Groups(id, Box::new(job)))? else {
        return Err("missing response");
    };
    assert_eq!(id, ticket);
    r.map(|p| *p)
}

#[test]
fn filters_counts_paging_and_visibility() -> Test {
    let list = "groups?page=0&per_page=40&include_member_count=true&filter_allow_reference=true";
    let mut archived = group();
    archived["delete_at"] = json!(12);
    let mut external = group();
    external["source"] = json!("ldap");
    external["id"] = json!("directory");
    let mut hidden = group();
    hidden["allow_reference"] = json!(false);
    let mut steps = vec![get(
        list,
        json!([hidden, group(), group(), archived, external]),
    )];
    grants(&mut steps, &["create_custom_group"]);
    steps.push(get(
        &format!("{list}&q=ops&filter_has_member=reader"),
        json!([group()]),
    ));
    grants(&mut steps, &[]);
    steps.push(get(
        &format!("{list}&filter_archived=true"),
        json!({"groups":[archived,group()]}),
    ));
    grants(&mut steps, &[]);
    steps.push(get(
        "groups/g?include_member_count=true&include_member_ids=true",
        group(),
    ));
    grants(
        &mut steps,
        &["edit_custom_group", "manage_custom_group_members"],
    );
    steps.push(get(
        "groups/directory?include_member_count=true&include_member_ids=true",
        external,
    ));
    fixture::run(steps, |s| {
        let query = || Request::Browse(Filter::Active, String::new(), 0);
        assert!(execute(s, query()).is_err());
        assert!(s.group_list(Filter::Active, "", 0).is_err());
        config(s);
        let Reply::Groups(active) = execute(s, query())? else {
            return Err("group page".into());
        };
        assert_eq!(active.rows.len(), 2);
        assert!(active.rights.create() && !active.more);
        let Reply::Groups(mine) = execute(s, Request::Browse(Filter::Mine, "@ops".into(), 0))?
        else {
            return Err("my groups".into());
        };
        assert_eq!(mine.rows.len(), 1);
        assert!(!mine.rights.create());
        let Reply::Groups(inactive) =
            execute(s, Request::Browse(Filter::Archived, String::new(), 0))?
        else {
            return Err("archive".into());
        };
        assert_eq!(inactive.rows.len(), 1);
        assert!(inactive.rows[0].archived);
        let Reply::Details(info) = execute(s, Request::Inspect("g".into()))? else {
            return Err("info".into());
        };
        assert_eq!(info.joined, Some(true));
        assert!(info.rights.allowed(&info.group, Change::Edit));
        assert!(!info.rights.allowed(&info.group, Change::Archive));
        let other = s.inspect_group("directory")?;
        assert!(!info.rights.allowed(&other.group, Change::Members));
        assert!(s.inspect_group("../outside").is_err());
        Ok(())
    })
}

#[test]
fn user_search_keeps_members_and_nonmembers_separate() -> Test {
    let member = json!({"id":"reader","username":"jamie"});
    let route = "groups/g/members?page=0&per_page=40";
    let search = |body| Exchange::new("POST", "users/search", json!([member])).expect(body);
    fixture::run(
        vec![
            get(
                route,
                json!({"members":[member,member,{"id":"other","username":"old","delete_at":9}],"total_member_count":45}),
            ),
            get(route, json!({"members":null,"total_member_count":0})),
            search(json!({"term":"jam","limit":100,"allow_inactive":false,"in_group_id":"g"})),
            search(json!({"term":"jam","limit":100,"allow_inactive":false,"not_in_group_id":"g"})),
            search(json!({"term":"jam","limit":100,"allow_inactive":false})),
        ],
        |s| {
            config(s);
            for (request, len, more) in [
                (Request::Members("g".into(), String::new(), 0), 1, true),
                (Request::Members("g".into(), String::new(), 0), 0, false),
                (Request::Members("g".into(), "jam".into(), 0), 1, false),
                (
                    Request::Candidates(Some("g".into()), "@jam".into()),
                    1,
                    false,
                ),
                (Request::Candidates(None, "jam".into()), 1, false),
                (Request::Candidates(None, String::new()), 0, false),
            ] {
                assert!(!request.writing());
                let Reply::People(page) = execute(s, request)? else {
                    return Err("missing people".into());
                };
                assert_eq!(page.rows.len(), len);
                assert_eq!(page.more, more);
            }
            Ok(())
        },
    )
}

#[test]
fn create_rename_archive_and_restore_validate_identity_and_fresh_permissions() -> Test {
    let mut renamed = group();
    renamed["name"] = json!("ops-us");
    let mut archived = renamed.clone();
    archived["delete_at"] = json!(5);
    let mut steps = vec![];
    grants(&mut steps, &["create_custom_group"]);
    steps.push(Exchange::new("POST", "groups", group()).status(201).expect(
        json!({"name":"ops","display_name":"Operations","description":"Our team",
        "allow_reference":true,"source":"custom","user_ids":["b","reader"]}),
    ));
    permission(&mut steps, &group(), Change::Edit);
    steps.push(
        Exchange::new("PUT", "groups/g/patch", renamed.clone())
            .expect(json!({"name":"ops-us","allow_reference":true})),
    );
    permission(&mut steps, &renamed, Change::Archive);
    steps.push(Exchange::new("DELETE", "groups/g", archived.clone()));
    permission(&mut steps, &archived, Change::Restore);
    steps.push(Exchange::new("POST", "groups/g/restore", renamed));
    fixture::run(steps, |s| {
        config(s);
        let mut fields = Fields::from_group(&checked(&group(), "g")?);
        let save = Request::Create(
            fields.clone(),
            vec!["reader".into(), "b".into(), "reader".into()],
        );
        assert!(save.writing());
        let Reply::Changed(created) = execute(s, save)? else {
            return Err("create".into());
        };
        fields.name = "ops-us".into();
        let Reply::Changed(edited) = execute(s, Request::Update(Box::new(created), fields))? else {
            return Err("edit".into());
        };
        assert_eq!(edited.name, "ops-us");
        let Reply::Changed(archived) = execute(s, Request::Archive(Box::new(edited)))? else {
            return Err("archive".into());
        };
        assert!(archived.archived);
        let Reply::Changed(restored) = execute(s, Request::Restore(Box::new(archived)))? else {
            return Err("restore".into());
        };
        assert!(restored.references);
        Ok(())
    })
}

#[test]
fn membership_writes_verify_every_ack_and_reject_revoked_access() -> Test {
    let mut steps = vec![];
    for (add, user, returned) in [(true, "x", "x"), (false, "x", "x"), (true, "x", "z")] {
        permission(&mut steps, &group(), Change::Members);
        let row = json!({"group_id":"g","user_id":returned,"delete_at":if add{0}else{3}});
        steps.push(
            Exchange::new(
                if add { "POST" } else { "DELETE" },
                "groups/g/members",
                json!([row]),
            )
            .expect(json!({"user_ids":[user]})),
        );
    }
    permission(&mut steps, &group(), Change::Members);
    steps.push(Exchange::new("POST", "groups/g/members", json!([])));
    steps.push(get("groups/g", group()));
    grants(&mut steps, &[]);
    fixture::run(steps, |s| {
        config(s);
        let add = || Request::Add("g".into(), vec!["x".into()]);
        assert!(matches!(execute(s,add())?,Reply::Membership(id) if id=="g"));
        assert!(
            matches!(execute(s,Request::Remove("g".into(),"x".into()))?,Reply::Membership(id) if id=="g")
        );
        for _ in 0..3 {
            assert!(execute(s, add()).is_err());
        }
        Ok(())
    })
}

#[test]
fn rejects_stale_edits_mismatched_groups_and_unsafe_names() -> Test {
    let base = checked(&group(), "g")?;
    let fields = Fields::from_group(&base);
    let mut latest = group();
    latest["display_name"] = json!("Operations EU");
    let mut steps = vec![];
    permission(&mut steps, &latest, Change::Edit);
    permission(&mut steps, &latest, Change::Archive);
    permission(&mut steps, &latest, Change::Edit);
    let mut updated = latest.clone();
    updated["description"] = json!("Handover");
    steps.push(
        Exchange::new("PUT", "groups/g/patch", updated).expect(json!({"description":"Handover"})),
    );
    permission(&mut steps, &latest, Change::Edit);
    steps.push(get(
        "groups/g",
        json!({"id":"another","source":"custom","delete_at":0}),
    ));
    fixture::run(steps, |s| {
        config(s);
        let reset = |f: Fields| s.update_group(&base, &f);
        let mut edits = fields.clone();
        edits.display = "HR".into();
        assert!(reset(edits).is_err());
        assert!(s.archive_group(&base, true).is_err());
        let next = reset(Fields {
            description: "Handover".into(),
            ..fields.clone()
        })?;
        assert_eq!(next.display, "Operations EU");
        assert_eq!(reset(fields.clone())?.display, "Operations EU");
        assert!(reset(fields.clone()).is_err());
        let mut old = base.clone();
        old.archived = true;
        assert!(s.update_group(&old, &fields).is_err());
        assert!(s.archive_group(&base, false).is_err());
        let mut editor = fields.clone();
        editor.display = "字".repeat(43);
        assert!(editor.validate().is_err());
        editor.display = "Crew".into();
        editor.name = "all".into();
        assert!(editor.validate().is_err());
        editor.name = "ops.usa-1_a".into();
        editor.description = "a".repeat(1025);
        assert!(editor.validate().is_err());
        assert!(s.create_group(&fields, &[]).is_err());
        assert!(s.change_members("g", &["../../bad".into()], true).is_err());
        Ok(())
    })
}

#[test]
fn duplicate_names_and_lost_confirmation_never_trigger_a_second_write() -> Test {
    let mut steps = Vec::new();
    let errors = [
        (400, "app.custom_group.unique_name", "already"),
        (400, "bad", "rejected"),
        (409, "", "already"),
        (403, "", "permissions"),
        (429, "", "later"),
        (500, "", "confirmed"),
        (200, "wrong", "confirmed"),
    ];
    grants(&mut steps, &[]);
    for (status, code, _) in errors {
        grants(&mut steps, &["create_custom_group"]);
        steps.push(
            Exchange::new("POST", "groups", json!({"id":code,"message":"secret"})).status(status),
        );
    }
    fixture::run(steps, |s| {
        config(s);
        let save = || {
            s.create_group(
                &Fields::from_group(&checked(&group(), "g")?),
                &["reader".into()],
            )
        };
        assert!(save().is_err());
        for (_, _, needle) in errors {
            let Some(message) = save().err() else {
                return Err("accepted invalid write".into());
            };
            assert!(message.contains(needle) && !message.contains("secret"));
        }
        Ok(())
    })
}

#[test]
fn unchanged_success_replies_and_partial_writes_are_not_confirmations() -> Test {
    let mut steps = vec![];
    for status in [200, 403] {
        permission(&mut steps, &group(), Change::Edit);
        steps.push(Exchange::new("PUT", "groups/g/patch", group()).status(status));
    }
    permission(&mut steps, &group(), Change::Archive);
    steps.push(Exchange::new("DELETE", "groups/g", group()));
    permission(&mut steps, &group(), Change::Members);
    steps.push(Exchange::new("POST", "groups/g/members", group()).status(403));
    let mut empty = group();
    empty["member_count"] = json!(0);
    empty["member_ids"] = Value::Null;
    steps.push(get(
        "groups/g?include_member_count=true&include_member_ids=true",
        empty,
    ));
    fixture::run(steps, |s| {
        config(s);
        let base = checked(&group(), "g")?;
        let next = Fields {
            display: "Updated".into(),
            ..Fields::from_group(&base)
        };
        for _ in 0..2 {
            assert!(s.update_group(&base, &next).is_err());
        }
        assert!(s.archive_group(&base, true).is_err());
        assert!(s.change_members("g", &["alice".into()], true).is_err());
        s.config = Capabilities::parse(&json!({"EnableLdap":true}), "");
        let empty = s.inspect_group("g")?;
        assert_eq!(empty.joined, Some(false));
        assert!(!empty.rights.create());
        Ok(())
    })
}

#[test]
fn channel_inspection_rejects_another_channels_membership_before_inviting_a_group() -> Test {
    use crate::manage;
    let stats = json!({"member_count":9});
    fixture::run(
        vec![
            get("channels/c/stats", stats.clone()),
            get("channels/c", json!({"id":"c","type":"P","team_id":"team"})),
            get("channels/c/stats", stats),
            get(
                "channels/c/members/reader",
                json!({"user_id":"reader","channel_id":"elsewhere","scheme_admin":true}),
            ),
            get("users/me", json!({})).status(403),
        ],
        |s| {
            assert!(
                matches!(s.execute(Command::MemberCount("c".into()))?,Event::MemberCount(room,Ok(9)) if room=="c")
            );
            let target = manage::Scope::Channel("c".into());
            let reply = s.execute(Command::Manage(
                56,
                target.clone(),
                manage::Request::Inspect,
            ))?;
            let Event::Managed(56, scope, Ok(manage::Reply::Info(info))) = reply else {
                return Err("reply".into());
            };
            assert!(
                scope == target
                    && info.access == manage::Access::Outside
                    && !info.allows(manage::Right::Add)
            );
            Ok(())
        },
    )
}
