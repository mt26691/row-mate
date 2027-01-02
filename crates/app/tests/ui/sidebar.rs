mod agents;
pub mod menu;

use crate::support::{Given, Opened, config, has_focus, is_on};
use gpui_kit::{
    ElementId, Role, TestAppContext,
    test::{TestQueryExt, TestWindowExt},
};
use tandem_core::{Command, Environment, SourceConfig, SourceId};

pub const FIRST: (&str, u64) = ("source", 1);
pub const SECOND: (&str, u64) = ("source", 2);
pub const THIRD: (&str, u64) = ("source", 3);

/// The tree has the focus, and the next key is for this source.
#[track_caller]
pub fn assert_on(opened: &Opened, row: impl Into<ElementId>, cx: &mut TestAppContext) {
    let row = row.into();
    opened.look(cx, |window, _| {
        assert!(is_on(window, row.clone()), "{row:?}");
    });
}

#[gpui_kit::test]
fn without_a_source_it_says_what_will_be_there(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    opened.look(cx, |window, _| {
        let add = window.find("sidebar-add");
        assert_eq!(
            (add.role(), add.label()),
            (Some(Role::Button), Some("Add source"))
        );
        assert!(window.find("sources-none").visible());
        assert!(window.try_find("sources").is_none());
    });
}

#[gpui_kit::test]
fn production_is_marked_with_a_word_that_is_also_read_out(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source_of("orders-primary", Environment::Production)
        .open(cx);
    opened.look(cx, |window, _| {
        assert_eq!(window.find("sources").role(), Some(Role::Tree));
        assert_eq!(window.find(FIRST).role(), Some(Role::TreeItem));
        assert_eq!(window.find(FIRST).label(), Some("orders-dev"));
        assert_eq!(
            window.find(SECOND).label(),
            Some("orders-primary, Production")
        );
        assert!(window.find(("source-environment", 2u64)).visible());
        assert!(window.try_find(("source-environment", 1u64)).is_none());
    });
}

#[gpui_kit::test]
fn choosing_a_source_opens_a_tab_on_it_and_choosing_it_again_goes_back_there(
    cx: &mut TestAppContext,
) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .open(cx);
    opened.look(cx, |window, cx| window.click(FIRST, cx));
    opened.look(cx, |window, cx| {
        assert_eq!(window.find(FIRST).selected(), Some(true));
        assert_eq!(
            window.find("editor-source").label(),
            Some("Source of this tab: orders-dev, Development")
        );
        window.click(SECOND, cx);
    });
    opened.look(cx, |window, cx| {
        assert_eq!(window.find(FIRST).selected(), Some(false));
        assert_eq!(window.find(SECOND).selected(), Some(true));
        assert_eq!(
            window.find("editor-source").label(),
            Some("Source of this tab: billing-dev, Development")
        );
        window.click(FIRST, cx);
    });
    opened.look(cx, |window, cx| {
        assert_eq!(
            window.find("editor-source").label(),
            Some("Source of this tab: orders-dev, Development")
        );
        assert_eq!(opened.desk.read(cx).workspace().tabs().len(), 2);
    });
    assert_eq!(opened.connector.connections(), 0, "only a run connects");
}

#[gpui_kit::test]
fn the_keyboard_alone_goes_through_the_list_and_chooses(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .source("logs-dev")
        .open(cx);
    for id in ["sidebar-filter", "sidebar-add"] {
        opened.press("tab", cx);
        opened.look(cx, |window, _| assert!(has_focus(window, id), "{id}"));
    }
    let on = |id: (&'static str, u64), why: &str, cx: &mut TestAppContext| {
        opened.look(cx, |window, _| assert!(is_on(window, id), "{why}"));
    };
    opened.press("tab", cx);
    on(FIRST, "the tree is one stop", cx);
    opened.press("down down down", cx);
    on(THIRD, "the end is the end", cx);
    opened.press("up", cx);
    on(SECOND, "and back", cx);
    opened.press("enter", cx);
    opened.look(cx, |window, _| {
        assert_eq!(
            window.find("editor-source").label(),
            Some("Source of this tab: billing-dev, Development")
        );
    });
}

#[gpui_kit::test]
fn a_source_that_was_added_appears_without_moving_the_focus(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.press("tab tab tab", cx);
    opened.look(cx, |window, _| assert!(is_on(window, FIRST)));
    opened
        .send(
            cx,
            Command::AddSource {
                name: "billing-dev".into(),
                environment: Environment::Local,
                config: SourceConfig::Postgres(config("localhost")),
                password: None,
                group: None,
            },
        )
        .unwrap();
    opened.look(cx, |window, _| {
        assert_eq!(window.find_all_by_role(Role::TreeItem).len(), 2);
        assert!(is_on(window, FIRST));
    });
}

#[gpui_kit::test]
fn a_long_list_follows_the_keyboard(cx: &mut TestAppContext) {
    let mut given = Given::new();
    for at in 1..=80 {
        given = given.source(&format!("orders-{at}"));
    }
    let opened = given.open(cx);
    opened.press("tab tab tab", cx);
    for (key, id) in [("end", 80u64), ("up", 79), ("home", 1), ("down", 2)] {
        opened.look(cx, |window, cx| window.press(key, cx));
        opened.look(cx, |window, _| {
            assert!(is_on(window, ("source", id)), "{key}");
            let (list, row) = (window.find("sources"), window.find(("source", id)));
            let (list, row) = (list.bounds(), row.bounds());
            assert!(
                row.top() >= list.top() && row.bottom() <= list.bottom(),
                "{key}: {row:?} in {list:?}"
            );
        });
    }
}

/// What is left is a row for a source that this version cannot use, and nothing can be filtered.
#[gpui_kit::test]
fn a_button_that_goes_leaves_the_keyboard_to_the_tree(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .unreadable("reports-archive", None)
        .open(cx);
    opened.press("secondary-1", cx);
    for _ in 0..3 {
        if opened.look(cx, |window, _| has_focus(window, "sidebar-filter")) {
            break;
        }
        opened.press("shift-tab", cx);
    }
    opened.look(cx, |window, _| assert!(has_focus(window, "sidebar-filter")));
    let remove = Command::RemoveSource {
        source: SourceId::new(1),
        leave_password: false,
    };
    opened.send(cx, remove).unwrap();
    opened.settle(cx);
    opened.look(cx, |window, _| {
        assert!(window.try_find("sidebar-filter").is_none());
        assert!(
            has_focus(window, "sources"),
            "the next key goes to the rows"
        );
    });
}

/// Somebody waits in another program for what this button belongs to. Nobody is told then that the focus is gone.
#[gpui_kit::test]
fn a_button_that_goes_in_the_background_leaves_the_keyboard_to_the_tree(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .unreadable("reports-archive", None)
        .open(cx);
    opened.press("secondary-1", cx);
    for _ in 0..3 {
        if opened.look(cx, |window, _| has_focus(window, "sidebar-filter")) {
            break;
        }
        opened.press("shift-tab", cx);
    }
    opened.look(cx, |window, _| assert!(has_focus(window, "sidebar-filter")));
    opened.leave_window(cx);
    let remove = Command::RemoveSource {
        source: SourceId::new(1),
        leave_password: false,
    };
    opened.send(cx, remove).unwrap();
    opened.settle(cx);
    opened.come_back(cx);
    opened.settle(cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "sources")));
}
