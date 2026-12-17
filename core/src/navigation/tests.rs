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
    assert!(tabs.visit(query, false));
    assert!(tabs.overlay());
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

#[test]
fn overlay_retains_the_underlying_tab_and_can_be_promoted() {
    let mut tabs = list();
    let mut saved = chat("c");
    saved.page = Page::Results(Collection::Saved);
    assert!(tabs.visit(saved.clone(), false));
    assert!(tabs.overlay());
    assert!(tabs.apply(Action::Select(2)) == Some(chat("c")));
    assert!(!tabs.overlay());
    assert!(tabs.apply(Action::Back) == Some(saved.clone()));
    assert!(tabs.visit(saved, true));
    assert_eq!(tabs.items().len(), 4);
    assert!(!tabs.overlay());
    assert!(tabs.visit(chat("d"), false));
    assert_eq!(ids(&tabs), ["d", "b", "c", "c"]);
    tabs.retain(|p| p.channel != "c");
    assert_eq!(ids(&tabs), ["d", "b"]);
}

#[test]
fn explicit_threads_are_independent_and_reuse_only_an_available_channel_tab() {
    let mut tabs = list();
    tabs.apply(Action::Pin(0));
    let mut thread = chat("a");
    thread.root = "root".into();
    tabs.visit(thread.clone(), true);
    tabs.visit(chat("d"), false);
    assert_eq!(ids(&tabs), ["a", "d", "c", "a"]);
    tabs.apply(Action::Pin(1));
    tabs.apply(Action::Pin(2));
    tabs.visit(thread.clone(), false);
    tabs.visit(chat("e"), false);
    assert_eq!(ids(&tabs), ["a", "d", "c", "a", "e"]);
    assert!(tabs.apply(Action::Select(3)) == Some(thread));
    tabs.apply(Action::Pin(4));
    let mut more = chat("another");
    more.root = "more".into();
    tabs.visit(more, true);
    tabs.apply(Action::Select(2));
    tabs.visit(chat("f"), false);
    assert_eq!(tabs.items().len(), 7);
}

#[test]
fn cycling_recovers_out_of_range_indices_and_does_not_move_a_single_tab() {
    let mut tabs = list();
    Arc::make_mut(&mut tabs.0).active = usize::MAX;
    assert!(tabs.apply(Action::Cycle { previous: false }) == Some(chat("a")));
    Arc::make_mut(&mut tabs.0).active = 99;
    assert!(tabs.apply(Action::Cycle { previous: true }) == Some(chat("c")));
    tabs.apply(Action::CloseOthers(2));
    assert!(tabs.apply(Action::Cycle { previous: false }).is_none());
    assert!(tabs.apply(Action::Cycle { previous: true }).is_none());
    assert!(tabs.current() == Some(&chat("c")));
}

#[test]
fn typing_a_new_query_and_renaming_a_channel_do_not_add_back_steps() {
    let mut tabs = Tabs::default();
    let mut here = chat("a");
    tabs.visit(here.clone(), false);
    here.title = "Alpha".into();
    tabs.visit(here.clone(), false);
    assert!(!tabs.can_step(false));
    let mut query = here.clone();
    query.page = Page::Results(Collection::Search(String::new(), "design".into()));
    tabs.visit(query.clone(), false);
    query.page = Page::Results(Collection::Search(String::new(), "launch".into()));
    tabs.visit(query.clone(), false);
    assert!(tabs.apply(Action::Back) == Some(here));
    assert!(!tabs.can_step(false));
    assert!(tabs.apply(Action::Forward) == Some(query));
}

fn root(channel: &str, id: &str) -> Place {
    Place {
        root: id.into(),
        ..chat(channel)
    }
}

#[test]
fn docked_history_replays_parent_and_one_logical_step_per_action() {
    let mut tabs = Tabs::default();
    let thread = root("design", "root");
    let other = root("design", "other");
    tabs.visit(chat("work"), false);
    assert!(!tabs.present(chat("design"), Surface::Dock));
    assert!(tabs.contextual());
    assert!(tabs.present(thread.clone(), Surface::Dock));
    assert!(tabs.current() == Some(&chat("design")));
    assert!(!tabs.present(thread.clone(), Surface::Dock));
    assert!(tabs.present(other.clone(), Surface::Dock));
    assert!(tabs.surface(&thread).is_none());
    assert!(tabs.apply(Action::Back).is_none());
    assert!(tabs.dock() == Some(&thread));
    assert!(tabs.apply(Action::Back) == Some(chat("work")));
    assert!(tabs.dock().is_none());
    assert!(!tabs.can_step(false));
    assert!(tabs.apply(Action::Forward) == Some(chat("design")));
    assert!(tabs.dock() == Some(&thread));
    assert!(tabs.can_step(true));
    assert!(tabs.apply(Action::Forward).is_none());
    assert!(tabs.dock() == Some(&other));
    tabs.dismiss(&other);
    assert!(tabs.dock().is_none());
    assert!(tabs.apply(Action::Back).is_none());
    assert!(tabs.dock() == Some(&other));
    tabs.visit(chat("engineering"), false);
    assert!(tabs.dock().is_none());
    assert!(tabs.apply(Action::Back) == Some(chat("design")));
    assert!(tabs.dock() == Some(&other));
    assert!(tabs.apply(Action::Forward) == Some(chat("engineering")));
    assert!(tabs.dock().is_none());
}

