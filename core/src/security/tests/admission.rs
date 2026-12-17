use super::*;
use async_channel::{Receiver, Sender};
use data_encoding::BASE64;
use image::{DynamicImage, ImageFormat};

fn user(active: bool) -> Value {
    json!({"id":"reader","username":"reader","auth_service":"","roles":"system_user","mfa_active":active})
}
fn config(terms: bool) -> Value {
    json!({"EnableMultifactorAuthentication":true,"EnforceMultifactorAuthentication":"true",
        "EnableCustomTermsOfService":terms,"CustomTermsOfServiceId":"first",
        "CustomTermsOfServiceReAcceptancePeriod":"14"})
}
fn licensed() -> Value {
    json!({"IsLicensed":"true","MFA":true})
}
fn me(active: bool) -> Exchange {
    get("users/me", user(active))
}
fn generate(data: Value) -> Exchange {
    Exchange::new("POST", "users/me/mfa/generate", data)
}
fn key(qr: &str) -> Exchange {
    generate(json!({"secret":"JBSWY3DPEHPK3PXP","qr_code":qr}))
}
fn write(reply: Value, code: &str) -> Exchange {
    Exchange::new("PUT", "users/me/mfa", reply).expect(json!({"activate":true,"code":code}))
}
fn terms(id: &str) -> Exchange {
    get(
        "terms_of_service",
        json!({"id":id,"text":format!("Review {id}")}),
    )
}
fn decision(id: &str, yes: bool) -> Exchange {
    Exchange::new("POST", "users/me/terms_of_service", json!({"status":"OK"}))
        .expect(json!({"accepted":yes,"termsOfServiceId":id}))
}
fn sign_in(
    s: &Session,
    ui: impl FnOnce(&Sender<Command>, &Receiver<Event>) -> Test,
) -> std::result::Result<Result<()>, Box<dyn std::error::Error>> {
    std::thread::scope(|scope| {
        let (events, rx) = async_channel::unbounded();
        let (commands, work) = async_channel::unbounded();
        let task = scope.spawn(move || admit(s, &events, &work));
        let check = ui(&commands, &rx);
        drop(commands);
        check?;
        Ok(task.join().map_err(|_| "Setup failed")?)
    })
}

#[test]
fn required_enrollment_retries_bad_codes_then_presents_newer_terms() -> Test {
    let mut image = std::io::Cursor::new(Vec::new());
    DynamicImage::new_luma8(128, 128).write_to(&mut image, ImageFormat::Png)?;
    fixture::run(
        vec![
            me(false),
            me(false),
            key(&BASE64.encode(image.get_ref())),
            me(false),
            write(
                json!({"id":"mfa.activate.bad_token.app_error","message":"secret"}),
                "000001",
            )
            .status(401),
            me(false),
            write(json!({"status":"OK"}), "001234"),
            me(true),
            terms("first"),
            terms("second"),
            terms("second"),
            decision("second", true).status(503),
            terms("second"),
            decision("second", true),
        ],
        |s| {
            s.config.admission = Policy::parse(&config(true), &licensed());
            sign_in(s, |tx, rx| {
                let Event::Required(Requirement::Enroll(setup)) = rx.recv_blocking()? else {
                    return Err("Missing enrollment".into());
                };
                assert_eq!(setup.secret(), "JBSWY3DPEHPK3PXP");
                assert!(setup.qr.as_ref().is_some_and(|q| q.width == 128));
                for bad in ["", "00000", "1x3456", "1234567"] {
                    assert!(setup.code(bad).is_err());
                }
                tx.send_blocking(Command::Teams(0))?;
                tx.send_blocking(Command::Answer(Answer::Activate(setup.code("000001")?)))?;
                assert!(
                    matches!(rx.recv_blocking()?,Event::AnswerRejected(msg) if !msg.contains("secret"))
                );
                tx.send_blocking(Command::Answer(Answer::Activate(setup.code(" 001234 ")?)))?;
                for id in ["first", "second"] {
                    let Event::Required(Requirement::Review(doc)) = rx.recv_blocking()? else {
                        return Err("Missing terms".into());
                    };
                    assert_eq!(doc.text, format!("Review {id}"));
                    tx.send_blocking(Command::Answer(doc.decide(true)))?;
                    if id == "second" {
                        assert!(matches!(rx.recv_blocking()?, Event::AnswerRejected(_)));
                        tx.send_blocking(Command::Answer(doc.decide(true)))?;
                    }
                }
                // Keep the command channel open through the acknowledgement.
                assert!(rx.recv_blocking().is_err());
                Ok(())
            })??;
            Ok(())
        },
    )
}

