use super::super::tokens::{Expiry, Lifetime, Operation, Status, Tokens, granted};
use super::*;
use jiff::{Timestamp, Zoned, civil::date};

const DAY: i64 = 86_400_000;
const PAGE: &str = "users/me/tokens?page=1&per_page=50";
const ROW: &str = "users/tokens/testid";
const CONFIG: &str = "config/client?format=old";

fn me() -> Exchange {
    get(
        "users/me",
        json!({"id":"reader","roles":"system_user system_user_access_token"}),
    )
}
fn config() -> Exchange {
    get(
        CONFIG,
        json!({"EnableUserAccessTokens":"true","MaximumPersonalAccessTokenLifetimeDays":"0"}),
    )
}
fn record(active: bool) -> Value {
    json!({"user_id":"reader","description":"Calendar","id":"testid","is_active":active})
}
fn post(path: &str, data: Value) -> Exchange {
    Exchange::new("POST", path, data).expect(json!({"token_id":"testid"}))
}
fn change(path: &str) -> Exchange {
    post(&format!("users/tokens/{path}"), json!({"status":"OK"}))
}
fn create(response: Value) -> Exchange {
    Exchange::new("POST", "users/me/tokens", response).expect(json!({"description":"Calendar"}))
}
fn list(s: &Session) -> Result<Tokens> {
    let Reply::Tokens(page) = execute(s, Request::Tokens(1))? else {
        return Err("Missing tokens");
    };
    Ok(page)
}

#[test]
fn presets_respect_local_time_dst_and_exact_server_lifetime() -> Test {
    let now: Zoned = "2025-03-03T11:00-05:00[America/New_York]".parse()?;
    let today = now.date();
    let at = now.timestamp().as_millisecond();
    let policy = |v: Value| Lifetime::parse(&json!({"MaximumPersonalAccessTokenLifetimeDays":v}));
    let short = policy(json!(3))?;
    let week = policy(json!("7"))?;
    let month = policy(json!(30))?;
    let free = Lifetime::parse(&Value::Null)?;
    assert!(policy(json!("oops")).is_err());
    assert_eq!(short.max_days(), Some(3));
    assert_eq!(short.initial(today), Expiry::Custom(Some(date(2025, 3, 6))));
    assert_eq!(week.initial(today), Expiry::Week);
    assert_eq!(month.initial(today), Expiry::Month);
    assert_eq!(free.initial(today), Expiry::Never);
    assert_eq!(month.resolve(Expiry::Month, &now)?, at + 30 * DAY);
    assert_eq!(week.resolve(Expiry::Week, &now)?, at + 7 * DAY);
    assert_eq!(free.resolve(Expiry::Never, &now)?, 0);
    for pick in [Expiry::Week, Expiry::Month, Expiry::Quarter, Expiry::Year] {
        assert!(free.allows(pick));
        assert!(!short.allows(pick));
        assert!(short.resolve(pick, &now).is_err());
        let expiry = free.resolve(pick, &now)?;
        let local = Timestamp::from_millisecond(expiry)?.to_zoned(now.time_zone().clone());
        assert_eq!(local.time(), jiff::civil::time(23, 59, 59, 999_000_000));
        assert_eq!(
            local.offset().seconds(),
            if pick == Expiry::Year {
                -18_000
            } else {
                -14_400
            }
        );
    }
    assert!(week.allows(Expiry::Week));
    assert!(!week.allows(Expiry::Never));
    assert_eq!(
        week.resolve(Expiry::Custom(Some(date(2025, 3, 10))), &now)?,
        at + 7 * DAY
    );
    for bad in [
        Expiry::Never,
        Expiry::Custom(None),
        Expiry::Custom(Some(date(2025, 3, 2))),
        Expiry::Custom(Some(date(2025, 3, 11))),
    ] {
        assert!(week.resolve(bad, &now).is_err());
    }
    Ok(())
}