#[test]
fn pinned_independent_and_tabbed_contexts_do_not_redirect_the_central_chat() {
    let mut tabs = list();
    let thread = root("a", "root");
    tabs.apply(Action::Pin(2));
    tabs.present(thread.clone(), Surface::Dock);
    assert!(tabs.current() == Some(&chat("c")));
    tabs.apply(Action::Select(1));
    assert!(tabs.dock().is_none());
    tabs.set_contextual(false);
    tabs.present(thread.clone(), Surface::Dock);
    assert!(tabs.current() == Some(&chat("b")));
    tabs.apply(Action::Select(2));
    assert!(tabs.dock() == Some(&thread));
    tabs.set_contextual(true);
    tabs.present(root("b", "other"), Surface::Tab);
    assert!(tabs.current() == Some(&root("b", "other")));
    assert!(tabs.dock() == Some(&thread));
    assert!(tabs.present(thread.clone(), Surface::Tab));
    assert!(tabs.dock().is_none());
    assert!(tabs.surface(&thread) == Some(Surface::Tab));
    tabs.present(thread.clone(), Surface::Window);
    assert!(tabs.current() == Some(&root("b", "other")));
    assert!(tabs.surface(&thread) == Some(Surface::Window));
    assert_eq!(tabs.items().len(), 4);
    assert!(tabs.apply(Action::Reopen).is_none());
    tabs.present(thread.clone(), Surface::Dock);
    assert!(tabs.windows().is_empty());
    assert!(tabs.dock() == Some(&thread));
}

#[test]
fn windows_are_unique_and_saved_in_their_view_and_revocation_prunes_them() -> crate::fixture::Test {
    let mut state = Workspace::default();
    let thread = root("design", "r");
    let other = root("town", "q");
    let third = root("design", "w");
    state.tabs.present(thread.clone(), Surface::Window);
    assert!(state.tabs.current() == Some(&chat("design")));
    state.tabs.present(other.clone(), Surface::Window);
    assert!(!state.tabs.present(other.clone(), Surface::Window));
    state.tabs.present(third.clone(), Surface::Dock);
    let frame = Frame {
        origin: [-1600., 80.],
        size: [540., 720.],
        maximized: false,
        inset: 2.,
    };
    assert!(state.tabs.place_window(&thread.root, frame));
    assert!(!state.tabs.place_window(&thread.root, frame));
    assert!(!state.tabs.place_window(&third.root, frame));

    let views = [crate::workspaces::ALL.into(), "other".into()];
    assert!(state.select_view("other", &views));
    assert!(state.tabs.windows().is_empty());
    assert!(state.tabs.dock().is_none());
    let mut state: Workspace = serde_json::from_slice(&serde_json::to_vec(&state)?)?;
    assert!(state.select_view(&views[0], &views));
    assert!(state.tabs.frame(&thread.root) == Some(frame));
    assert!(state.tabs.windows() == [thread, other.clone()]);
    assert!(state.tabs.dock() == Some(&third));
    state.select_view("other", &views);
    state.evict_room("design");
    state.select_view(&views[0], &views);
    assert!(state.tabs.dock().is_none());
    assert!(state.tabs.frame("r").is_none());
    assert!(state.tabs.windows() == [other.clone()]);
    assert!(!state.tabs.can_step(false));
    state.tabs.dismiss(&other);
    assert!(state.tabs.windows().is_empty());
    Ok(())
}

#[test]
fn transferring_the_only_tab_never_empties_the_central_area() {
    let mut tabs = Tabs::default();
    let thread = root("work", "message");
    tabs.visit(thread.clone(), false);
    tabs.present(thread.clone(), Surface::Dock);
    assert!(tabs.current() == Some(&chat("work")));
    assert!(tabs.dock() == Some(&thread));
    tabs.apply(Action::Back);
    assert!(tabs.current() == Some(&thread));
    assert!(tabs.dock().is_none());
    tabs.apply(Action::Forward);
    assert!(tabs.current() == Some(&chat("work")));
    assert!(tabs.dock() == Some(&thread));
    tabs.present(thread.clone(), Surface::Tab);
    tabs.apply(Action::Move(1, 0));
    tabs.apply(Action::Select(1));
    tabs.present(thread, Surface::Window);
    assert_eq!(tabs.active(), 0);
    assert!(tabs.current() == Some(&chat("work")));
}

#[test]
fn old_navigation_and_manual_width_survive_temporary_constraints() -> crate::fixture::Test {
    let mut legacy = serde_json::to_value(list())?;
    if let Some(fields) = legacy.as_object_mut() {
        fields.remove("panes");
    }
    legacy["back"] = serde_json::json!([chat("a")]);
    let mut tabs: Tabs = serde_json::from_value(legacy)?;
    assert!(tabs.apply(Action::Back) == Some(chat("a")));
    assert!(tabs.contextual());
    for (available, comfortable, left) in [
        (1200, 500, 700),
        (1000, 500, 500),
        (999, 500, 499),
        (700, 500, 350),
        (700, 300, 400),
    ] {
        assert_eq!(available - tabs.dock_width(available, comfortable), left);
    }
    tabs.resize(640);
    assert_eq!(tabs.dock_width(0, 480), 0);
    assert_eq!(tabs.dock_width(400, 480), 200);
    assert_eq!(tabs.dock_width(900, 480), 600);
    assert_eq!(tabs.dock_width(1020, 480), 640);
    Ok(())
}
