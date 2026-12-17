use super::*;
use crate::{
    Command, Event,
    fixture::{self, Exchange, Test},
    transfer::Id,
};
use serde_json::json;

fn get(route: &str, data: Value) -> Exchange {
    Exchange::new("GET", route, data)
}
fn execute(s: &Session, job: Request) -> Result<Reply> {
    let id = Id::new_v4();
    let Event::Security(ticket, r) = s.execute(Command::Security(id, Box::new(job)))? else {
        return Err("Missing response");
    };
    assert_eq!(id, ticket);
    r.map(|p| *p)
}
#[test]
fn active_sessions_filter_tokens_and_bind_each_revocation_to_its_owner() -> Test {
    let data = json!([
        {"user_id":"reader","id":"token","props":{"type":"UserAccessToken"}},
        {"user_id":"reader","id":"ios","device_id":"apple:r","create_at":3,"last_activity_at":4},
        {"user_id":"reader","id":"droid","device_id":"android:r","create_at":11,"last_activity_at":12},
        {"user_id":"reader","id":"desktop","create_at":5,"last_activity_at":17,"expires_at":51,
         "props":{"browser":"Firefox", "platform":"Linux","os":"Linux 6.0","csrf":"irrelevant"}}
    ]);
    let revoke = |status| {
        Exchange::new("POST", "users/me/sessions/revoke", json!({"status":status}))
            .expect(json!({"session_id":"desktop"}))
    };
    fixture::run(
        vec![
            get("users/me/sessions", data),
            revoke("MISSING"),
            revoke("OK"),
        ],
        |s| {
            assert!(!Request::Sessions.writing());
            let Reply::Sessions(rows) = execute(s, Request::Sessions)? else {
                return Err("Expected devices".into());
            };
            assert_eq!(rows.len(), 3);
            assert!(rows[1].mobile && rows[2].mobile);
            assert_eq!(rows[2].platform, "iOS");
            assert_eq!(rows[1].platform, "Android");
            let d = &rows[0];
            assert!(!d.mobile && !d.oauth);
            assert_eq!(d.browser, "Firefox");
            assert_eq!(d.target.id(), "desktop");
            assert_eq!(d.system, "Linux 6.0");
            assert_eq!((d.first, d.last, d.expires), (5, 17, 51));
            let job = || Request::Revoke(d.target.clone());
            assert!(job().writing());
            let base = s.base.clone();
            s.base.push_str("/another");
            assert!(execute(s, job()).is_err());
            s.base = base;
            s.me = "other".into();
            assert!(execute(s, job()).is_err());
            s.me = "reader".into();
            assert!(execute(s, job()).is_err());
            assert!(matches!(execute(s, job()), Ok(Reply::Revoked)));
            Ok(())
        },
    )
}
#[test]
fn validates_ownership_malformed_records_and_server_permissions() -> Test {
    let devices = "users/me/sessions";
    fixture::run(
        vec![
            get(devices, json!([{"id":"d","user_id":"someone"}])),
            get(devices, json!([{"id":"../d","user_id":"reader"}])),
            get(devices, json!({"id":"d"})),
            get(devices, Value::Null),
            get(devices, json!({"message":"Private information"})).status(403),
        ],
        |s| {
            for _ in 0..3 {
                assert!(execute(s, Request::Sessions).is_err());
            }
            assert!(
                matches!(execute(s,Request::Sessions),Ok(Reply::Sessions(list)) if list.is_empty())
            );
            assert!(execute(s, Request::Sessions).is_err_and(|e| !e.contains("Private")));
            Ok(())
        },
    )
}
#[test]
fn paged_audit_retains_session_and_ip_without_private_parameters() -> Test {
    let login = json!({"action":"/api/v4/users/login","session_id":"desk","ip_address":"::1",
        "user_id":"reader","create_at":72,"extra_info":"success - private"});
    let mut list = vec![login.clone(); 50];
    list[1]["extra_info"] = json!("attempt");
    list[2]["extra_info"] = json!("failure");
    list[3]["extra_info"] = Value::Null;
    list[5]["extra_info"] = json!("authenticated");
    list[4]["session_id"] = json!("bad/id");
    list[4]["action"] = json!("/other?private");
    fixture::run(
        vec![
            get("users/me/audits?page=0&per_page=50", json!(list)),
            get("users/me/audits?page=1&per_page=50", json!([login])),
        ],
        |s| {
            for page in [0, 1] {
                let Reply::History(history) = execute(s, Request::History(page))? else {
                    return Err("Expected activity".into());
                };
                assert_eq!(history.index, page);
                assert_eq!(history.more, page == 0);
                let d = &history.rows[0];
                assert_eq!(d.ip, "::1");
                assert_eq!(d.at, 72);
                assert_eq!(d.session, "desk");
                assert_eq!(d.action, "Signed in");
                if page == 0 {
                    let rows = &history.rows;
                    assert_eq!(rows[1].action, "Sign-in attempt");
                    assert_eq!(rows[2].action, "Sign-in failed");
                    assert_eq!(rows[3].action, "Sign in");
                    assert_eq!(rows[5].action, "Credentials accepted");
                    assert_eq!(rows[4].action, "/other");
                    assert_eq!(rows[4].session, "—");
                }
            }
            Ok(())
        },
    )
}
#[test]
fn only_deauthorizes_on_our_origin_with_a_client_id() -> Test {
    let app = json!({"id":"digest","name":"Daily \u{202e} digest","description":"Personal news",
        "homepage":"https://external.invalid","client_secret":"unused"});
    let remove = || {
        Exchange::new("POST", "oauth/deauthorize", json!({"status":"OK"}))
            .site()
            .expect(json!({"client_id":"digest"}))
    };
    fixture::run(
        vec![
            get(
                "users/me/oauth/apps/authorized?page=2&per_page=50",
                json!([app]),
            ),
            remove().status(403),
            remove(),
        ],
        |s| {
            let Reply::Apps(list) = execute(s, Request::Apps(2))? else {
                return Err("Expected applications".into());
            };
            assert_eq!(list.index, 2);
            let d = &list.rows[0];
            assert_eq!(d.name, "Daily  digest");
            assert_eq!(d.description, "Personal news");
            assert_eq!(d.site, "https://external.invalid");
            let job = || Request::Disconnect(d.target.clone());
            assert!(job().writing());
            assert!(execute(s, job()).is_err());
            assert!(matches!(execute(s, job()), Ok(Reply::Disconnected)));
            Ok(())
        },
    )
}
mod admission;
mod identity;
mod tokens;
