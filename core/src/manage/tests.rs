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
    response(s.http.post(format!("{}/api/v4/users", s.base)).json(
        &json!({"username":name,"email":format!("{name}@example.invalid"),"password":password}),
    ))?;
    let (peer, _) = authenticate(Some(Login {
        server: s.base.clone(),
        user: name.clone(),
        secret: password,
        code: String::new(),
        ..Login::default()
    }))?;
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
    s.manage(&c, &Request::Restore)?;
    assert!(matches!(peer.manage(&t, &Request::Leave)?, Reply::Left));
    crate::teams::tests::exercise(s, &peer)?;
    Ok(())
}