#[test]
fn terms_decline_cancel_missing_or_wrong_account_do_not_continue() -> Test {
    let bad = get("terms_of_service", json!({"id":"empty","text":"  "}));
    fixture::run(
        vec![
            me(true),
            terms("a"),
            terms("a"),
            decision("a", false),
            me(true),
            terms("b"),
            me(true),
            terms("c"),
            me(true),
            bad,
            get("users/me", json!({"id":"other"})),
        ],
        |s| {
            s.config.admission = Policy::parse(&config(true), &licensed());
            let declined = sign_in(s, |tx, rx| {
                let Event::Required(Requirement::Review(doc)) = rx.recv_blocking()? else {
                    return Err("Missing terms".into());
                };
                tx.send_blocking(Command::Answer(doc.decide(false)))?;
                Ok(())
            })?;
            assert_eq!(declined, Err(DECLINED));
            assert!(
                sign_in(s, |_, rx| {
                    rx.recv_blocking()?;
                    Ok(())
                })?
                .is_err()
            );
            assert!(
                sign_in(s, |tx, rx| {
                    rx.recv_blocking()?;
                    tx.send_blocking(Command::Logout)?;
                    Ok(())
                })?
                .is_err()
            );
            assert!(sign_in(s, |_, _| Ok(()))?.is_err());
            assert_eq!(sign_in(s, |_, _| Ok(()))?, Err(crate::auth::WRONG_USER));
            Ok(())
        },
    )
}

#[test]
fn provider_guest_bot_and_reacceptance_policy_are_independent() {
    let mut cfg = config(true);
    let mut me = user(false);
    let disabled = Policy::parse(&cfg, &Value::Null);
    assert!(!disabled.enforced(&me) && !disabled.due(&me, 100));
    let policy = Policy::parse(&cfg, &licensed());
    assert!(policy.enforced(&me));
    me["auth_service"] = json!("ldap");
    assert!(policy.enforced(&me));
    me["roles"] = json!("system_guest");
    assert!(!policy.enforced(&me));
    cfg["GuestAccountsEnforceMultifactorAuthentication"] = json!(true);
    let forced = Policy::parse(&cfg, &licensed());
    assert!(forced.enforced(&me));
    me["auth_service"] = json!("saml");
    assert!(!forced.enforced(&me));
    me["auth_service"] = json!("");
    me["is_bot"] = json!(true);
    assert!(!forced.enforced(&me));
    me["terms_of_service_id"] = json!("first");
    me["terms_of_service_create_at"] = json!(123);
    assert!(!forced.due(&me, 123 + 14 * 86_400_000));
    assert!(forced.due(&me, 124 + 14 * 86_400_000));
    cfg["CustomTermsOfServiceReAcceptancePeriod"] = json!(0);
    assert!(Policy::parse(&cfg, &licensed()).due(&me, 124));
    cfg["CustomTermsOfServiceReAcceptancePeriod"] = Value::Null;
    assert!(!Policy::parse(&cfg, &licensed()).due(&me, 124 + 14 * 86_400_000));
}

