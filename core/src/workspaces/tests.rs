use super::*;
use crate::{Accounts, fixture::Test};

fn list(keys: &str) -> Vec<String> {
    keys.split_whitespace().map(str::to_owned).collect()
}
fn catalog() -> Layout {
    let mut l = Layout::default();
    l.reconcile(&list("a b c"), true);
    l
}

#[test]
fn profiles_change_connections_and_views_preserve_sessions() -> Test {
    let mut l = catalog();
    let first = l.add_profile("Office");
    let second = l.add_profile("Second shift");
    l.toggle_account(&first, "c");
    l.toggle_account(&second, "a");
    let view = l.add_view(&first, "Focus").ok_or(MISSING)?;
    l.toggle_account(&view, "b");
    l.validate(&list("a b c"))?;
    l.select(&first)?;
    assert_eq!(
        l.plan(&list("a b c")),
        Plan {
            disconnect: list("c"),
            connect: vec![],
            keep: list("a b")
        }
    );
    l.select(&view)?;
    assert_eq!(l.current().accounts, list("a"));
    assert_eq!(
        l.plan(&list("b a")),
        Plan {
            disconnect: vec![],
            connect: vec![],
            keep: list("b a")
        }
    );
    assert!(!l.reveal("c"));
    assert_eq!(l.current().id, view);
    assert!(l.reveal("b"));
    assert_eq!(l.current().id, first);
    assert_eq!(l.current().focused(), Some("b"));
    l.select(&second)?;
    assert_eq!(
        l.plan(&list("a b")),
        Plan {
            disconnect: list("a"),
            connect: list("c"),
            keep: list("b")
        }
    );
    assert!(l.select("unknown").is_err());
    assert_eq!(l.current().id, second);
    Ok(())
}

#[test]
fn staged_edits_preserve_verified_identities_and_are_atomic() -> Test {
    let mut live = catalog();
    let view = live.add_view(ALL, "Merged").ok_or(MISSING)?;
    let mut draft = live.clone();
    draft.move_account(&view, "a", false);
    draft.set_alias("a", "  Work account ");
    draft.set_alias("unverified", "Secret");
    draft.toggle_account(&view, "unverified");
    draft.toggle_account(ALL, "b");
    draft.rename(&view, "Sales");
    draft.validate(live.keys())?;
    assert_eq!(live.group(&view).ok_or(MISSING)?.name, "Merged");
    assert_eq!(draft.group(&view).ok_or(MISSING)?.accounts, list("b a c"));
    assert_eq!(live.keys(), list("a b c"));
    assert_eq!(draft.alias("a"), Some("Work account"));
    assert_eq!(draft.alias("unverified"), None);
    assert_eq!(live.alias("a"), None);
    draft.set_alias("a", "");
    assert_eq!(draft.alias("a"), None);
    draft.profiles[0].views[0].accounts.push("other".into());
    assert!(draft.validate(live.keys()).is_err());
    draft.profiles[0].views[0].accounts.pop();
    draft.profiles[0].views[0].accounts.push("a".into());
    assert!(draft.validate(live.keys()).is_err());
    draft.profiles[0].views[0].accounts.pop();
    draft.profiles[0].group.accounts[0] = "forged identity".into();
    assert!(draft.validate(live.keys()).is_err());
    Ok(())
}

#[test]
fn repairing_an_empty_child_is_required_before_commit() -> Test {
    let mut l = catalog();
    let profile = l.add_profile("Studio");
    let view = l.add_view(&profile, "Alpha").ok_or(MISSING)?;
    l.toggle_account(&view, "b");
    l.toggle_account(&view, "c");
    l.select(&view)?;
    assert!(l.reveal("a"));
    l.toggle_account(&profile, "a");
    assert!(l.validate(l.keys()).is_err());
    l.toggle_account(&view, "a");
    assert_eq!(l.current().accounts, Vec::<String>::new());
    l.toggle_account(&view, "b");
    assert_eq!(l.current().focused(), Some("b"));
    l.validate(l.keys())?;
    l.rename(&view, "");
    assert!(l.validate(l.keys()).is_err());
    l.rename(&view, "new");
    l.set_alias("a", "a\u{202e}bc");
    assert!(l.validate(l.keys()).is_err());
    l.set_alias("a", "");
    l.remove(&view);
    assert_eq!(l.current().id, profile);
    l.remove(&profile);
    l.remove(ALL);
    assert_eq!(l.current().id, ALL);
    l.validate(l.keys())?;
    Ok(())
}

