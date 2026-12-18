use super::*;
use crate::{
    Directory, Event, Login, authenticate,
    fixture::{self, Exchange, Test},
};
use uuid::Uuid;

#[test]
fn patches_only_changed_fields_and_protects_remote_work() -> Result<()> {
    let base = Fields {
        slug: "review".into(),
        display: "Review".into(),
        ..Fields::default()
    };
    let mut remote = base.clone();
    remote.header = "Other client".into();
    let mut mine = base.clone();
    mine.purpose = "Our designs".into();
    assert_eq!(
        mine.patch(&base, &remote, false)?,
        json!({"purpose":"Our designs"})
    );
    mine.header = "My change".into();
    assert_eq!(mine.patch(&base, &remote, false), Err(CONFLICT));
    mine.discoverable = true;
    assert_eq!(
        mine.patch(&base, &remote, true)?,
        json!({"description":"Our designs","allow_open_invite":true})
    );
    mine.slug = "a/../b".into();
    assert!(mine.patch(&base, &base, false).is_err());
    mine.display.clear();
    assert!(mine.patch(&base, &base, true).is_err());
    Ok(())
}
#[test]
fn route_and_role_guards_apply_before_changes() -> Test {
    let row = json!({"id":"c","type":"O","name":"design","team_id":"t"});
    let member = "channels/c/members/peer";
    fixture::run(
        vec![
            Exchange::new("GET", member, json!({"user_id":"peer","scheme_guest":true})),
            Exchange::new("GET", "channels/c", row.clone()),
            Exchange::new("GET", "channels/c/stats", json!({})).status(403),
            Exchange::new(
                "GET",
                "channels/c/members/reader",
                json!({"user_id":"reader","scheme_guest":true}),
            ),
            Exchange::new("GET", "users/me", json!({})).status(403),
            Exchange::new("PUT", "channels/c/privacy", json!({}))
                .expect(json!({"privacy":"O"}))
                .status(403),
            Exchange::new("GET", "channels/c", json!({"id":"wrong"})),
            Exchange::new("GET", "channels/c", json!({"id":"c","delete_at":3})),
            Exchange::new("POST", "channels/g/convert_to_channel?team_id=t", row).expect(
                json!({"channel_id":"g","team_id":"t","name":"design","display_name":"Design"}),
            ),
        ],
        |s| {
            let run = |request| s.manage(&Scope::Channel("c".into()), &request);
            for r in [
                Request::Admin("peer".into(), true),
                Request::Remove(s.me.clone()),
                Request::Add(vec!["../x".into()]),
                Request::Members(Query {
                    invite: true,
                    ..Query::default()
                }),
            ] {
                assert!(run(r).is_err());
            }
            assert!(
                s.manage(&Scope::Team("t".into()), &Request::Archive)
                    .is_err()
            );
            assert!(
                s.manage(&Scope::Channel("bad/id".into()), &Request::Inspect)
                    .is_err()
            );
            let Reply::Info(info) = run(Request::Inspect)? else {
                return Err("missing info".into());
            };
            assert!(info.channel() && info.access == Access::Guest && info.count.is_none());
            assert!(!info.permissions_loaded() && !info.allows(Right::Add));
            assert!(run(Request::Privacy(false)).is_err());
            assert!(run(Request::Inspect).is_err());
            assert!(
                run(Request::Edit {
                    base: Box::default(),
                    fields: Box::default()
                })
                .is_err()
            );
            let convert = Request::Convert {
                team: "t".into(),
                display: "Design".into(),
                slug: "design".into(),
            };
            assert!(
                matches!(s.manage(&Scope::Channel("g".into()),&convert)?,Reply::Converted(id) if id=="c")
            );
            Ok(())
        },
    )
}
fn user(s: &Session) -> Result<(Session, String)> {
    let name = format!("test{}", Uuid::new_v4().simple());
    let password = Uuid::new_v4().to_string() + "Qp!";
    response(s.request(reqwest::Method::POST, "users").json(
        &json!({"username":name,"email":format!("{name}@example.invalid"),"password":password}),
    ))?;
    let (peer, _) = authenticate(Some(Login {
        server: s.base.clone(),
        user: name.clone(),
        secret: password,
        code: String::new(),
        ..Login::default()
    }))
    .map_err(|e| e.summary)?;
    Ok((peer, name))
}
fn check_details(s: &Session, scope: &Scope) -> Result<()> {
    let Reply::Info(info) = s.manage(scope, &Request::Inspect)? else {
        return Err("missing details");
    };
    assert!(info.access == Access::Admin);
    assert!(info.allows(Right::Edit) && info.allows(Right::Roles) && info.allows(Right::Add));
    let mut fields = info.fields.clone();
    fields.display = "Visual review".into();
    fields.purpose = "Manage project reviews".into();
    if !scope.team() {
        fields.slug = "review-room".into();
        fields.header = "New topic".into();
    }
    s.manage(
        scope,
        &Request::Edit {
            base: Box::new(info.fields),
            fields: Box::new(fields.clone()),
        },
    )?;
    let Reply::Info(updated) = s.manage(scope, &Request::Inspect)? else {
        return Err("missing update");
    };
    assert!(updated.fields == fields);
    Ok(())
}
fn check_members(s: &Session, scope: &Scope, team: &str, peer: &str, name: &str) -> Result<()> {
    let members = |invite, term: &str| {
        s.manage(
            scope,
            &Request::Members(Query {
                term: term.into(),
                invite,
                team: team.into(),
                page: 0,
            }),
        )
    };
    let Reply::Members(found) = members(true, name)? else {
        return Err("invite search");
    };
    assert!(found.rows.iter().any(|r| r.profile.id == peer));
    members(true, "")?;
    let add = Request::Add(vec![peer.into(), peer.into()]);
    assert!(matches!(s.manage(scope,&add)?,Reply::Invited(r) if r.added==1 && r.failed.is_empty()));
    assert!(matches!(s.manage(scope,&add)?,Reply::Invited(r) if r.existing==1 && r.added==0));
    let Reply::Members(joined) = members(true, name)? else {
        return Err("existing search");
    };
    assert!(joined.rows.iter().any(|r| r.profile.id == peer && r.joined));
    let Reply::Members(all) = members(false, "")? else {
        return Err("members");
    };
    assert!(all.rows.iter().any(|p| p.profile.id == peer && !p.admin));
    s.manage(scope, &Request::Admin(peer.into(), true))?;
    let Reply::Members(filtered) = members(false, name)? else {
        return Err("search members");
    };
    assert_eq!(filtered.rows.len(), 1);
    assert!(filtered.rows[0].admin && filtered.rows[0].profile.id == peer);
    s.manage(scope, &Request::Admin(peer.into(), false))?;
    Ok(())
}
pub fn exercise(s: &Session, team: &str) -> Result<()> {
    let (peer, name) = user(s)?;
    let t = Scope::Team(team.into());
    check_details(s, &t)?;
    check_members(s, &t, team, &peer.me, &name)?;
    crate::teams::icon::tests::exercise(s, &peer, team)?;
    crate::discover::tests::exercise(s, &peer, team)?;
    let (other, _) = user(s)?;
    s.manage(&t, &Request::Add(vec![other.me.clone()]))?;
    crate::discover::chats::tests::exercise(s, &peer, &other, team, &name)?;
    let Event::Opened(_, room) =
        s.directory(team.into(), Directory::Create("Manage tests".into(), false))?
    else {
        return Err("room");
    };
    let c = Scope::Channel(room);
    check_details(s, &c)?;
    check_members(s, &c, team, &peer.me, &name)?;
    s.manage(&c, &Request::Remove(peer.me.clone()))?;
    s.manage(&c, &Request::Add(vec![peer.me.clone()]))?;
    assert!(matches!(peer.manage(&c, &Request::Leave)?, Reply::Left));
    s.manage(&c, &Request::Privacy(true))?;
    assert!(matches!(s.manage(&c, &Request::Archive)?, Reply::Archived));
    let Reply::Archives(archived, _) = s.manage(&t, &Request::Archives(0))? else {
        return Err("archive list");
    };
    assert!(archived.iter().any(|r| r.id == c.id()));
    crate::archive::tests::exercise(s, &peer, team, c.id())?;
    exercise_archived(s, &peer, team)?;
    s.manage(&c, &Request::Restore)?;
    assert!(matches!(peer.manage(&t, &Request::Leave)?, Reply::Left));
    crate::teams::tests::exercise(s, &peer)?;
    Ok(())
}

