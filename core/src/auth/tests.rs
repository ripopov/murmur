use super::*;
use crate::fixture::{self, Exchange};
use serde_json::json;

fn public(route: &str, body: Value) -> Exchange {
    Exchange::new("POST", route, body).public()
}
#[test]
fn detect_server_type_before_sending_credentials() -> fixture::Test {
    assert_eq!(
        address("  Chat.Invalid/team/ ")?,
        "https://chat.invalid/team"
    );
    for invalid in [
        "",
        "http://chat.invalid",
        "a@b",
        "host/#secret",
        "a\\b",
        "a b",
        "a\nb",
        "/other",
    ] {
        assert!(address(invalid).is_err());
    }
    let probe = || Exchange::new("GET", "config/client?format=old", json!({})).public();
    fixture::run(vec![
        probe().status(302).header("Location: /api/v4/new\r\n"),
        Exchange::new("GET","new",json!({"SiteName":"Test   Site\n\u{202e}","EnableSignInWithLDAP":true,
            "EnableSignInWithUsername":"false","EnableSignInWithEmail":false,"LdapLoginFieldName":"Employee ID",
            "EnableSignUpWithOpenId":"true","OpenIdButtonText":"Company account","EnableSaml":true,
            "PasswordMinimumLength":"14","PasswordRequireSymbol":true,"EnableUserCreation":true,
            "EnableSignUpWithEmail":true,"TermsOfServiceLink":"https://example.invalid/tos",
            "PrivacyPolicyLink":"javascript:noop","ForgotPasswordLink":"https://a@b.invalid",
            "EnableGuestAccounts":true,"EnableGuestMagicLink":true})).public(),
        probe().status(302).header("Location: https://other.invalid/site\r\n"),
        probe().status(404),probe(),
    ],|session|{
        let site=Site::discover(&session.base)?;
        assert_eq!(site.name.trim(),"Test Site");
        assert_eq!(site.hint,"Employee ID");
        assert!(site.password && site.magic && site.signup==Signup::Invitation);
        assert!(site.terms.is_some() && site.reset_url.is_none() && site.privacy.is_none());
        assert_eq!(site.providers[0].title,"Company account");
        assert_eq!(site.providers[1].title,"SAML");
        assert_eq!(site.password_hint,"At least 14 characters, a symbol");
        assert!(site.begin(4).is_none());
        for _ in 0..3 {
            assert!(Site::discover(&session.base).is_err());
        }
        Ok(())
    })
}
#[test]
fn login_hints_and_private_error_messages() {
    for (data, hint) in [
        (
            json!({"EnableSignInWithEmail":"TRUE","EnableSignInWithUsername":false}),
            "Email",
        ),
        (
            json!({"EnableSignInWithEmail":false,"EnableSignInWithUsername":true}),
            "Username",
        ),
        (json!({"EnableLdap":true}), "LDAP login"),
        (json!({}), "Username or email"),
    ] {
        assert_eq!(Site::parse(String::new(), &data).hint, hint);
    }
    for key in [
        "api.user.login.inactive.app_error",
        "api.user.login.not_verified.app_error",
        "api.user.check_user_login_attempts.too_many.app_error",
        "api.user.login.client_side_cert.certificate.app_error",
        "api.user.login.blank_pwd.app_error",
        "api.user.check_user_mfa.bad_code.app_error",
        "invalid",
    ] {
        assert!(!login_error(&json!({"id":key,"message":"secret"})).contains("secret"));
    }
}

