use super::*;
use crate::{
    Command, Event, Session,
    fixture::{self, Exchange, Test},
};

fn policy() -> Policy {
    Policy::parse(
        &json!({"EnableThemeSelection":"true","AllowCustomThemes":true,
        "DefaultTheme":"quartz","AllowedThemes":" denim , , onyx "}),
    )
}

fn row(team: &str, theme: &Theme) -> Value {
    json!({"user_id":"reader","category":"theme","name":team,"value":theme.json()})
}

#[test]
fn preset_and_custom_round_trips() -> Test {
    for theme in PRESETS.iter() {
        let v = theme.json();
        assert_eq!(&Theme::parse(&v)?, theme);
        let s = theme.scheme();
        assert_eq!(s.dark, matches!(theme.name(), "Indigo" | "Onyx"));
        assert_eq!(s.chat.background, theme.colors().center_channel_bg);
        let mut custom = Theme::from_local(&s);
        custom.set_code(Code::SolarizedLight);
        custom.customize().sidebar_text = Rgb::BLACK;
        assert_eq!(custom.code(), Code::SolarizedLight);
        assert_eq!(custom.name(), "custom");
        assert_eq!(custom, Theme::parse(&custom.json())?);
    }
    for (old, i) in [
        ("Mattermost", 0),
        ("Organization", 1),
        ("Mattermost Dark", 3),
        ("Windows Dark", 4),
    ] {
        assert_eq!(
            Theme::parse(&json!({"type":old,"sidebarBg":"invalid"}).to_string())?,
            PRESETS[i]
        );
    }
    let old = Theme::parse(r##"{"sidebarHeaderBg":"#fff","mentionBj":"#eF8","image":"private"}"##)?;
    assert_eq!(old.colors().sidebar_team_bar_bg.to_string(), "#cccccc");
    assert_eq!(old.colors().mention_bg.to_string(), "#eeff88");
    assert!(!old.json().contains("private"));
    for input in [
        "{",
        "[]",
        "{}",
        r#"{"type":"unknown"}"#,
        r#"{"codeTheme":"invalid"}"#,
        r#"{"sidebarHeaderBg":7}"#,
        r#"{"sidebarText":"red"}"#,
        &" ".repeat(80_001),
    ] {
        assert!(Theme::parse(input).is_err());
    }
    Ok(())
}

#[test]
fn resolve_account_team_and_server_limits() -> Test {
    let rules = policy();
    assert!(rules.custom && rules.enabled);
    assert_eq!(
        rules.choices().map(Theme::name).collect::<Vec<_>>(),
        ["Denim", "Onyx"]
    );
    assert!(!rules.allows(&PRESETS[3]));
    assert!(rules.allows(&PRESETS[4]));
    assert!(rules.allows(&Theme::from_local(&PRESETS[2].scheme())));
    let empty = Themes::read(&json!([]), "reader");
    assert_eq!(empty.resolve("abc", &rules), &PRESETS[2]);
    let first = row("", &PRESETS[1]);
    let second = row("abc", &PRESETS[3]);
    let mut foreign = second.clone();
    foreign["user_id"] = json!("another");
    let list = Themes::read(
        &json!([first,second,foreign,{"category":"ignored"}]),
        "reader",
    );
    assert!(list.complete() && list.has_override("abc"));
    assert_eq!(list.overrides(), 1);
    assert_eq!(list.resolve("abc", &rules), &PRESETS[3]);
    assert_eq!(list.resolve("xyz", &rules), &PRESETS[1]);
    for broken in [
        json!([row("../abc", &PRESETS[0])]),
        json!([first, first]),
        json!(null),
        json!([{"category":"theme","user_id":"reader","name":"abc","value":"oops"}]),
    ] {
        let bad = Themes::read(&broken, "reader");
        assert!(!bad.complete());
        assert!(
            bad.change("reader", Scope::Everywhere, PRESETS[0].clone())
                .is_err()
        );
    }
    for scope in [
        Scope::Team(String::new()),
        Scope::Team("!invalid".into()),
        Scope::Inherit("none".into()),
    ] {
        assert!(list.change("reader", scope, PRESETS[0].clone()).is_err());
    }
    let saved = list.change("foreign", Scope::Everywhere, PRESETS[0].clone())?;
    fixture::run(vec![], |s| {
        assert!(saved.apply(s).is_err());
        Ok(())
    })
}

fn config() -> Exchange {
    Exchange::new(
        "GET",
        "config/client?format=old",
        json!({"EnableThemeSelection":"true","AllowCustomThemes":true}),
    )
}

fn get(rows: &Value) -> Exchange {
    Exchange::new("GET", "users/me/preferences", rows.clone())
}

#[test]
fn refresh_reads_policy_and_user_settings_together() -> Test {
    let list = json!([row("team", &PRESETS[4])]);
    let locked = Exchange::new(
        "GET",
        "config/client?format=old",
        json!({
            "EnableThemeSelection":false,"DefaultTheme":"Sapphire"
        }),
    );
    fixture::run(
        vec![
            config(),
            get(&list),
            locked,
            get(&list),
            Exchange::new("GET", "config/client?format=old", Value::Null),
            config(),
            get(&json!([row("oops!", &PRESETS[0])])),
        ],
        |s| {
            let ticket = uuid::Uuid::new_v4();
            let Event::ThemeSnapshot(Some(id), Ok(first)) =
                s.execute(Command::RefreshTheme(Some(ticket)))?
            else {
                return Err("Missing server theme reply".into());
            };
            assert_eq!(id, ticket);
            assert!(first.policy.custom);
            assert_eq!(first.themes.resolve("team", &first.policy), &PRESETS[4]);
            let Event::ThemeSnapshot(None, Ok(next)) = s.execute(Command::RefreshTheme(None))?
            else {
                return Err("Missing updated policy".into());
            };
            assert!(!next.policy.enabled && !next.policy.custom);
            assert_eq!(next.themes.resolve("another", &next.policy), &PRESETS[1]);
            assert_eq!(next.themes, first.themes);
            assert!(s.theme_snapshot().is_err());
            assert!(s.theme_snapshot().is_err());
            Ok(())
        },
    )
}

#[test]
fn stale_or_forbidden_settings_never_send_or_delete() -> Test {
    let old = json!([row("team", &PRESETS[2])]);
    let themes = Themes::read(&old, "reader");
    let change = themes.change("reader", Scope::Everywhere, PRESETS[3].clone())?;
    for script in [
        vec![Exchange::new("GET", "config/client?format=old", json!({}))],
        vec![config(), get(&json!([]))],
        vec![config(), get(&json!([row("team", &PRESETS[3])]))],
        vec![
            config(),
            get(&json!([row("team", &PRESETS[2]), row("", &PRESETS[1])])),
        ],
        vec![
            config(),
            get(&old),
            Exchange::new("PUT", "users/me/preferences", json!({}))
                .expect(json!([row("", &PRESETS[3])])),
            get(&json!([row("", &PRESETS[3]), row("team", &PRESETS[0])])),
        ],
    ] {
        fixture::run(script, |s| {
            assert!(change.apply(s).is_err());
            Ok(())
        })?;
    }
    let custom = themes.change(
        "reader",
        Scope::Team("team".into()),
        Theme::from_local(&PRESETS[0].scheme()),
    )?;
    fixture::run(
        vec![Exchange::new(
            "GET",
            "config/client?format=old",
            json!({"EnableThemeSelection":true,"AllowCustomThemes":false}),
        )],
        |s| {
            assert!(custom.apply(s).is_err());
            Ok(())
        },
    )
}

#[test]
fn bulk_reset_is_batched_and_stops_on_denial() -> Test {
    let mut overrides: Vec<_> = (0..103)
        .map(|i| row(&format!("t{i:03}"), &PRESETS[1]))
        .collect();
    let first = overrides[..100].to_vec();
    let last = overrides[100..].to_vec();
    overrides.push(row("", &PRESETS[0]));
    let change = Themes::read(&json!(overrides), "reader").change(
        "reader",
        Scope::Everywhere,
        PRESETS[0].clone(),
    )?;
    let delete = |rows: &[Value]| {
        Exchange::new("POST", "users/me/preferences/delete", json!({})).expect(json!(rows))
    };
    fixture::run(
        vec![
            config(),
            get(&json!(overrides)),
            delete(&first),
            get(&json!(overrides[100..])),
            delete(&last).status(403),
        ],
        |s| {
            assert!(change.apply(s).is_err());
            Ok(())
        },
    )
}

fn save(
    session: &Session,
    themes: &Themes,
    scope: Scope,
    value: Theme,
) -> std::result::Result<Themes, Box<dyn std::error::Error>> {
    let change = themes.change(&session.me, scope, value)?;
    let ticket = change.id;
    let Event::ThemeSaved(id, outcome) = session.execute(Command::SaveTheme(Box::new(change)))?
    else {
        return Err("missing response".into());
    };
    assert_eq!(id, ticket);
    Ok(outcome?)
}

pub fn exercise(session: &Session, team: &str) -> Test {
    let Event::Preferences(data) = session.preferences()? else {
        return Err("expected preferences".into());
    };
    let p = &session.config.themes;
    let global = save(session, &data.themes, Scope::Everywhere, PRESETS[3].clone())?;
    assert_eq!(global.resolve(team, p), &PRESETS[3]);
    let mut edited = PRESETS[0].clone();
    edited.customize().center_channel_color = Rgb::BLACK;
    let changed = save(session, &global, Scope::Team(team.into()), edited.clone())?;
    assert_eq!(changed.resolve(team, p), &edited);
    assert_eq!(changed.resolve("", p), &PRESETS[3]);
    assert!(save(session, &global, Scope::Everywhere, PRESETS[1].clone()).is_err());
    let restored = save(session, &changed, Scope::Inherit(team.into()), edited)?;
    assert_eq!(restored, global);
    let changed = save(
        session,
        &restored,
        Scope::Team(team.into()),
        PRESETS[2].clone(),
    )?;
    let applied = save(session, &changed, Scope::Everywhere, PRESETS[4].clone())?;
    assert_eq!(applied.overrides(), 0);
    assert_eq!(applied.resolve(team, p), &PRESETS[4]);
    Ok(())
}

#[test]
fn shared_presets_are_editable_and_legacy_colors_have_exact_defaults() -> Test {
    for original in PRESETS.iter() {
        let mut doc: Value =
            serde_json::from_str(&original.share_json()).map_err(|_| "invalid JSON")?;
        assert!(doc.get("type").is_none());
        doc["sidebarText"] = json!("#3478F0");
        let edited = Theme::parse(&doc.to_string())?;
        let mut expected = original.clone();
        expected.customize().sidebar_text = Rgb::try_from("#3478f0".to_owned())?;
        assert_eq!(edited, expected);
        assert_eq!(Theme::parse(&expected.json())?, expected);
    }
    let old = Theme::parse(
        r##"{"type":"custom","sidebarHeaderBg":"#0102fe","sidebarTeamBarBg":null,
        "mentionBg":null,"mentionBj":"#123","codeTheme":"Solarized-Dark","sidebarText":null}"##,
    )?;
    assert_eq!(old.code(), Code::SolarizedDark);
    assert_eq!(old.colors().sidebar_team_bar_bg.to_string(), "#0001cb");
    assert_eq!(old.colors().mention_bg.to_string(), "#112233");
    assert_eq!(old.colors().sidebar_text, PRESETS[0].palette.sidebar_text);
    assert!(Theme::parse(r##"{"type":[],"sidebarBg":"#fff"}"##).is_err());
    assert!(Theme::parse(r#"{"codeTheme":42}"#).is_err());
    Ok(())
}
