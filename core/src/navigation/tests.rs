use super::*;
use crate::{Item, Workspace};

fn chat(channel: &str) -> Place {
    Place {
        team: "one".into(),
        channel: channel.into(),
        root: String::new(),
        title: channel.into(),
        page: Page::Chat,
    }
}
fn list() -> Tabs {
    let mut tabs = Tabs::default();
    for id in ["a", "b", "c"] {
        assert!(tabs.visit(chat(id), true));
    }
    tabs
}
fn ids(tabs: &Tabs) -> Vec<&str> {
    tabs.items()
        .iter()
        .map(|t| t.place.channel.as_str())
        .collect()
}
#[test]
fn single_tab_reuse_pin_and_bookmark_updates() {
    let mut tabs = Tabs::default();
    assert!(tabs.visit(chat("a"), false));
    assert!(!tabs.visible());
    assert!(!tabs.visit(chat("a"), true));
    assert!(tabs.visit(chat("b"), false));
    assert_eq!(ids(&tabs), ["b"]);
    assert!(tabs.apply(Action::Pin(0)).is_none());
    let mut renamed = chat("b");
    renamed.title = "new title".into();
    assert!(tabs.visit(renamed.clone(), true));
    assert!(tabs.items()[0].pinned);
    assert!(tabs.visit(chat("c"), false));
    assert!(tabs.visible());
    assert_eq!(ids(&tabs), ["b", "c"]);
    assert!(tabs.visit(renamed, false));
    assert_eq!(tabs.active(), 0);
    assert_eq!(tabs.items()[0].place.title, "new title");
    assert_eq!(ids(&tabs), ["b", "c"]);
    let mut thread = chat("b");
    thread.root = "root".into();
    assert!(tabs.visit(thread.clone(), true));
    assert!(!tabs.visit(thread, false));
    assert_eq!(tabs.items().len(), 3);
}

#[test]
fn history_and_collections_are_scoped_and_branch_on_navigation() {
    let mut tabs = list();
    let snapshot = tabs.clone();
    assert!(tabs.can_step(false));
    assert!(!tabs.can_step(true));
    assert!(tabs.apply(Action::Back) == Some(chat("b")));
    assert!(tabs.apply(Action::Back) == Some(chat("a")));
    assert!(tabs.apply(Action::Back).is_none());
    assert!(tabs.apply(Action::Forward) == Some(chat("b")));
    let mut query = chat("b");
    query.page = Page::Results(Collection::Search(String::new(), "first".into()));
    assert!(tabs.visit(query.clone(), false));
    assert!(!tabs.can_step(true));
    query.page = Page::Results(Collection::Search(String::new(), "second".into()));
    assert!(tabs.visit(query, true));
    assert_eq!(tabs.items().len(), 3);
    assert!(tabs.apply(Action::Back) == Some(chat("b")));
    assert!(tabs.apply(Action::Forward).is_some_and(
        |p| matches!(p.page,Page::Results(Collection::Search(_,text)) if text=="second")
    ));
    assert_eq!(snapshot.active(), 2);
    assert!(snapshot.current() == Some(&chat("c")));
    let mut pinned = chat("c");
    pinned.page = Page::Results(Collection::Pinned("c".into()));
    assert!(tabs.visit(pinned, true));
    let mut pinned = chat("d");
    pinned.page = Page::Results(Collection::Pinned("d".into()));
    assert!(tabs.visit(pinned, true));
    assert_eq!(tabs.items().len(), 5);
}

#[test]
fn cycles_close_reopen_move_and_pinned_bulk_operations() {
    let mut tabs = Tabs::default();
    assert!(tabs.apply(Action::Cycle { previous: false }).is_none());
    assert!(tabs.apply(Action::Close(1)).is_none());
    tabs = list();
    assert!(tabs.apply(Action::Cycle { previous: false }) == Some(chat("a")));
    assert!(tabs.apply(Action::Cycle { previous: true }) == Some(chat("c")));
    assert!(tabs.apply(Action::Move(0, 2)).is_none());
    assert_eq!(ids(&tabs), ["b", "c", "a"]);
    assert_eq!(tabs.active(), 1);
    tabs.apply(Action::Move(2, 0));
    assert_eq!(tabs.active(), 2);
    tabs.apply(Action::Move(2, 1));
    tabs.apply(Action::Move(999, 0));
    assert_eq!(tabs.active(), 1);
    assert_eq!(ids(&tabs), ["a", "c", "b"]);
    tabs.apply(Action::Pin(2));
    assert!(tabs.apply(Action::CloseRight(0)) == Some(chat("b")));
    assert_eq!(ids(&tabs), ["a", "b"]);
    assert!(tabs.apply(Action::Reopen) == Some(chat("c")));
    assert!(tabs.apply(Action::CloseOthers(2)).is_none());
    assert_eq!(ids(&tabs), ["b", "c"]);
    assert!(tabs.apply(Action::Close(1)) == Some(chat("b")));
    assert!(tabs.apply(Action::Close(0)).is_none());
    assert!(!tabs.visible());
    tabs.visit(chat("c"), true);
    assert!(tabs.apply(Action::Reopen) == Some(chat("a")));
    assert!(tabs.apply(Action::Reopen).is_none());
}

#[test]
fn lost_access_purges_all_paths_to_removed_channels_including_closed_tabs() -> crate::fixture::Test
{
    let mut state = Workspace::default();
    state.tabs = list();
    let mut other = chat("d");
    other.team = "two".into();
    state.tabs.visit(other, true);
    state.tabs.apply(Action::Close(1));
    state.tabs.apply(Action::Select(0));
    state.tabs.apply(Action::Back);
    state.evict_room("b");
    state.evict_room("a");
    state.retain_teams(&[Item {
        id: "one".into(),
        name: "Orbit".into(),
        slug: "orbit".into(),
    }]);
    let restored = serde_json::from_slice::<Workspace>(&serde_json::to_vec(&state)?)?;
    assert_eq!(ids(&restored.tabs), ["c"]);
    assert_eq!(restored.tabs.active(), 0);
    assert!(state.tabs.apply(Action::Reopen).is_none());
    assert!(state.tabs.apply(Action::Back).is_none());
    assert!(state.tabs.apply(Action::Forward).is_none());
    state.evict_team("one");
    assert!(state.tabs.items().is_empty());
    assert!(!state.tabs.visit(chat("../p"), true));
    assert!(!state.tabs.visit(
        Place {
            page: Page::Results(Collection::Pinned("elsewhere".into())),
            ..chat("room")
        },
        false
    ));
    Ok(())
}

#[test]
fn history_is_bounded_even_while_visiting_many_rooms() {
    let mut tabs = Tabs::default();
    for n in 0..500 {
        tabs.visit(chat(&n.to_string()), false);
    }
    assert_eq!(tabs.0.back.len(), HISTORY);
    assert_eq!(tabs.items().len(), 1);
    assert!(tabs.apply(Action::Back) == Some(chat("498")));
}