#[test]
fn authorization_code_bound_to_attempt_host_origin_and_installation() -> fixture::Test {
    let code = "a".repeat(64);
    fixture::run(
        vec![
            public("users/login/desktop_token", json!({"id":"reader"}))
                .expect(json!({"token":code}))
                .header("Token: synthetic\r\n"),
            public("users/login/desktop_token", json!({})).status(401),
        ],
        |session| {
            let site = Site::parse(
                session.base.clone(),
                &json!({"EnableSignUpWithGoogle":true}),
            );
            let mut browser = site.begin(0).ok_or("provider")?;
            let (target, nonce) = browser.url.split_once("?desktop_token=").ok_or("url")?;
            assert!(target.ends_with("/oauth/google/login"));
            let reply = format!(
                "{}/login/desktop?client_token={nonce}&server_token={code}",
                session.base
            );
            let native = reply.replacen("http:", "mattermost:", 1);
            let mut other = site.begin(0).ok_or("provider")?;
            assert!(other.accept(&reply).is_err());
            for bad in [
                reply.replace("http:", "https:"),
                reply.replace("127.0.0.1", "other.invalid"),
                reply.replace("/login/desktop", "/tenant/login/desktop"),
                reply.replace("127.0", "user@127.0"),
                format!("{reply}&server_token={code}"),
                format!("{reply}#secret"),
                reply.replace(&code, "x"),
                reply.replace(nonce, "wrong"),
                format!("{reply}\n{reply}"),
            ] {
                assert!(browser.accept(&bad).is_err());
            }
            let result = browser.accept(&native)?.run(&session.base)?;
            let Outcome::Signed(login) = result else {
                return Err("no session".into());
            };
            assert_eq!(login.server, session.base);
            assert!(login.user.is_empty() && login.secret == "synthetic");
            assert!(browser.accept(&reply).is_err());
            for base in ["https://other.invalid", &session.base] {
                let mut next = site.begin(0).ok_or("provider")?;
                let response = format!(
                    "{}/login/desktop?client_token={}&server_token={code}",
                    session.base,
                    next.url.split_once('=').ok_or("url")?.1
                );
                assert!(next.accept(&response)?.run(base).is_err());
            }
            Ok(())
        },
    )
}

#[test]
fn distinguish_vpn_outage_and_expired_session() -> fixture::Test {
    let probe = |status, body| Exchange::new("GET", "users/me", body).status(status);
    let expired = json!({"status_code":401,"id":"api.context.session_expired.app_error"});
    fixture::run(
        vec![
            probe(401, expired.clone()),
            probe(401, json!({})),
            probe(403, expired),
            probe(200, json!({"id":"../other"})),
            probe(200, json!({"id":"me"})),
        ],
        |session| {
            let request = || {
                who(session.get("users/me").send().map_err(|_| OFFLINE)?, &[])
                    .map_err(|e| e.summary)
            };
            assert_eq!(request().err(), Some(EXPIRED));
            assert_eq!(request().err(), Some(INTERRUPTED));
            assert_eq!(request().err(), Some(INTERRUPTED));
            assert!(request().is_err());
            assert_eq!(request()?.0, "me");
            Ok(())
        },
    )
}

