use super::*;
const CONFIG: &str = "config/client?format=old";
fn me() -> Value {
    json!({"id":"reader","username":"reader","email":"a@example.invalid","auth_service":"",
        "last_password_update":14,"roles":"system_user"})
}
fn policy() -> Value {
    json!({"PasswordMinimumLength":"9","PasswordRequireLowercase":"true",
        "PasswordRequireUppercase":true,"PasswordRequireNumber":true,"PasswordRequireSymbol":"true"})
}
fn read(steps: &mut Vec<Exchange>, user: Value, config: Value) {
    steps.extend([get("users/me", user), get(CONFIG, config)]);
}
fn form(s: &Session) -> Result<Box<Identity>> {
    if let Reply::Identity(row) = execute(s, Request::Identity)? {
        Ok(row)
    } else {
        Err("Missing account")
    }
}
#[test]
fn validate_each_input_locally_and_never_serialize_confirmation_fields() -> Test {
    let mut steps = Vec::new();
    read(&mut steps, me(), policy());
    fixture::run(steps, |s| {
        let row = form(s)?;
        assert_eq!(
            row.password_hint(),
            "At least 9 characters, lowercase, uppercase, a number, a symbol"
        );
        for bad in [
            "",
            "a",
            "aa",
            "here",
            "channel",
            "valet",
            "system",
            "all",
            "matterbot",
            "9abc",
            "reader",
            "abc@",
            "Name",
            "a b",
            "a/b",
            "a12345678901234567890123",
            "-demo",
            ".name",
            "_user",
        ] {
            assert!(row.change(Field::Username, bad, "", "").is_err());
        }
        assert!(row.change(Field::Username, "  a.b-c_d  ", "", "").is_ok());
        let addr = "b@example.invalid";
        for (v, c, p) in [
            ("", addr, "test"),
            (addr, addr, ""),
            (addr, "", "test"),
            ("a@example.invalid", "a@example.invalid", "test"),
        ] {
            assert!(row.change(Field::Email, v, c, p).is_err());
        }
        let long = "密".repeat(26);
        for bad in [
            "1aA!",
            "onlylower1!",
            "ONLYUPPER1!",
            "AbcdNoDigits!",
            "GoodNoSymbol2",
            &long,
        ] {
            assert!(row.change(Field::Password, bad, bad, "test").is_err());
        }
        let good = "Example20$";
        assert!(
            row.change(Field::Password, good, "mismatch", "test")
                .is_err()
        );
        assert!(row.change(Field::Password, good, good, good).is_err());
        assert!(row.change(Field::Password, good, good, "test")?.writing());
        Ok(())
    })
}
#[test]
fn rename_updates_local_label_after_matching_server_confirmation() -> Test {
    let mut steps = Vec::new();
    read(&mut steps, me(), policy());
    for (status, data) in [
        (400, json!({"id":"app.user.save.username_exists.app_error"})),
        (200, json!({"id":"elsewhere","username":"new.name"})),
        (200, json!({"id":"reader","username":"new.name"})),
    ] {
        read(&mut steps, me(), policy());
        steps.push(
            Exchange::new("PUT", "users/me/patch", data)
                .expect(json!({"username":"new.name"}))
                .status(status),
        );
    }
    fixture::run(steps, |s| {
        let before = s.identity();
        let row = form(s)?;
        let change = || row.change(Field::Username, "new.name", "", "never sent");
        assert!(execute(s, change()?).is_err_and(|e| e.contains("already")));
        assert!(execute(s, change()?).is_err());
        assert_eq!(s.identity().username, before.username);
        assert!(matches!(
            execute(s, change()?),
            Ok(Reply::Changed(Field::Username, _))
        ));
        assert_eq!(s.identity().username, "new.name");
        assert_eq!(s.identity().id(), before.id());
        Ok(())
    })
}
#[test]
fn current_password_is_required_for_an_email_or_password_change() -> Test {
    let mut steps = Vec::new();
    read(&mut steps, me(), policy());
    let email = "new@example.invalid";
    for (status, data, verify) in [
        (
            401,
            json!({"id":"api.user.check_user_password.invalid.app_error","message":"secret"}),
            false,
        ),
        (
            400,
            json!({"id":"app.user.save.email_exists.app_error"}),
            false,
        ),
        (200, me(), true),
        (200, me(), false),
        (200, json!({"id":"reader","email":email}), false),
    ] {
        read(&mut steps, me(), json!({"RequireEmailVerification":verify}));
        steps.push(
            Exchange::new("PUT", "users/me/patch", data)
                .status(status)
                .expect(json!({"email":email,"password":"original"})),
        );
    }
    for (status, reply) in [
        (
            400,
            json!({"id":"api.user.update_password.incorrect.app_error"}),
        ),
        (503, json!({"message":"secret"})),
        (200, json!({})),
        (200, json!({"status":"OK"})),
    ] {
        read(&mut steps, me(), policy());
        steps.push(
            Exchange::new("PUT", "users/me/password", reply)
                .status(status)
                .expect(json!({"current_password":"original","new_password":"Different1!"})),
        );
    }
    fixture::run(steps, |s| {
        let row = form(s)?;
        let change = || row.change(Field::Email, email, email, "original");
        assert!(
            execute(s, change()?).is_err_and(|e| e.contains("incorrect") && !e.contains("secret"))
        );
        assert!(execute(s, change()?).is_err_and(|e| e.contains("already")));
        assert!(
            matches!(execute(s,change()?),Ok(Reply::Changed(Field::Email,msg)) if msg.contains("verification"))
        );
        assert!(execute(s, change()?).is_err());
        assert!(matches!(
            execute(s, change()?),
            Ok(Reply::Changed(Field::Email, _))
        ));
        let update = || row.change(Field::Password, "Different1!", "Different1!", "original");
        assert!(execute(s, update()?).is_err_and(|e| e.contains("incorrect")));
        assert!(execute(s, update()?).is_err_and(|e| !e.contains("secret")));
        assert!(execute(s, update()?).is_err());
        assert!(matches!(
            execute(s, update()?),
            Ok(Reply::Changed(Field::Password, _))
        ));
        Ok(())
    })
}
#[test]
fn stale_provider_managed_and_misdirected_changes_do_not_write() -> Test {
    let mut steps = vec![get("users/me", json!({"id":"wrong"}))];
    read(&mut steps, me(), json!(false));
    read(&mut steps, me(), policy());
    let mut external = me();
    external["auth_service"] = json!("ldap");
    let mut renamed = me();
    renamed["username"] = json!("other");
    read(&mut steps, renamed, policy());
    read(&mut steps, external.clone(), policy());
    read(&mut steps, external, policy());
    for roles in [json!([]), json!(["edit_other_users"])] {
        read(
            &mut steps,
            me(),
            json!({"LockProfileFieldsForEmailUsers":"name_and_username"}),
        );
        steps.push(get("users/me", me()));
        steps.push(Exchange::new(
            "POST",
            "roles/names",
            json!([{"name":"system_user","permissions":roles}]),
        ));
    }
    fixture::run(steps, |s| {
        assert!(form(s).is_err());
        assert!(form(s).is_err());
        let row = form(s)?;
        let change = || row.change(Field::Username, "new.name", "", "");
        s.me = "different".into();
        assert!(execute(s, change()?).is_err());
        s.me = "reader".into();
        assert!(execute(s, change()?).is_err_and(|e| e.contains("elsewhere")));
        assert!(execute(s, change()?).is_err());
        let managed = form(s)?;
        assert!(!managed.editable(Field::Email));
        assert!(managed.change(Field::Username, "new.name", "", "").is_err());
        let locked = form(s)?;
        assert!(!locked.editable(Field::Username) && locked.editable(Field::Password));
        assert!(form(s)?.editable(Field::Username));
        Ok(())
    })
}