#[test]
fn incomplete_vault_reads_never_erase_membership_or_aliases() -> Test {
    let mut l = catalog();
    l.set_alias("a", "Old school");
    let p = l.add_profile("Inbox");
    l.toggle_account(&p, "b");
    l.toggle_account(&p, "c");
    l.select(&p)?;
    let snapshot = l.clone();
    l.reconcile(&list("b c"), false);
    assert!(l == snapshot);
    l.reconcile(&list("b c"), true);
    assert_eq!(l.current().id, ALL);
    assert_eq!(l.alias("a"), None);
    assert_eq!(l.profiles().len(), 1);
    l.reconcile(&[], true);
    l.validate(&[])?;
    assert!(l.current().focused().is_none());
    Ok(())
}

#[test]
fn switching_reordering_and_removal_keep_stable_view_ids() -> Test {
    let mut l = catalog();
    let one = l.add_profile("One");
    let two = l.add_profile("Two");
    let a = l.add_view(&one, "Alpha").ok_or(MISSING)?;
    let b = l.add_view(&one, "Beta").ok_or(MISSING)?;
    l.select(&a)?;
    l.move_group(&one, false);
    l.move_group(&two, true);
    l.move_group(&b, true);
    l.move_group(ALL, false);
    assert_eq!(l.profiles()[1].group.id, two);
    assert_eq!(l.profile().group.id, one);
    assert_eq!(l.profile().views[0].id, b);
    assert_eq!(l.current().id, a);
    l.register("d");
    l.register("d");
    assert_eq!(l.views_for("d"), [ALL.to_owned()]);
    assert_eq!(l.current().id, a);
    assert!(!l.reveal("d"));
    l.toggle_account(&one, "d");
    l.toggle_account(&a, "d");
    let other = l.add_view(&one, "Gamma").ok_or(MISSING)?;
    assert_eq!(
        l.views_for("d"),
        [ALL.to_owned(), one.clone(), a.clone(), other]
    );
    assert!(l.reveal("d"));
    l.validate(&list("a b c d"))?;
    let restored: Layout = serde_json::from_slice(&serde_json::to_vec(&l)?)?;
    assert!(restored == l);
    assert_eq!(restored.current().focused(), Some("d"));
    l.forget("d");
    assert_eq!(l.views_for("d"), Vec::<String>::new());
    assert_eq!(l.current().focused(), Some("a"));
    l.validate(&list("a b c"))?;
    Ok(())
}

#[test]
#[ignore = "uses the isolated desktop vault"]
fn invalid_write_and_unreadable_ciphertext_preserve_the_original_file() -> Test {
    assert_eq!(
        std::env::var("MURMUR_TEST_KEYRING").as_deref(),
        Ok("isolated")
    );
    let accounts = Accounts {
        entries: Vec::new(),
        issue: Some("temporary"),
    };
    let mut device = Device::open(&accounts)?;
    device.layout = catalog();
    device.layout.set_alias("a", "Unlisted meeting");
    device.writer.submit(device.layout.clone());
    futures_lite::future::block_on(device.writer.drain().finish());
    let path = crate::storage::account_path("workspaces-v1")?;
    let bytes = std::fs::read(&path)?;
    assert!(!String::from_utf8_lossy(&bytes).contains("Unlisted meeting"));
    let mut second = Device::open(&accounts)?;
    assert_eq!(second.layout.alias("a"), Some("Unlisted meeting"));
    second.layout.rename(ALL, "");
    second.writer.submit(second.layout);
    futures_lite::future::block_on(second.writer.drain().finish());
    assert!(second.errors.try_recv().is_ok());
    assert_eq!(std::fs::read(&path)?, bytes);
    std::fs::write(&path, b"broken")?;
    assert!(Device::open(&accounts).is_err());
    assert_eq!(std::fs::read(&path)?, b"broken");
    Ok(())
}