#[test]
fn existing_members_win_races_and_never_appear_as_addable() -> Test {
    let other = json!({"id":"peer","username":"peer","roles":"system_admin"});
    let first=Exchange::new("POST","users/search",json!([
        {"id":"reader"},other,{"id":"new","username":"new"}
    ])).expect(json!({"not_in_channel_id":"c","team_id":"t","term":"pe","limit":100,"allow_inactive":false}));
    let second = Exchange::new(
        "POST",
        "users/search",
        json!([
            other,other,{"id":"reader"},{"id":"gone","delete_at":1},
            {"id":"guest","roles":"system_guest","username":"guest"}
        ]),
    )
    .expect(json!({"in_channel_id":"c","term":"pe","limit":100,"allow_inactive":false}));
    fixture::run(vec![first, second], |s| {
        let query = Query {
            term: "@pe".into(),
            team: "t".into(),
            invite: true,
            page: 0,
        };
        let Reply::Members(found) =
            s.manage(&Scope::Channel("c".into()), &Request::Members(query))?
        else {
            return Err("no members".into());
        };
        let rows: Vec<_> = found
            .rows
            .iter()
            .map(|r| {
                (
                    r.profile.id.as_str(),
                    r.joined,
                    r.guest,
                    r.profile.system_admin,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("new", false, false, false),
                ("peer", true, false, true),
                ("guest", true, true, false)
            ]
        );
        Ok(())
    })
}

#[test]
fn stale_and_unprivileged_member_controls_send_no_changes() -> Test {
    let peer = "teams/t/members/peer";
    let valid = json!({"team_id":"t","user_id":"peer","scheme_user":true,"scheme_admin":false});
    let mut list = vec![
        Exchange::new("GET", peer, json!({"team_id":"x","user_id":"peer"})),
        Exchange::new(
            "GET",
            peer,
            json!({"team_id":"t","user_id":"peer","delete_at":4}),
        ),
        Exchange::new("GET", peer, valid.clone()),
    ];
    for _ in 0..2 {
        list.extend([
            Exchange::new("GET", peer, valid.clone()),
            Exchange::new("GET", "teams/t", json!({"id":"t"})),
            Exchange::new("GET", "teams/t/stats", json!({})),
            Exchange::new(
                "GET",
                "teams/t/members/reader",
                json!({"user_id":"reader","team_id":"t","roles":"team"}),
            ),
            Exchange::new("GET", "users/me", json!({"id":"reader","roles":"user"})),
            Exchange::new(
                "POST",
                "roles/names",
                json!([{"name":"team","permissions":[]},{"name":"user","permissions":[]}]),
            ),
        ]);
    }
    fixture::run(list, |s| {
        let target = Scope::Team("t".into());
        for request in [
            Request::Remove("peer".into()),
            Request::Remove("peer".into()),
            Request::Admin("peer".into(), false),
            Request::Admin("peer".into(), true),
            Request::Remove("peer".into()),
        ] {
            assert!(s.manage(&target, &request).is_err());
        }
        Ok(())
    })
}

fn membership_change(peer: &Session, c: &Scope) -> Result<ArchiveMembership> {
    let Reply::Info(info) = peer.manage(c, &Request::Inspect)? else {
        return Err("no archive details");
    };
    info.archive_membership
        .ok_or("no archive membership action")
}
fn exercise_archived(s: &Session, peer: &Session, team: &str) -> Result<()> {
    for private in [false, true] {
        let form = crate::discover::Creation {
            display: if private { "Private past" } else { "Open past" }.into(),
            private,
            ..crate::discover::Creation::default()
        };
        let room = Scope::Channel(s.create_room(team, &form)?);
        if private {
            s.manage(&room, &Request::Add(vec![peer.me.clone()]))?;
        }
        s.manage(&room, &Request::Archive)?;
        if !private {
            let change = membership_change(peer, &room)?;
            assert!(change.joining() && !change.private());
            let join = Request::ArchiveMembership(change);
            assert!(peer.manage(&Scope::Team(team.into()), &join).is_err());
            assert!(matches!(peer.manage(&room, &join)?, Reply::Changed));
            assert!(peer.manage(&room, &join).is_err());
        }
        let change = membership_change(peer, &room)?;
        assert!(!change.joining() && change.private() == private);
        let stale = Request::ArchiveMembership(change);
        s.manage(&room, &Request::Restore)?;
        assert!(peer.manage(&room, &stale).is_err());
        s.manage(&room, &Request::Archive)?;
        assert!(peer.manage(&room, &stale).is_err());
        let leave = Request::ArchiveMembership(membership_change(peer, &room)?);
        assert!(matches!(peer.manage(&room, &leave)?, Reply::Left));
        if private {
            assert!(peer.manage(&room, &Request::Inspect).is_err());
        } else {
            assert!(membership_change(peer, &room)?.joining());
        }
    }
    Ok(())
}

#[test]
fn archived_join_requires_a_public_unrestricted_room_and_confirmed_nonmembership() -> Test {
    let mut script = vec![];
    for (status, private, restricted, allow) in [
        (500, false, false, true),
        (403, true, false, true),
        (404, false, true, true),
        (403, false, false, false),
        (403, false, false, true),
    ] {
        script.extend([
            Exchange::new("GET","channels/c",json!({"id":"c","display_name":"Project","team_id":"t","delete_at":43,
                "type":if private{"P"}else{"O"},"policy_enforced":restricted})),
            Exchange::new("GET","channels/c/stats",json!({"member_count":2})),
            Exchange::new("GET","channels/c/members/reader",json!({})).status(status),
            Exchange::new("GET","users/me",json!({"id":"reader","roles":"user"})),
            Exchange::new("GET","teams/t/members/reader",json!({"user_id":"reader","team_id":"t","roles":"member"})),
            Exchange::new("POST","roles/names",json!([{"name":"user","permissions":[]},
                {"name":"member","permissions":if allow{vec!["join_public_channels"]}else{vec![]}}]))
        ]);
    }
    fixture::run(script, |s| {
        for i in 0..5 {
            let info = s.inspect(&Scope::Channel("c".into()), "channels/c")?;
            assert_eq!(
                info.archive_membership
                    .is_some_and(|change| change.joining()),
                i == 4
            );
        }
        Ok(())
    })
}