#[test]
fn account_settings_generate_manual_fallback_confirm_enable_and_remove() -> Test {
    fixture::run(
        vec![
            me(false),
            get("config/client?format=old", config(false)),
            me(false),
            generate(json!({})),
            me(false),
            key("invalid"),
            me(false),
            write(json!({"status":"OK"}), "123456"),
            me(true),
            me(true),
            get("config/client?format=old", config(false)),
            me(true),
            Exchange::new("PUT", "users/me/mfa", json!({"status":"OK"}))
                .expect(json!({"activate":false})),
            me(false),
            me(false),
            get("config/client?format=old", json!({})),
        ],
        |s| {
            let read = || -> Result<Option<Factor>> {
                let Reply::Identity(row) = execute(s, Request::Identity)? else {
                    return Err("Missing account");
                };
                Ok(row.factor)
            };
            let factor = read()?.ok_or("Missing factor")?;
            assert!(!factor.active() && !factor.required());
            assert!(execute(s, Request::RemoveFactor(factor.clone())).is_err());
            assert!(execute(s, Request::Setup(factor.clone())).is_err());
            let Reply::Setup(setup) = execute(s, Request::Setup(factor))? else {
                return Err("Missing setup".into());
            };
            assert!(setup.qr.is_none());
            assert!(matches!(
                execute(s, Request::Activate(setup.code("123456")?)),
                Ok(Reply::Activated)
            ));
            let enabled = read()?.ok_or("Missing factor")?;
            assert!(enabled.active());
            assert!(execute(s, Request::Setup(enabled.clone())).is_err());
            assert!(matches!(
                execute(s, Request::RemoveFactor(enabled)),
                Ok(Reply::Removed { required: false })
            ));
            assert!(read()?.is_none());
            Ok(())
        },
    )
}

#[test]
fn factor_rejects_bad_secrets_stale_ownership_and_unconfirmed_changes() -> Test {
    let bad_owner = || get("users/me", json!({"id":"reader","auth_service":"saml"}));
    let remove = Exchange::new("PUT", "users/me/mfa", json!({"status":"OK"}))
        .expect(json!({"activate":false}));
    fixture::run(
        vec![
            me(false),
            generate(json!({})).status(403),
            me(false),
            generate(json!({"secret":"not a real base32 key"})),
            me(false),
            key(""),
            bad_owner(),
            me(false),
            write(json!({"id":"mfa.mfa_disabled.app_error"}), "000123").status(400),
            me(false),
            write(json!({"id":"something","message":"secret"}), "000123").status(500),
            me(false),
            write(json!({"status":"OK"}), "000123"),
            me(false),
            me(true),
            me(true),
            remove,
            me(true),
        ],
        |s| {
            let factor = Factor::from_row(s, &user(false))?;
            for _ in 0..2 {
                assert!(factor.setup(s).is_err());
            }
            let setup = factor.setup(s)?;
            let activate = || setup.code("000123")?.submit(s);
            for _ in 0..4 {
                assert!(activate().is_err_and(|e| !e.contains("secret")));
            }
            // A lost response can be reconciled without resubmitting the code.
            activate()?;
            let active = Factor::from_row(s, &user(true))?;
            assert!(active.remove(s).is_err());
            s.me = "different".into();
            assert!(setup.code("000123")?.submit(s).is_err());
            assert!(active.remove(s).is_err());
            assert!(Factor::from_row(s, &user(false)).is_err());
            Ok(())
        },
    )
}

#[test]
fn retry_terms_after_connection_error_and_never_approve_an_older_document() -> Test {
    fixture::run(
        vec![
            me(true),
            terms("first"),
            terms("first").status(503),
            terms("revised"),
            me(false),
            me(false),
            key(""),
        ],
        |s| {
            s.config.admission = Policy::parse(&config(true), &licensed());
            let interrupted = sign_in(s, |tx, rx| {
                let Event::Required(Requirement::Review(doc)) = rx.recv_blocking()? else {
                    return Err("Missing terms".into());
                };
                tx.send_blocking(Command::Answer(doc.decide(true)))?;
                assert!(matches!(rx.recv_blocking()?, Event::AnswerRejected(_)));
                tx.send_blocking(Command::Answer(doc.decide(false)))?;
                assert!(matches!(
                    rx.recv_blocking()?,
                    Event::Required(Requirement::Review(_))
                ));
                tx.send_blocking(Command::Answer(doc.decide(true)))?;
                Ok(())
            })?;
            assert!(interrupted.is_err());
            let canceled = sign_in(s, |tx, rx| {
                assert!(matches!(
                    rx.recv_blocking()?,
                    Event::Required(Requirement::Enroll(_))
                ));
                tx.send_blocking(Command::Logout)?;
                Ok(())
            })?;
            assert!(canceled.is_err());
            Ok(())
        },
    )
}