#[test]
fn rejects_future_versions_extra_identity_fields_and_invalid_or_duplicate_views() -> Test {
    use serde_json::json;
    let mut l = catalog();
    let a = l.add_view(ALL, "Merged").ok_or(MISSING)?;
    l.add_view(ALL, "Second").ok_or(MISSING)?;
    l.set_alias("a", "Renamed account");
    l.rename(&a, "Renamed view");
    l.select(&a)?;
    let value = serde_json::to_value(&l)?;
    let read = serde_json::from_value::<Layout>;
    let restored = read(value.clone())?;
    assert_eq!(restored.current().id, a);
    assert_eq!(restored.current().name, "Renamed view");
    assert_eq!(restored.alias("a"), Some("Renamed account"));
    assert_eq!(serde_json::to_value(restored)?, value);
    let mut future = value.clone();
    future["version"] = json!(2);
    assert!(read(future).is_err());
    let mut malformed = value.clone();
    malformed["profiles"] = json!([]);
    assert!(read(malformed).is_err());
    let invalid =
        |mut source: serde_json::Value, path: &str, replacement: serde_json::Value| -> Test {
            *source.pointer_mut(path).ok_or("missing field")? = replacement;
            assert!(read(source).is_err(), "{path}");
            Ok(())
        };
    invalid(value.clone(), "/profiles/0/view", json!("missing"))?;
    invalid(value.clone(), "/profiles/0/views/1/id", json!(a))?;
    invalid(
        value.clone(),
        "/profiles/0/views/1/accounts",
        json!(["absent"]),
    )?;
    invalid(value.clone(), "/profiles/0/views/0/id", json!("../"))?;
    let mut extra = value;
    extra["profiles"][0]["server"] = json!("https://unrelated.invalid");
    assert!(read(extra).is_err());
    Ok(())
}

#[test]
fn exclusive_profiles_preserve_the_other_profiles_view_and_explicit_membership() -> Test {
    let mut device = catalog();
    let review = device.add_view(ALL, "Design review").ok_or(MISSING)?;
    device.toggle_account(&review, "b");
    device.toggle_account(&review, "c");
    device.select(&review)?;
    let handoff = device.add_profile("Handoff");
    device.toggle_account(&handoff, "a");
    device.toggle_account(&handoff, "c");
    device.select(&handoff)?;
    device.register("d");
    assert_eq!(device.current().accounts, list("b"));
    assert_eq!(device.views_for("d"), [ALL.to_owned()]);
    let plan = device.plan(&list("a c d"));
    assert_eq!(plan.disconnect, list("a c d"));
    assert_eq!(plan.connect, list("b"));
    assert_eq!(plan.keep, Vec::<String>::new());
    device.forget("b");
    assert_eq!(device.current().id, review);
    assert_eq!(device.current().accounts, list("a"));
    assert_eq!(device.plan(&[]).connect, list("a c d"));
    device.validate(&list("a c d"))?;
    Ok(())
}

#[test]
fn view_local_grouping_survives_reload_and_prunes_revoked_memberships() -> Test {
    use tree::{Branch, Toggle};
    let mut device = catalog();
    let review = device.add_view(ALL, "Reviews").ok_or(MISSING)?;
    let legacy = serde_json::to_value(&device)?;
    let category = Branch::Category {
        account: "b".into(),
        team: "team".into(),
        id: "starred".into(),
    };
    assert!(device.toggle_sidebar(ALL, Toggle::Fold(Branch::Direct)));
    assert!(device.toggle_sidebar(ALL, Toggle::Alphabetical));
    assert!(!device.toggle_sidebar(&review, Toggle::Separate));
    assert!(device.toggle_sidebar(ALL, Toggle::Separate));
    let state = &device.current().sidebar;
    assert!(state.alphabetical() && state.folded(&Branch::Direct) && state.separate());
    device.select(&review)?;
    assert_eq!(device.current().sidebar, tree::Sidebar::default());
    assert!(!device.toggle_sidebar(&review, Toggle::Fold(Branch::Account("other".into()))));
    assert!(device.toggle_sidebar(&review, Toggle::Fold(category.clone())));
    let mut restored: Layout = serde_json::from_slice(&serde_json::to_vec(&device)?)?;
    assert!(device == restored);
    restored.toggle_account(&review, "b");
    assert!(!restored.current().sidebar.folded(&category));
    restored.select(ALL)?;
    assert!(restored.toggle_sidebar(ALL, Toggle::Fold(Branch::Direct)));
    assert!(!restored.current().sidebar.folded(&Branch::Direct));

    let mut old = legacy;
    old["profiles"][0]["group"]
        .as_object_mut()
        .ok_or(MISSING)?
        .remove("sidebar");
    let migrated: Layout = serde_json::from_value(old)?;
    assert_eq!(migrated.current().sidebar, tree::Sidebar::default());
    Ok(())
}

