use super::*;
use crate::{
    Command, Event,
    fixture::{self, Exchange, Test},
    manage::{self, Scope},
};
use uuid::Uuid;

#[test]
fn team_address_and_name_limits() -> Result<()> {
    let slug = address("   A first / Team      2!  ");
    assert_eq!(slug, "a-first-team-2");
    validate("A first Team 2", &slug)?;
    assert_eq!(address(&"Ab_".repeat(90)).len(), 64);
    assert!(validate("x", "address").is_err());
    for word in [
        "signup1",
        "help",
        "a_",
        "0a",
        "Ab",
        "end-",
        "a",
        &"e".repeat(65),
    ] {
        assert!(validate("Some team", word).is_err());
    }
    Ok(())
}

#[test]
fn checks_identity_and_does_not_leak_invite_tokens_on_error() -> Test {
    let joined = json!({"team_id":"expected","user_id":"reader"});
    let route = "teams/members/invite?token=redacted";
    fixture::run(
        vec![
            Exchange::new("POST", route, joined),
            Exchange::new("POST", route, json!({"message":"redacted"})).status(403),
            Exchange::new(
                "GET",
                "teams/invite/abc",
                json!({"id":"expected","display_name":"Invite","name":"invite"}),
            ),
            Exchange::new(
                "POST",
                "teams/members/invite?invite_id=abc",
                json!({"team_id":"changed","user_id":"reader"}),
            ),
            Exchange::new(
                "POST",
                "teams/expected/members",
                json!({"user_id":"peer","team_id":"expected"}),
            ),
            Exchange::new("POST", "teams", json!({})).status(400),
            Exchange::new("POST", "teams", json!({"id":"../path"})),
            Exchange::new("POST", "teams/expected/regenerate_invite_id", json!({})),
        ],
        |s| {
            let offer =
                s.preview_invite(&format!("{}/signup_user_complete/?t=redacted", s.base))?;
            assert!(offer.team.is_none());
            s.me = "different".into();
            assert!(s.accept_invite(&offer).is_err());
            s.me = "reader".into();
            assert_eq!(s.accept_invite(&offer)?, "expected");
            assert!(
                s.accept_invite(&offer)
                    .is_err_and(|e| !e.contains("redacted"))
            );
            let offer = s.preview_invite("abc")?;
            assert!(s.accept_invite(&offer).is_err());
            for id in ["expected", "bad/id"] {
                assert!(s.enroll(&Request::Join(id.into())).is_err());
            }
            let create = Request::Create {
                display: "Cloud".into(),
                slug: "cloud".into(),
                open: false,
            };
            assert!(s.enroll(&create).is_err());
            assert!(s.enroll(&create).is_err());
            assert!(
                s.manage(
                    &Scope::Team("expected".into()),
                    &manage::Request::ResetInvite
                )
                .is_err()
            );
            Ok(())
        },
    )
}

#[test]
fn filters_private_archived_and_group_only_teams_and_pages_search_locally() -> Test {
    let rows:Vec<_>=(0..44).map(|i|json!({"id":format!("id{i}"),"name":format!("slug{i}"),"display_name":"Space","allow_open_invite":i!=0,"delete_at":i32::from(i==1),"group_constrained":i==2})).collect();
    fixture::run(
        vec![
            Exchange::new(
                "GET",
                "teams?page=0&per_page=40&for_directory=true",
                json!(rows),
            ),
            Exchange::new("POST", "teams/search", json!({"teams":rows}))
                .expect(json!({"term":"test","for_directory":true,"allow_open_invite":true})),
            Exchange::new("POST", "teams/search", json!({})),
        ],
        |s| {
            let Reply::List { rows, more } = s.find_teams("", 0)? else {
                return Err("list".into());
            };
            assert!(more && rows.len() == 41);
            let Reply::List { rows, more } = s.find_teams("test", 1)? else {
                return Err("search".into());
            };
            assert!(!more && rows.len() == 1 && rows[0].item.slug == "slug43");
            assert!(s.find_teams("test", 0).is_err());
            Ok(())
        },
    )
}
pub fn exercise(owner: &Session, peer: &Session) -> Result<()> {
    let name = format!("lab{}", Uuid::new_v4().simple());
    let Event::Enrolled(42, Ok(Reply::Joined(id))) = owner.execute(Command::Enroll(
        42,
        Request::Create {
            display: name.clone(),
            slug: name.clone(),
            open: true,
        },
    ))?
    else {
        return Err("team creation");
    };
    let scope = Scope::Team(id.clone());
    let Reply::List { rows, .. } = peer.enroll(&Request::Browse {
        term: name,
        page: 0,
    })?
    else {
        return Err("teams search");
    };
    assert!(rows.iter().any(|r| r.item.id == id));
    assert!(matches!(peer.enroll(&Request::Join(id.clone()))?,Reply::Joined(t) if t==id));
    peer.manage(&scope, &manage::Request::Leave)?;
    let invite = || {
        let manage::Reply::Info(info) = owner.manage(&scope, &manage::Request::Inspect)? else {
            return Err("team info");
        };
        invite_link(&owner.base, &info.invite).ok_or("team invite")
    };
    let old = invite()?;
    owner.manage(&scope, &manage::Request::ResetInvite)?;
    let link = invite()?;
    assert_ne!(old, link);
    assert!(peer.enroll(&Request::Preview(old)).is_err());
    let Reply::Review(offer) = peer.enroll(&Request::Preview(link))? else {
        return Err("review");
    };
    assert!(offer.team.as_ref().is_some_and(|t| t.item.id == id));
    assert!(matches!(peer.enroll(&Request::Accept(offer))?,Reply::Joined(t) if t==id));
    Ok(())
}