#[test]
fn create_rotate_disable_enable_and_revoke_separate_secrets_from_rows() -> Test {
    let mut created = record(true);
    created["token"] = json!("a".repeat(26));
    let mut rotated = created.clone();
    rotated["token"] = json!("b".repeat(26));
    let mut soon = record(true);
    soon["expires_at"] = json!(4 * DAY);
    let list_page = json!([record(true), record(false), soon]);
    fixture::run(
        vec![
            me(),
            config(),
            get(PAGE, list_page),
            me(),
            config(),
            create(created),
            me(),
            config(),
            get(ROW, record(true)),
            post("users/tokens/rotate", rotated),
            me(),
            config(),
            get(ROW, record(true)),
            change("disable"),
            me(),
            config(),
            get(ROW, record(false)),
            change("enable"),
            me(),
            config(),
            get(ROW, record(true)),
            change("revoke"),
        ],
        |s| {
            assert!(!Request::Tokens(1).writing());
            let entries = list(s)?;
            assert_eq!(entries.page.index, 1);
            assert!(!entries.page.more);
            let rows = &entries.page.rows;
            let now = Timestamp::UNIX_EPOCH;
            assert_eq!(rows[0].status(now), Status::Active);
            assert_eq!(rows[1].status(now), Status::Disabled);
            assert_eq!(rows[2].status(now), Status::Expiring);
            assert_eq!(
                rows[2].status(Timestamp::from_millisecond(4 * DAY)?),
                Status::Expired
            );
            assert!(rows[1].regenerate(&entries, Expiry::Never).is_err());
            for bad in ["", "  ", "a\nb", &"ü".repeat(65), &"🙂".repeat(33)] {
                assert!(entries.create(bad, Expiry::Never).is_err());
            }
            let add = entries.create(" Calendar ", Expiry::Never)?;
            assert!(add.writing());
            let rotate = rows[0].regenerate(&entries, Expiry::Never)?;
            for (request, letter) in [(add, "a"), (rotate, "b")] {
                let Reply::Issued(issued) = execute(s, request)? else {
                    return Err("No secret".into());
                };
                assert_eq!(issued.token.id(), "testid");
                assert_eq!(issued.requested_expiry, 0);
                assert_eq!(issued.secret(), letter.repeat(26));
            }
            for (row, op) in [
                (0, Operation::Disable),
                (1, Operation::Enable),
                (0, Operation::Revoke),
            ] {
                assert!(
                    matches!(execute(s,rows[row].change(op)),Ok(Reply::TokenChanged(action)) if action==op)
                );
            }
            Ok(())
        },
    )
}

#[test]
fn token_role_and_target_are_rechecked_before_writes() -> Test {
    assert!(granted(&json!({"roles":"system_user system_admin"})));
    for row in [
        json!({"roles":"system_user token"}),
        json!({"roles":"system_user_access_token","remote_id":"foreign"}),
        json!({"roles":"system_admin","is_bot":true}),
        json!({"roles":"system_admin","delete_at":1}),
    ] {
        assert!(!granted(&row));
    }
    let mut other = record(true);
    other["user_id"] = json!("foreign");
    let mut malformed = record(true);
    malformed["expires_at"] = json!(-1);
    let mut entries = vec![me(), config(), get(PAGE, json!([record(true)]))];
    for wrong in [other, malformed, json!({"id":"abc","user_id":"reader"})] {
        entries.extend([me(), config(), get(PAGE, json!([wrong]))]);
    }
    entries.extend([
        get("users/me", json!({"id":"reader","roles":"system_user"})),
        me(),
        get(CONFIG, json!({"EnableUserAccessTokens":"false"})),
        me(),
        config(),
        get(ROW, record(false)),
        me(),
        config(),
        get(ROW, record(true)),
        me(),
        get(
            CONFIG,
            json!({"EnableUserAccessTokens":true,"MaximumPersonalAccessTokenLifetimeDays":7}),
        ),
    ]);
    fixture::run(entries, |s| {
        let first = list(s)?;
        let token = &first.page.rows[0];
        let revoke = || token.change(Operation::Revoke);
        let create = || first.create("Calendar", Expiry::Never);
        s.me = "different".into();
        assert!(execute(s, revoke()).is_err());
        assert!(execute(s, create()?).is_err());
        s.me = "reader".into();
        for _ in 0..3 {
            assert!(list(s).is_err());
        }
        for _ in 0..3 {
            assert!(execute(s, revoke()).is_err());
        }
        assert!(execute(s, token.change(Operation::Enable)).is_err());
        assert!(execute(s, create()?).is_err());
        Ok(())
    })
}

#[test]
fn never_expose_bad_issuance_or_error_details() -> Test {
    let mut script = vec![me(), config(), get(PAGE, json!([record(true)]))];
    for id in [
        "app.user_access_token.expires_at_required.app_error",
        "app.user_access_token.expires_at_in_past.app_error",
        "app.user_access_token.expires_at_too_far.app_error",
        "api.user.rotate_user_access_token.disabled_token.app_error",
        "unknown",
        "forbidden",
    ] {
        script.extend([
            me(),
            config(),
            create(json!({"id":id,"message":"private","token":"private"}))
                .status(if id == "forbidden" { 403 } else { 400 }),
        ]);
    }
    let mut wrong = record(true);
    wrong["id"] = json!("another");
    wrong["token"] = json!("x".repeat(26));
    script.extend([
        me(),
        config(),
        create(record(true)),
        me(),
        config(),
        get(ROW, record(true)),
        post("users/tokens/rotate", wrong),
    ]);
    fixture::run(script, |s| {
        let page = list(s)?;
        for _ in 0..7 {
            assert!(
                execute(s, page.create("Calendar", Expiry::Never)?)
                    .is_err_and(|e| !e.contains("private"))
            );
        }
        assert!(execute(s, page.page.rows[0].regenerate(&page, Expiry::Never)?).is_err());
        Ok(())
    })
}
