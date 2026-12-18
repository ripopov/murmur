use super::*;
use crate::{
    fixture::{self, Exchange, Test},
    manage::{Reply, Request},
};

fn config() -> Capabilities {
    Capabilities::parse(
        &json!({"EnableEmailInvitations":"true","BuildEnterpriseReady":true,
        "EnableGuestAccounts":"true","EnableGuestMagicLink":true}),
        "",
    )
}

fn eligible(grants: &Value) -> Vec<Exchange> {
    vec![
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
            json!([{"name":"user","permissions":[]},{"name":"team","permissions":grants}]),
        )
        .expect(json!(["team", "user"])),
    ]
}

fn load() -> Vec<Exchange> {
    let mut list = eligible(&json!([
        "invite_guest",
        "invite_user",
        "add_user_to_team",
        "manage_public_channel_members"
    ]));
    let rooms = json!([
        {"team_id":"t","id":"a","name":"public","type":"O","display_name":"Public","policy_enforced":true,"policy_actions":{"membership":false}},
        {"team_id":"t","id":"b","name":"locked","type":"P","display_name":"Locked"},
        {"team_id":"t","id":"c","name":"other","type":"P","display_name":"Other"},
        {"team_id":"t","id":"d","name":"gate","type":"O","display_name":"Gate","policy_enforced":true},
        {"team_id":"t","id":"e","name":"group","type":"O","display_name":"Group","group_constrained":true},
        {"team_id":"t","id":"g","name":"gone","type":"O","display_name":"Gone","delete_at":10},
        {"team_id":"t","id":"f","name":"not-mine","type":"O","display_name":"Hidden"},
        {"team_id":"t","id":"h","name":"empty","type":"O","display_name":""},
        {"team_id":"x","id":"i","name":"other-team","type":"O","display_name":"Outside"},
        {"team_id":"","id":"j","type":"D"},
    ]);
    let members = rooms
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            json!({
                "user_id":if r["id"]=="f" {"other"}else{"reader"},
                "channel_id":r["id"], "roles":if r["id"]=="b" {"admin basic"}else{"basic"}
            })
        })
        .collect();
    list.extend([
        Exchange::new("GET","users/me/teams/t/channels",rooms),
        Exchange::new("GET","users/me/teams/t/channels/members",Value::Array(members)),
        Exchange::new("POST","roles/names",json!([{"name":"admin","permissions":["manage_private_channel_members"]},{"name":"basic","permissions":[]}]))
            .expect(json!(["admin","basic"])),
    ]);
    list
}

fn team() -> Scope {
    Scope::Team("t".into())
}

#[test]
fn visibility_follows_live_team_and_channel_grants() -> Test {
    let mut script = eligible(&json!(["invite_user", "add_user_to_team"]));
    script.extend(load());
    script.extend(eligible(&json!([])));
    fixture::run(script, |s| {
        let Reply::Info(info) = s.manage(&team(), &Request::Inspect)? else {
            return Err(ACCESS.into());
        };
        assert!(Access::for_team(&info, &s.config).is_none());
        s.config = config();
        let rights = Access::for_team(&info, &s.config).ok_or(ACCESS)?;
        assert!(rights.members && !rights.guests && !rights.magic);
        let Reply::Audience(mut audience) = s.manage(&team(), &Request::EmailOptions)? else {
            return Err(ACCESS.into());
        };
        assert!(audience.access.magic);
        assert_eq!(
            audience
                .channels
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            ["d", "b", "a"]
        );
        let channel = |id: &str| BTreeSet::from([id.to_owned()]);
        let mail = "user@example.invalid";
        for id in ["c", "d", "f", "g", "i", "j"] {
            assert!(matches!(
                audience.review(Kind::Guest, mail, &channel(id), ""),
                Err(CHANNELS)
            ));
        }
        assert!(
            audience
                .review(Kind::Guest, mail, &BTreeSet::new(), "")
                .is_err()
        );
        let approved = audience.review(Kind::GuestLink, mail, &channel("b"), " Welcome ")?;
        assert_eq!(approved.message(), "Welcome");
        assert!(approved.channels()[0].private);
        audience.channels[1].name = "Changed".into();
        assert_eq!(approved.check(&audience), Err(CHANNELS));
        audience.access.magic = false;
        assert_eq!(approved.check(&audience), Err(ACCESS));
        assert!(matches!(
            audience.review(Kind::GuestLink, mail, &channel("a"), ""),
            Err(ACCESS)
        ));
        let submit = Request::SendEmail(Box::new(approved));
        assert!(matches!(
            s.manage(&Scope::Team("x".into()), &submit),
            Err(ACCESS)
        ));
        assert!(s.manage(&Scope::Channel("a".into()), &submit).is_err());
        assert!(matches!(s.manage(&team(), &submit), Err(ACCESS)));
        Ok(())
    })
}