fn members(time: i64) -> crate::Memberships {
    use crate::{Membership, Memberships};
    ["star", "group", "room", "dm", "self"]
        .into_iter()
        .map(|id| {
            (
                id.to_owned(),
                Membership {
                    last_post: time,
                    kind: match id {
                        "room" => "O",
                        "group" => "G",
                        _ => "D",
                    }
                    .into(),
                    peer: if id == "self" {
                        "user".into()
                    } else {
                        String::new()
                    },
                    unread: u64::from(id == "room" && time == 12),
                    ..Membership::default()
                },
            )
        })
        .collect::<Memberships>()
}

#[test]
fn combined_list_preserves_colliding_ids_account_order_search_and_custom_groups() -> Test {
    use crate::{Category, Item, People};
    use tree::{Branch, Node, Source, Toggle};
    let mut device = catalog();
    let groups = serde_json::from_str::<Vec<Category>>(
        r#"[
        {"type":"favorites","channel_ids":["star"]},
        {"type":"custom","id":"crew","channel_ids":["group"]},
        {"type":"channels"},
        {"type":"direct_messages","channel_ids":["dm","self"]}
    ]"#,
    )?;
    let rooms = |title: &str| {
        ["star", "group", "room", "dm", "self", "absent"]
            .into_iter()
            .map(|id| Item {
                id: id.into(),
                slug: id.into(),
                name: if id == "dm" { title.into() } else { id.into() },
            })
            .collect::<Vec<_>>()
    };
    let (a, b) = (rooms("Ada"), rooms("Ben"));

    let (first, second, people) = (members(8), members(12), People::default());
    let sa = Source {
        key: "a",
        team: "studio",
        me: "user",
        channels: &a,
        groups: &groups,
        members: &first,
        people: &people,
        label: "West".into(),
    };
    let sb = Source {
        key: "b",
        members: &second,
        channels: &b,
        label: "East".into(),
        ..sa
    };
    let sources = [sb, sa];
    let ids = |layout: &Layout, q: &str, unread| {
        layout
            .current()
            .project(&sources, q, unread)
            .iter()
            .filter_map(Node::address)
            .map(|r| format!("{}/{}", r.account, r.channel))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&device, "", false),
        list("a/star a/group a/room b/star b/group b/room b/dm a/dm")
    );
    assert_eq!(ids(&device, "", true), list("b/room"));
    assert_eq!(ids(&device, "#room", false), list("a/room b/room"));
    assert_eq!(ids(&device, "@ad", false), list("a/dm"));
    assert_eq!(
        ids(&device, "EAST", false),
        list("b/star b/group b/room b/dm")
    );
    device.toggle_sidebar(ALL, Toggle::Fold(Branch::Account("a".into())));
    device.toggle_sidebar(
        ALL,
        Toggle::Fold(Branch::Category {
            account: "b".into(),
            team: "studio".into(),
            id: "crew".into(),
        }),
    );
    device.toggle_sidebar(ALL, Toggle::Alphabetical);
    assert_eq!(ids(&device, "", false), list("b/star b/room a/dm b/dm"));
    device.toggle_sidebar(ALL, Toggle::Fold(Branch::Direct));
    assert_eq!(ids(&device, "", false), list("b/star b/room"));
    assert_eq!(ids(&device, "group", false), list("a/group b/group"));
    Ok(())
}
