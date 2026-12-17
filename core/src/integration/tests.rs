use super::*;
use crate::{
    Command, CommandReply, Ephemeral, Event, Post,
    fixture::{self, Exchange},
};
use serde_json::json;

fn sample() -> Value {
    json!({"channel_id":"room","id":"p","user_id":"bot","props":{
        "from_webhook":"true","override_username":"Builder","override_icon_emoji":":robot:",
        "override_icon_url":"https://example.test/worker.png",
        "attachments":[{"title":"Build","author_name":"Activity","title_link":"file:///invalid",
            "author_link":"https://unsafe@example.test/a","image_url":"javascript:alert()",
            "text":"**Ready**","color":"#10aceF","ts":"1740000000",
            "fields":[{"title":"Count","value":4,"short":true},{"title":"Failed","value":false},{}],
            "actions":[
                {"id":"approve","name":"Approve","style":"good","cookie":"opaque","integration":{"url":"https://no.test/private"}},
                {"id":"refuse","type":"button","name":"Refuse","disabled":true,"style":"danger"},
                {"id":"list","type":"select","name":"Choose","options":[{"text":"Opt","value":"1"},{"text":"Other","value":"1"},{}],"default_option":"1"},
                {"id":"users","type":"select","data_source":"users","name":"Person"},
                {"id":"room","type":"select","data_source":"channels","name":"Room"},
                {"id":"blank","type":"select","name":"Empty","style":"warning"},
                {"id":"external","type":"select","data_source":"external","name":"Unsupported"},
                {"id":"../foo","name":"Bad ID"},{"id":"x","type":"unknown","name":"Unsupported"}
            ]},null,{"image_url":"corrupt"},{"fallback":"plain","color":"primary"},{"restricted":true,"text":"not public"}
        ]
    }})
}

#[test]
fn action_data_stays_off_disk_and_names_require_permission() -> fixture::Test {
    let v = sample();
    let p = Post::parse(&v);
    let rich = p.presentation.as_ref().ok_or("lost cards")?;
    let off = Capabilities::default();
    let on = Capabilities::parse(
        &json!({"EnablePostUsernameOverride":true,"EnablePostIconOverride":"true"}),
        "",
    );
    assert!(rich.webhook && rich.username(&off).is_none());
    assert!(rich.icon_url(&off).is_none() && rich.icon_emoji(&off).is_none());
    assert_eq!(rich.username(&on), Some("Builder"));
    assert_eq!(rich.icon_url(&on), Some("https://example.test/worker.png"));
    assert_eq!(rich.icon_emoji(&on), Some("robot"));
    let wire = serde_json::to_string(&p)?;
    for item in ["https://no.test/private", "opaque", "Builder", "Opt"] {
        assert!(!wire.contains(item));
    }
    let mut other = v.clone();
    other["props"]["from_webhook"] = json!(false);
    assert!(Presentation::parse(&other).is_some_and(|p| p.username(&on).is_none()));
    other["redacted"] = json!(true);
    assert!(Post::parse(&other).presentation.is_none());
    let note = Ephemeral::parse(&v).ok_or("lost private action")?;
    assert!(note.presentation.is_some());
    assert!(Ephemeral::parse(&other).is_none());
    Ok(())
}

#[test]
fn parse_only_renderable_fields_choices_and_styles() -> fixture::Test {
    let p = Presentation::parse(&sample()).ok_or("cards")?;
    assert_eq!(p.cards.len(), 2);
    let c = &p.cards[0];
    assert!(c.author_link.is_none() && c.image.is_none() && c.title_link.is_none());
    assert_eq!(c.color, Color::Hex(0x0010_acef));
    assert_eq!(c.timestamp, Some(1_740_000_000_000));
    assert_eq!(c.fields.len(), 2);
    assert_eq!(c.fields[0].value, "4");
    assert!(c.fields[0].short);
    assert_eq!(c.fields[1].value, "false");
    assert_eq!(p.cards[1].text, "plain");
    let a = &c.actions;
    assert_eq!(a.len(), 6);
    assert_eq!(a[0].color, Color::Good);
    assert_eq!(a[0].post(), "p");
    assert!(a[0].press("1").is_none());
    assert!(a[1].press("").is_none());
    assert_eq!(a[2].caption(), "Opt");
    assert!(matches!(&a[2].source,Source::Static(v) if v.len()==1));
    assert!(a[2].press("missing").is_none());
    for i in [3, 4] {
        assert!(a[i].press("safe-id").is_some());
        assert!(a[i].press("../../unsafe").is_none());
    }
    assert!(a[5].disabled);
    assert_eq!(a[5].caption(), "Empty");
    Ok(())
}

