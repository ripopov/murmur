use super::*;
use crate::{
    Post,
    fixture::{self, Exchange},
};
use serde_json::json;

const NOW: i64 = 1_780_000_000_000;
fn incoming(body: &str, mentioned: bool) -> Incoming {
    let raw = json!({"id":"example","channel_id":"design","message":body,"create_at":NOW});
    let data = json!({"sender_name":"@peer","channel_display_name":"Design",
              "mentions":if mentioned{r#"["me"]"#}else{"[]"}});
    Incoming::parse(&data, &raw, &Post::parse(&raw), "me")
}

fn user() -> Profile {
    Profile::parse(&json!({"id":"me","username":"jamie","first_name":"Jamie",
        "notify_props":{"desktop":"mention","first_name":true,"mention_keys":"Build","channel":"true","desktop_sound":"true"}}))
}
fn context<'a>(profile: &'a Profile, room: &'a Membership) -> Context<'a> {
    Context {
        profile,
        room,
        now: NOW,
        local: Settings::default(),
        followed: None,
        visible: false,
        collapsed: true,
    }
}

#[test]
fn root_matrix_and_direct_conversations() {
    let profile = user();
    assert!(Channels::default() == Channels::legacy(1));
    for mode in [-1, 0, 1, 2, 999] {
        for mentioned in [false, true] {
            let post = incoming("body", mentioned);
            for favorite in [false, true] {
                for kind in ["O", "P", "D", "G"] {
                    let room = Membership {
                        kind: kind.into(),
                        favorite,
                        ..Membership::default()
                    };
                    let mut cx = context(&profile, &room);
                    cx.local.channels = Channels::legacy(mode);
                    let expected = room.direct() || mentioned || mode == 2 || mode != 0 && favorite;
                    assert_eq!(cx.decide(&post).is_some(), expected);
                    cx.visible = true;
                    assert!(cx.decide(&post).is_none());
                }
            }
        }
    }
}

#[test]
fn age_and_read_boundaries() {
    let profile = user();
    let mut post = incoming("@jamie", true);
    for age in [
        0,
        120_000,
        300_000,
        -60_000,
        300_001,
        86_400_000,
        2_592_000_000,
        -60_001,
    ] {
        post.time = NOW - age;
        assert_eq!(post.fresh(NOW), (-60_000..=300_000).contains(&age));
    }
    post.time = 0;
    assert!(!post.fresh(NOW));
    post.time = NOW;
    assert!(!post.fresh(0));
    for collapsed in [false, true] {
        for viewed in [0, NOW - 1, NOW, NOW + 1] {
            let room = Membership {
                last_viewed: viewed,
                ..Membership::default()
            };
            for thread_seen in [0, NOW - 1, NOW, NOW + 1] {
                let thread = Membership {
                    last_viewed: thread_seen,
                    ..Membership::default()
                };
                let mut cx = context(&profile, &room);
                cx.collapsed = collapsed;
                post.root.clear();
                assert_eq!(cx.decide(&post).is_some(), viewed < NOW);
                post.root = "root".into();
                cx.followed = Some(&thread);
                assert_eq!(
                    cx.decide(&post).is_some(),
                    thread_seen < NOW && (collapsed || viewed < NOW)
                );
            }
        }
    }
}

#[test]
fn subscription_and_mentions_are_independent() {
    let profile = user();
    let room = Membership {
        favorite: true,
        ..Membership::default()
    };
    let mut cx = context(&profile, &room);
    for mentioned in [false, true] {
        for followed in [false, true] {
            for notify in [false, true] {
                let mut post = incoming("Reply", mentioned);
                post.root = "abc".into();
                post.followed = followed;
                cx.local.followed = notify;
                assert_eq!(cx.decide(&post).is_some(), mentioned || followed && notify);
            }
        }
    }
}

#[test]
fn explicit_group_mention_and_overrides() {
    let profile = user();
    let mut room = Membership {
        kind: "G".into(),
        ..Membership::default()
    };
    room.alerts = Override::parse(
        &json!({"desktop":"mention","desktop_sound":"off","ignore_channel_mentions":"on"}),
    );
    for (text, show) in [
        ("@jamie.dev", false),
        ("Hello @jamie.", true),
        ("Jamie", true),
        ("jamie", false),
        ("build", true),
        ("building", false),
        ("@channel", false),
        ("@jamie2", false),
    ] {
        let result = context(&profile, &room).decide(&incoming(text, true));
        assert_eq!(result.is_some(), show);
        assert!(result.is_none_or(|b| b.sound.is_none()));
    }
    room.alerts.ignore_channel = Some(false);
    assert!(
        context(&profile, &room)
            .decide(&incoming("@here", true))
            .is_some()
    );
    for name in ["all", "mention", "none", "default"] {
        assert_eq!(Level::parse(&json!(name)).value(), name);
    }
    room.alerts.desktop = Level::None;
    assert!(
        context(&profile, &room)
            .decide(&incoming("@jamie", true))
            .is_none()
    );
}

#[test]
fn private_silent_and_sanitized_previews() -> fixture::Test {
    let mut profile = user();
    let mut room = Membership {
        favorite: true,
        ..Membership::default()
    };
    let secret = incoming("@jamie **private**", true);
    let mut cx = context(&profile, &room);
    let full = cx.decide(&secret).ok_or("missing")?;
    assert_eq!(full.title, "@peer in Design");
    assert_eq!(full.body, "@jamie private");
    assert_eq!(full.sound, Some(Sound::Personal));
    assert_eq!(
        cx.decide(&incoming("@here", true)).ok_or("mention")?.sound,
        Some(Sound::Mention)
    );
    assert_eq!(
        cx.decide(&incoming("world", false))
            .ok_or("favorite")?
            .sound,
        Some(Sound::Favorite)
    );
    cx.local.preview = Preview::Sender;
    assert_eq!(cx.decide(&secret).ok_or("sender")?.body, "New message");
    cx.local.preview = Preview::Private;
    assert_eq!(cx.decide(&secret).ok_or("hidden")?.title, "Murmur");
    cx.local.sounds = false;
    assert!(cx.decide(&secret).ok_or("quiet")?.sound.is_none());
    cx.local.enabled = false;
    assert!(cx.decide(&secret).is_none());
    let data =
        json!({"mentions":["me"],"channel_display_name":"Confidential","sender_name":"@secret"});
    let mut raw =
        json!({"id":"p","channel_id":"c","create_at":NOW,"message":"secret","restricted":true});
    for value in [
        "restricted",
        "redacted",
        "burn_on_read",
        "silent_notification",
    ] {
        raw["restricted"] = json!(value == "restricted");
        raw["redacted"] = json!(value == "redacted");
        raw["type"] = json!(if value == "burn_on_read" { value } else { "" });
        raw["props"] = json!({"silent_notification":value=="silent_notification"});
        let incoming = Incoming::parse(&data, &raw, &Post::parse(&raw), "me");
        let preview = context(&profile, &room).decide(&incoming);
        assert_eq!(preview.is_none(), value == "silent_notification");
        if let Some(b) = preview {
            assert_eq!(b.title, "Murmur");
            assert!(!b.body.contains("secret"));
        }
    }
    room.muted = true;
    assert!(context(&profile, &room).decide(&secret).is_none());
    room.muted = false;
    for presence in ["dnd", "ooo"] {
        profile.presence = presence.into();
        assert!(context(&profile, &room).decide(&secret).is_none());
    }
    Ok(())
}

#[test]
fn private_settings_do_not_come_from_bulk_profiles() -> fixture::Test {
    fixture::run(
        vec![
            Exchange::new("POST", "users/ids", json!([{"id":"peer"},{"id":"reader"}]))
                .expect(json!(["peer"])),
            Exchange::new(
                "GET",
                "users/me",
                json!({"id":"reader","notify_props":{"desktop":"none","mention_keys":"project"}}),
            ),
            Exchange::new(
                "POST",
                "users/status/ids",
                json!([{"user_id":"reader","status":"dnd"}]),
            ),
        ],
        |session| {
            let rows = session.users(&["reader".into(), "peer".into()])?;
            assert_eq!(rows.len(), 2);
            let me = rows.iter().find(|p| p.id == "reader").ok_or("missing")?;
            assert_eq!(me.alerts.mentions.mention_keys, "project");
            assert_eq!(me.presence, "dnd");
            assert_eq!(me.alerts.desktop, Level::None);
            Ok(())
        },
    )
}

#[test]
fn validate_background_membership_and_favorites() -> fixture::Test {
    let member = |row| Exchange::new("GET", "channels/design/members/me", row);
    let muted = json!({"channel_id":"design","user_id":"reader","notify_props":{"desktop":"none","mark_unread":"mention"}});
    fixture::run(
        vec![
            member(json!({"channel_id":"design","user_id":"peer"})),
            member(muted),
            member(json!({"channel_id":"design","user_id":"reader","last_viewed_at":100})),
            Exchange::new(
                "GET",
                "users/me/teams/work/channels/categories",
                json!({
                    "categories":[{"id":"f","type":"favorites","channel_ids":["design"]}]
                }),
            ),
        ],
        |s| {
            let mut p = Box::new(incoming("Hello", false));
            p.team = "work".into();
            p.time = 0;
            assert!(s.alert_context(p.clone()).is_err());
            p.time = jiff::Timestamp::now().as_millisecond();
            assert!(s.alert_context(p.clone()).is_err());
            let room = s.alert_context(p.clone())?.room;
            assert!(room.muted);
            assert_eq!(room.alerts.desktop, Level::None);
            let room = s.alert_context(p)?.room;
            assert!(room.favorite);
            assert_eq!(room.last_viewed, 100);
            Ok(())
        },
    )
}

#[test]
fn attachments_and_server_evidence() -> fixture::Test {
    let mut profile = user();
    let mut room = Membership {
        kind: "D".into(),
        ..Membership::default()
    };
    let mut raw = json!({"channel_id":"design","id":"p","create_at":NOW});
    for (image, file, expected) in [
        (true, false, "Shared an image"),
        (false, true, "Shared a file"),
        (false, false, "New message"),
    ] {
        let data = json!({"image":image,"otherFile":file,"followers":"malformed"});
        let post = Incoming::parse(&data, &raw, &Post::parse(&raw), "me");
        let banner = context(&profile, &room)
            .decide(&post)
            .ok_or("no direct banner")?;
        assert_eq!(banner.body, expected);
        assert_eq!(banner.sound, Some(Sound::Message));
    }
    raw["props"] = json!({"attachments":[{"fallback":"Test\tbody\u{202e}"}]});
    let post = Incoming::parse(&json!({}), &raw, &Post::parse(&raw), "me");
    assert_eq!(
        context(&profile, &room)
            .decide(&post)
            .ok_or("missing")?
            .body,
        "Test body"
    );
    room.kind = "P".into();
    room.alerts.desktop = Level::All;
    assert!(context(&profile, &room).decide(&post).is_some());
    room.alerts.desktop = Level::Mentions;
    assert!(context(&profile, &room).decide(&post).is_none());
    room.alerts.desktop = Level::Inherit;
    room.favorite = true;
    let fake = incoming("@jamie", false);
    assert_eq!(
        context(&profile, &room)
            .decide(&fake)
            .ok_or("favorite")?
            .sound,
        Some(Sound::Favorite)
    );
    profile.alerts.desktop = Level::None;
    assert!(context(&profile, &room).decide(&fake).is_none());
    Ok(())
}

#[test]
fn preference_diff_keeps_unrelated_client_edits() -> fixture::Test {
    let original = Preferences::parse(
        &json!({"push_status":"online","desktop":"mention","mention_keys":"News","comments":"root"}),
    );
    assert_eq!(original.when, PushWhen::Online);
    assert_eq!(original.comments, Comments::Own);
    let mut account = original.clone();
    account.desktop = Level::All;
    account.mentions.mention_keys = "Review".into();
    account.comments = Comments::Any;
    account.when = PushWhen::Offline;
    let room = Room::from(&Membership::default());
    let mut changed = room;
    changed.alerts.threads = Level::Mentions;
    changed.alerts.sound = Some(false);
    changed.alerts.follow = true;
    changed.muted = true;
    let mut edit = Save {
        account,
        original,
        room: Some(("design".into(), room, changed)),
    };
    let read = Exchange::new(
        "GET",
        "users/me",
        json!({
            "id":"reader","notify_props":{"push":"none","extra":"unknown","desktop_sound":"false"}
        }),
    );
    let user = Exchange::new("PUT", "users/me/patch", json!({"id":"reader"})).expect(
        json!({"notify_props":{
            "push":"none","extra":"unknown","desktop_sound":"false",
            "push_status":"offline","comments":"any","mention_keys":"Review","desktop":"all"
        }}),
    );
    let channel=Exchange::new("PUT","channels/design/members/reader/notify_props",json!({"status":"OK"})).expect(
        json!({"mark_unread":"mention","desktop_sound":"off","desktop_threads":"mention","channel_auto_follow_threads":"on"}));
    fixture::run(
        vec![
            read,
            user,
            channel,
            Exchange::new("POST", "notifications/test", json!({"status":"OK"})),
            Exchange::new("POST", "notifications/test", json!({"status":"fail"})),
            Exchange::new("GET", "users/me", json!({"id":"another"})),
            Exchange::new("GET", "users/me", json!({"id":"reader"})),
        ],
        |session| {
            session.edit_alerts(&Edit::Save(edit.clone()))?;
            session.edit_alerts(&Edit::Test)?;
            assert!(session.edit_alerts(&Edit::Test).is_err());
            assert!(session.edit_alerts(&Edit::Save(edit.clone())).is_err());
            assert!(session.edit_alerts(&Edit::Save(edit.clone())).is_err());
            edit.room = Some(("../invalid".into(), room, changed));
            assert!(session.edit_alerts(&Edit::Save(edit)).is_err());
            Ok(())
        },
    )
}

#[test]
fn channel_thread_level_can_override_account() {
    let mut profile = user();
    profile.alerts.threads = Level::Mentions;
    let mut room = Membership::default();
    let mut p = incoming("Followed reply", false);
    p.root = "topic".into();
    p.followed = true;
    assert!(context(&profile, &room).decide(&p).is_none());
    room.alerts.threads = Level::All;
    assert!(context(&profile, &room).decide(&p).is_some());
    room.alerts.threads = Level::None;
    p.mentioned = true;
    assert!(context(&profile, &room).decide(&p).is_none());
}

#[test]
fn unchanged_fields_and_bad_requests_do_not_write() -> fixture::Test {
    use crate::{Command, Event};
    let original = Preferences::parse(&json!({"comments":"any","push_status":"offline"}));
    assert_eq!(original.when, PushWhen::Offline);
    assert_eq!(original.comments, Comments::Any);
    let room = Room::from(&Membership::default());
    let edit = Edit::Save(Save {
        account: original.clone(),
        original,
        room: Some(("design".into(), room, room)),
    });
    fixture::run(vec![], |s| {
        assert!(matches!(
            s.execute(Command::AlertSettings(3, Box::new(edit)))?,
            Event::AlertSettings(3, Ok(()))
        ));
        let mut p = Box::new(incoming("old", false));
        p.time = 0;
        assert!(matches!(
            s.execute(Command::AlertContext(5, p))?,
            Event::AlertContext(5, None)
        ));
        Ok(())
    })
}

#[test]
fn original_markdown_controls_personal_tones() {
    let mut profile = user();
    profile.username = "user.a".into();
    for (body, expected) in [
        ("Hello @User.A.", true),
        ("**@User.A**", true),
        ("@user.ab", false),
        ("mail@user.a", false),
        ("`@user.a`", false),
        ("[@user.a](https://example.invalid)", false),
        ("~~~\n@user.a\n~~~", false),
        ("@group.a", false),
    ] {
        assert_eq!(incoming(body, true).personal(&profile), expected, "{body}");
    }
}