#[test]
fn email_actions_and_guest_login_routes_are_distinct() -> fixture::Test {
    let code = "g".repeat(64);
    let account = "test@example.invalid";
    let ok = json!({"status":"OK"});
    let send = |path: &str| public(path, ok.clone()).expect(json!({"email":account}));
    fixture::run(
        vec![
            send("users/password/reset/send"),
            send("users/email/verify/send"),
            public("users/password/reset", ok.clone())
                .expect(json!({"token":code,"new_password":"replaced"})),
            public("users/email/verify", ok.clone()).expect(json!({"token":code})),
            public("users/login/type", json!({"auth_service":"magic_link"}))
                .expect(json!({"login_id":account})),
            public("users/login", json!({}))
                .expect(json!({"magic_link_token":code}))
                .header("Token: guest\r\n"),
            public("users/login/type", json!({"auth_service":""})),
            public("users/login/type", json!({"is_deactivated":true})),
            public("users/email/verify/send", json!({})).status(429),
            public("users/email/verify/send", json!({})),
        ],
        |session| {
            let server = session.base.as_str();
            let request = |t| Action::Request(t, account.into()).run(server);
            for topic in [Topic::Password, Topic::Email] {
                assert!(matches!(request(topic)?,Outcome::Sent(v) if v==topic));
            }
            let reset = format!("{server}/reset_password_complete?token={code}");
            let verify = format!("{server}/do_verify_email?token={code}&email=abc");
            let guest = format!("{server}/landing#/login/one_time_link?t={code}");
            for (t, input) in [
                (Topic::Email, reset.as_str()),
                (Topic::Password, verify.as_str()),
                (Topic::Guest, verify.as_str()),
                (Topic::Email, "invalid"),
                (Topic::Password, "wrong"),
                (Topic::Email, &format!("{verify}#fragment")),
            ] {
                assert!(
                    Action::Confirm(t, input.into(), String::new())
                        .run(server)
                        .is_err()
                );
            }
            assert!(
                Action::Confirm(Topic::Password, code.clone(), String::new())
                    .run(server)
                    .is_err()
            );
            assert!(matches!(
                Action::Confirm(Topic::Password, reset, "replaced".into()).run(server)?,
                Outcome::PasswordChanged
            ));
            assert!(matches!(
                Action::Confirm(Topic::Email, verify, String::new()).run(server)?,
                Outcome::Verified
            ));
            assert!(matches!(
                request(Topic::Guest)?,
                Outcome::Sent(Topic::Guest)
            ));
            assert!(matches!(
                Action::Confirm(Topic::Guest, guest, String::new()).run(server)?,
                Outcome::Signed(_)
            ));
            assert!(matches!(request(Topic::Guest)?, Outcome::UsePassword));
            assert!(request(Topic::Guest).is_err());
            assert!(matches!(
                request(Topic::Email).map_err(|e| e.summary),
                Err(RATE)
            ));
            assert!(matches!(
                request(Topic::Email).map_err(|e| e.summary),
                Err(INVALID)
            ));
            Ok(())
        },
    )
}
#[test]
fn invitation_and_open_signup_validate_before_posting() -> fixture::Test {
    let mut cases = Vec::new();
    for route in ["users?t=one", "users?iid=two"] {
        cases.push(
            public(route, json!({"id":"reader"}))
                .expect(json!({"username":"alex","password":"demo","email":"a@b.invalid"})),
        );
    }
    for key in [
        "username_exists",
        "email_taken",
        "not_allowed_domain",
        "bad_password",
        "token",
        "bad_username",
        "signup_disabled",
        "unknown",
    ] {
        cases.push(public("users", json!({"id":key,"message":"secret"})).status(400));
    }
    fixture::run(cases, |s| {
        let register = |name: &str, email: &str, password: &str, invite: &str| {
            Action::Create {
                username: name.into(),
                email: email.into(),
                password: password.into(),
                invite: invite.into(),
            }
            .run(&s.base)
        };
        let create = |invite: &str| register("alex", "a@b.invalid", "demo", invite);
        for (name, email, password) in [("", "a@b", "pw"), ("a", "a@b", ""), ("a", "missing", "pw")]
        {
            assert!(register(name, email, password, "").is_err());
        }
        assert!(create("https://else.invalid/signup_user_complete/?id=two").is_err());
        for key in ["t=one", "id=two"] {
            assert!(matches!(
                create(&format!("{}/signup_user_complete/?{key}", s.base))?,
                Outcome::Created(_)
            ));
        }
        for _ in 0..8 {
            assert!(
                !create("")
                    .err()
                    .ok_or("must fail")?
                    .summary
                    .contains("secret")
            );
        }
        Ok(())
    })
}