#[test]
fn email_parser_checks_complete_addresses_and_collapses_case_variants() {
    assert_eq!(
        addresses(" ONE+news@example.invalid,one+NEWS@example.invalid; two@example.invalid\n"),
        Ok(vec![
            "one+news@example.invalid".into(),
            "two@example.invalid".into()
        ])
    );
    for bad in [
        "",
        "  ;;,",
        "missing",
        "local@",
        "x@y@z",
        "<name@example.invalid>",
        "x@[127.0.0.1]",
        "good@example.invalid, broken",
        "user\0@example.invalid",
    ] {
        assert_eq!(addresses(bad), Err(ADDRESS), "{bad:?}");
    }
}

#[test]
fn exact_member_guest_and_magic_link_requests_keep_per_recipient_status() -> Test {
    let mut script = load();
    let cases = [
        (Kind::Member, "invite/email?graceful=true", "channelIds"),
        (Kind::Guest, "invite-guests/email?graceful=true", "channels"),
        (
            Kind::GuestLink,
            "invite-guests/email?graceful=true&guest_magic_link=true",
            "channels",
        ),
    ];
    let emails = [
        "one@example.invalid",
        "two@example.invalid",
        "three@example.invalid",
    ];
    for (_, endpoint, key) in cases {
        script.extend(load());
        script.push(Exchange::new("POST",&format!("teams/t/{endpoint}"),json!([
            {"email":"ONE@EXAMPLE.invalid","error":null},
            {"email":emails[1],"error":{"id":"api.team.invite_members.invalid_email.app_error","message":"secret server data"}},
            {"email":"unexpected@example.invalid","error":null},
        ])).expect(json!({"emails":emails,(key):["b","a"],"message":"Welcome"})));
    }
    fixture::run(script, |s| {
        s.config = config();
        let audience = s.mail_audience(&team(), "teams/t")?;
        for (kind, _, _) in cases {
            let letter = audience.review(
                kind,
                &emails.join(","),
                &BTreeSet::from(["a".into(), "b".into()]),
                "Welcome",
            )?;
            assert!(letter.kind() == kind);
            assert_eq!(letter.addresses(), emails);
            let Reply::Delivery(report) =
                s.manage(&team(), &Request::SendEmail(Box::new(letter)))?
            else {
                return Err(ACCESS.into());
            };
            assert_eq!(report.recipients[0].1, Delivery::Accepted);
            assert_eq!(
                report.recipients[1].1,
                Delivery::Refused("Address or domain not allowed")
            );
            assert_eq!(report.recipients[2].1, Delivery::Unknown);
            assert_eq!(report.failed(), [emails[1]]);
        }
        Ok(())
    })
}

#[test]
fn ambiguous_receipts_never_retry_unconfirmed_delivery() -> Test {
    let invitation = Invitation {
        team: "t".into(),
        kind: Kind::Member,
        addresses: vec!["user@example.invalid".into()],
        channels: vec![],
        message: String::new(),
    };
    let statuses = [400, 403, 429, 502, 200];
    fixture::run(
        statuses
            .iter()
            .map(|n| Exchange::new("GET", "fixture", json!({})).status(*n))
            .collect(),
        |s| {
            for code in statuses {
                let report = Report::from_response(&invitation, s.get("fixture").send());
                assert_eq!(
                    report.failed().len(),
                    usize::from((400..500).contains(&code))
                );
            }
            let failed = Report::from_response(&invitation, s.http.external("bad url").send());
            assert_eq!(failed.recipients[0].1, Delivery::Unknown);
            Ok(())
        },
    )?;
    let item = |e: Value| json!({"email":"user@example.invalid","error":e});
    for id in [
        "deactivated",
        "already_invited",
        "unable_to_send",
        "permission",
        "other",
    ] {
        let rejected = item(json!({"id":id}));
        assert_eq!(
            Report::from_rows(&invitation, &json!([rejected]))
                .failed()
                .len(),
            1
        );
    }
    for bad in [
        json!([item(Value::Null), item(Value::Null)]),
        json!([{}, item(json!(false))]),
        json!([{"email":"user@example.invalid"}]),
    ] {
        assert_eq!(
            Report::from_rows(&invitation, &bad).recipients[0].1,
            Delivery::Unknown
        );
    }
    Ok(())
}

#[test]
fn guest_options_require_server_configuration_and_an_active_entitlement() -> Test {
    let settings = json!({"EnableEmailInvitations":true,"BuildEnterpriseReady":true,
        "EnableGuestAccounts":"true","EnableGuestMagicLink":true});
    let licenses = [
        json!({"IsLicensed":false,"GuestAccounts":"true"}),
        json!({"IsLicensed":true,"GuestAccounts":"false"}),
        json!({"IsLicensed":"true","GuestAccounts":true}),
    ];
    let mut exchanges = Vec::new();
    for license in licenses {
        exchanges.push(Exchange::new(
            "GET",
            "config/client?format=old",
            settings.clone(),
        ));
        exchanges.push(Exchange::new("GET", "license/client?format=old", license));
    }
    fixture::run(exchanges, |s| {
        for entitled in [false, false, true] {
            let config = s.configure();
            assert!(config.enabled(Feature::EmailInvitations));
            assert_eq!(config.enabled(Feature::GuestAccounts), entitled);
        }
        Ok(())
    })
}