#[test]
fn server_owns_actions_and_rejections_never_leak_context() -> fixture::Test {
    let button = || {
        Exchange::new(
            "POST",
            "posts/p/actions/approve",
            json!({
                "status":"OK","trigger_id":"open","goto_location":"https://example.test/build"
            }),
        )
        .expect(json!({"selected_option":"","cookie":"opaque","integration_format":"attachment"}))
    };
    let choice = |reply| {
        Exchange::new("POST", "posts/p/actions/list", reply)
            .expect(json!({"selected_option":"1","integration_format":"attachment"}))
    };
    fixture::run(
        vec![
            button(),
            choice(json!({"status":"OK","goto_location":"javascript:alert()"})),
            choice(json!({"status":"failed","error":"private"})),
            button().status(403),
        ],
        |s| {
            let p = Presentation::parse(&sample()).ok_or("cards")?;
            let fire = |i: usize, value: &str| -> crate::Result<CommandReply> {
                let press = p.cards[0].actions[i].press(value).ok_or("invalid action")?;
                let ticket = press.ticket();
                assert_eq!(press.post(), "p");
                match s.execute(Command::Interact(press))? {
                    Event::Interacted(id, result) if id == ticket => result,
                    _ => Err("Wrong action"),
                }
            };
            let response = fire(0, "")?;
            assert_eq!(response.trigger, "open");
            assert_eq!(response.redirect, "https://example.test/build");
            assert_eq!(fire(2, "1")?.redirect, "");
            assert!(fire(2, "1").is_err_and(|e| !e.contains("private")));
            assert!(fire(0, "").is_err_and(|e| !e.contains("opaque")));
            Ok(())
        },
    )
}

#[test]
fn scoped_menu_search_preserves_identity_and_ignores_invalid_results() -> fixture::Test {
    fixture::run(
        vec![
            Exchange::new(
                "POST",
                "users/search",
                json!([{"id":"u","username":"ava"},{"id":"../","username":"no"}]),
            )
            .expect(json!({"term":"av","limit":50,"allow_inactive":false})),
            Exchange::new(
                "POST",
                "teams/work/channels/search",
                json!([{"id":"c","display_name":"Design","name":"design"}]),
            )
            .expect(json!({"term":"de"})),
        ],
        |s| {
            let id = crate::transfer::Id::new_v4();
            for (kind, term, name) in [
                (Lookup::Users, "av", "ava"),
                (Lookup::Channels, "de", "Design"),
            ] {
                let cmd = Command::Choices(id, "work".into(), kind, term.into());
                assert!(
                    matches!(s.execute(cmd)?,Event::Choices(ticket,Ok(rows)) if ticket==id && rows.len()==1 && rows[0].name==name)
                );
            }
            assert!(
                s.integration_choices("../".into(), Lookup::Users, String::new())
                    .is_err()
            );
            Ok(())
        },
    )
}

#[test]
fn link_previews_use_the_post_link_and_only_allowed_metadata() -> fixture::Test {
    let mut raw = json!({"id":"p","message":"https://docs.test/page https://img.test/img",
    "metadata":{"embeds":[
        {"type":"opengraph","url":"https://docs.test/page/","data":{"site_name":"Docs","url":"https://wrong.test/",
            "title":"Desktop","description":"An introduction",
            "images":[{"url":"file:///local"},{"url":"http://x.test","secure_url":"https://img.test/chart"}]}},
        {"type":"image","url":"https://img.test/img"},
        {"type":"image","url":"https://absent.test"},
        {"type":"opengraph","url":"https://docs.test/page/","data":{"restricted":true,"title":"Hidden"}},
        {"type":"opengraph","url":"https://docs.test/page/","data":{}},
        {"type":"permalink","data":{}}
    ]}});
    let info = Presentation::parse(&raw).ok_or("missing link preview")?;
    assert_eq!(info.cards.len(), 2);
    let first = &info.cards[0];
    assert!(first.preview && !info.webhook && first.actions.is_empty());
    assert_eq!(first.title, "Desktop");
    assert_eq!(first.author, "Docs  ·  docs.test");
    assert_eq!(first.title_link.as_deref(), Some("https://docs.test/page/"));
    assert_eq!(first.image.as_deref(), Some("https://img.test/chart"));
    assert_eq!(info.cards[1].image.as_deref(), Some("https://img.test/img"));
    raw["props"]["remove_link_preview"] = json!("true");
    assert!(Presentation::parse(&raw).is_none());
    Ok(())
}

#[test]
fn remove_preview_preserves_other_props_and_rechecks_sender_and_link() -> fixture::Test {
    let source = "https://project.test/release";
    let message = |user: &str, text: &str| {
        json!({"id":"p","channel_id":"c","user_id":user,
        "message":text,"props":{"keep":7},"metadata":{"embeds":[{"type":"image","url":text}]}})
    };
    let get = |v| Exchange::new("GET", "posts/p", v);
    let mut hidden = message("reader", source);
    hidden["props"]["remove_link_preview"] = json!("true");
    fixture::run(
        vec![
            get(message("other", source)),
            get(message("reader", "Edited")),
            get(message("reader", source)),
            Exchange::new("PUT", "posts/p/patch", hidden.clone())
                .expect(json!({"props":{"keep":7,"remove_link_preview":"true"}})),
            get(hidden),
        ],
        |s| {
            let remove = || s.execute(Command::HidePreview("p".into(), source.into()));
            assert!(s.remove_preview("../", source).is_err());
            assert!(remove().is_err());
            assert!(remove().is_err());
            for _ in 0..2 {
                assert!(
                    matches!(remove()?,Event::LiveEdit(p) if p.presentation.is_none() && p.body==source)
                );
            }
            Ok(())
        },
    )
}