#[test]
fn login_errors_show_the_server_reason_without_credentials_or_untrusted_bodies() -> fixture::Test {
    let bad = "Enter a valid email address or username and/or password.";
    let rejected = |status, body| public("users/login", body).status(status);
    let data = json!({
        "message": bad,
        "id":"api.user.login.invalid_credentials_email_username",
        "status_code":401,
        "detailed_error":"private query",
        "request_id":"r33"
    });
    let echoed = json!({
        "id":"api.user.check_user_mfa.bad_code.app_error",
        "message":"Wrong code. \u{202e}p#a1 745291 p%23a1 local-token local-cookie https://user:other@foo.test/hi?token=other Unrecognized \nAuthorization: Bearer private",
    });
    fixture::run(
        vec![
            rejected(401, data),
            rejected(401, echoed).header("Token: local-token\r\nSet-Cookie: TEST=local-cookie\r\n"),
            rejected(429, json!({"message":"Untrusted","error":"private"})),
            rejected(
                502,
                json!({"id":"gateway","message":"<html>private</html>"}),
            ),
            rejected(
                403,
                json!({"id":"api.login.blocked", "message":"Нет доступа. ".repeat(800)}),
            ),
            rejected(200, json!({"message":"private"})),
        ],
        |s| {
            let input = Login {
                user: "reader".into(),
                secret: "p#a1".into(),
                code: "745291".into(),
                ..Login::default()
            };
            let http = client()?;
            let reject = || {
                sign_in(&http, &s.base, &input)
                    .err()
                    .ok_or("unexpected login")
            };
            let failure = reject()?;
            assert_eq!(failure.summary, LOGIN_FAILED);
            assert_eq!(
                failure.details,
                format!(
                    "{bad}\nHTTP 401 Unauthorized · api.user.login.invalid_credentials_email_username · Request r33"
                )
            );
            let mfa = reject()?;
            assert_eq!(mfa.summary, MFA);
            assert!(mfa.details.starts_with("Wrong code. [redacted]"));
            for hidden in [
                "local-", "p#a1", "745291", "p%23a1", "other", "private", "\u{202e}",
            ] {
                assert!(!mfa.details.contains(hidden));
            }
            let rate = reject()?;
            assert_eq!(rate.summary, RATE);
            assert!(!rate.retry_saved_session());
            assert_eq!(rate.details, "HTTP 429 Too Many Requests");
            assert_eq!(reject()?.details, "HTTP 502 Bad Gateway");
            let long = reject()?;
            assert!(long.details.starts_with("Нет доступа."));
            assert!(long.details.contains('…') && long.details.len() < 2110);
            assert_eq!(reject()?.details, "HTTP 200 OK");
            Ok(())
        },
    )
}

#[test]
fn saved_and_manual_token_errors_keep_the_cause_and_only_expire_on_api_rejection() -> fixture::Test
{
    let expired =
        json!({"status_code":401,"id":"api.user.session_missing","message":"Invalid key xyz123"});
    let route = |status, body| Exchange::new("GET", "users/me", body).status(status);
    fixture::run(
        vec![
            route(401, expired.clone()),
            route(403, expired),
            route(401, json!({"id":"gateway.auth","status_code":401})),
            route(404, json!({})),
            route(200, json!({"message":"login form"})),
        ],
        |s| {
            let failed = || -> std::result::Result<Failure, &'static str> {
                who(s.get("users/me").send()?, &["xyz123"])
                    .err()
                    .ok_or("unexpected success")
            };
            let issue = failed()?;
            assert_eq!(issue.summary, EXPIRED);
            assert!(!issue.retry_saved_session());
            assert_eq!(
                issue.details,
                "Invalid key [redacted]\nHTTP 401 Unauthorized · api.user.session_missing"
            );
            for status in ["403", "401", "404", "200"] {
                let issue = failed()?;
                assert_eq!(issue.summary, INTERRUPTED);
                assert!(issue.details.contains(status));
            }
            Ok(())
        },
    )
}

#[test]
fn temporary_outages_and_gateways_keep_saved_verification_pending() -> fixture::Test {
    let statuses = [200, 302, 401, 403, 404, 407, 408, 429, 500, 502, 503, 504];
    fixture::run(
        statuses
            .iter()
            .map(|&status| Exchange::new("GET", "users/me", json!({})).status(status))
            .collect(),
        |s| {
            for status in statuses {
                let failure = who(s.get("users/me").send()?, &[])
                    .err()
                    .ok_or("Malformed identity")?;
                assert!(failure.retry_saved_session(), "gateway response {status}");
            }
            Ok(())
        },
    )
}
