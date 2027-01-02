//! The menu of a source, and what stands in the place of its icon.

use super::{FIRST, SECOND, THIRD, assert_on};
use crate::{
    editor::able,
    support::{Given, Opened, has_focus},
    tabs::{assert_focus, choose, press_button, says, tab},
};
use gpui_kit::{MouseButton, Role, TestAppContext, test::TestQueryExt, test::TestWindowExt};
use tandem_core::{Command, Environment, SessionState, SourceId, TabId};
use tandem_testkit::script;

const PRIMARY: SourceId = SourceId::new(2);

fn given() -> Given {
    Given::new()
        .source("orders-dev")
        .source_of("prod-primary", Environment::Production)
        .source("logs-dev")
        .tab(1, "refunds today", "SELECT 1")
        .tab(2, "check order 8841", "SELECT 2")
        .tab(2, "payments", "SELECT 3")
}

/// What is in the open menu, and whether it can be chosen.
pub fn entries(opened: &Opened, cx: &mut TestAppContext) -> Vec<(String, bool)> {
    opened.look(cx, |window, _| {
        let items = window.find_all_by_role(Role::MenuItem);
        let items = items.iter();
        items
            .map(|item| {
                (
                    item.label().unwrap().to_owned(),
                    item.disabled() != Some(true),
                )
            })
            .collect()
    })
}

/// The source of the tab on top, and how many tabs there are.
fn on_top(opened: &Opened, cx: &mut TestAppContext) -> (SourceId, usize) {
    opened.desk.read_with(cx, |desk, _| {
        let workspace = desk.workspace();
        let layout = workspace.layout();
        let tab = workspace.tab(layout.on_top(layout.focused).unwrap());
        (tab.unwrap().source, workspace.tabs().len())
    })
}

pub fn session(tab: u64, opened: &Opened, cx: &mut TestAppContext) -> Option<SessionState> {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().session(TabId::new(tab)))
}

#[gpui_kit::test]
fn the_menu_opens_a_tab_on_its_source(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press_button(&opened, SECOND, MouseButton::Right, cx);
    assert_eq!(
        on_top(&opened, cx).1,
        3,
        "only the left button goes to the source"
    );
    let new = entries(&opened, cx).swap_remove(0);
    assert_eq!(new, ("New tab here".to_owned(), true));
    choose(&opened, "New tab here", cx);
    assert_eq!(on_top(&opened, cx), (PRIMARY, 4));
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn the_keys_alone_open_the_menu_and_close_it(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.press("secondary-1 down shift-f10", cx);
    opened.look(cx, |window, _| {
        let menu = window.find_all_by_role(Role::Menu).swap_remove(0);
        assert_eq!(menu.label(), Some("Menu of prod-primary"));
        // Below its row, and not where the window begins.
        let (menu, row) = (menu.bounds(), window.find(SECOND).bounds());
        assert!(
            (menu.top() - row.bottom()).abs() < gpui_kit::px(8.),
            "{menu:?} {row:?}"
        );
    });
    opened.press("escape", cx);
    assert!(entries(&opened, cx).is_empty());
    assert_on(&opened, SECOND, cx);
    opened.press("shift-f10 down enter", cx);
    assert_eq!(on_top(&opened, cx), (PRIMARY, 4));
    assert_focus(&opened, "editor", cx);
}

/// As the menu says it of the key.
#[gpui_kit::test]
fn the_key_for_a_new_tab_means_the_row_that_has_the_focus(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.press("secondary-1 down secondary-t", cx);
    assert_eq!(on_top(&opened, cx), (PRIMARY, 4));
    opened.click(tab(0), cx);
    opened.press("secondary-t", cx);
    assert_eq!(on_top(&opened, cx), (SourceId::new(1), 5));
}

#[gpui_kit::test]
fn idle_sessions_are_counted_and_closed(cx: &mut TestAppContext) {
    let given = given();
    given.connector.on("SELECT 3", script().hang());
    let opened = given.open(cx);
    let close = |opened: &Opened, cx: &mut TestAppContext| {
        press_button(opened, SECOND, MouseButton::Right, cx);
        let mut entries = entries(opened, cx).into_iter();
        opened.press("escape", cx);
        entries.find(|(name, _)| name.starts_with("Close")).unwrap()
    };
    assert_eq!(
        close(&opened, cx),
        ("Close idle sessions".to_owned(), false)
    );
    for at in [0, 1, 2] {
        opened.click(tab(at), cx);
        opened.press("secondary-enter", cx);
    }
    // The third tab still works on its one, and the first has another source.
    assert_eq!(
        close(&opened, cx),
        ("Close 1 idle session".to_owned(), true)
    );
    press_button(&opened, SECOND, MouseButton::Right, cx);
    choose(&opened, "Close 1 idle session", cx);
    opened.settle(cx);
    assert_eq!(session(1002, &opened, cx), None);
    assert!(session(1001, &opened, cx).is_some());
    assert!(session(1003, &opened, cx).is_some());
    assert_eq!(able(&opened, cx), (false, true), "what runs goes on");
    assert_eq!(
        close(&opened, cx),
        ("Close idle sessions".to_owned(), false)
    );
}

#[gpui_kit::test]
fn a_source_whose_password_is_missing_says_so_until_somebody_answers(cx: &mut TestAppContext) {
    let given = given();
    given.connector.demand_password("pa55-of-nobody");
    let opened = given.open(cx);
    assert_eq!(says(&opened, FIRST, cx).as_deref(), Some("orders-dev"));
    opened.click(tab(1), cx);
    opened.press("secondary-enter", cx);
    assert_eq!(
        says(&opened, SECOND, cx).as_deref(),
        Some("prod-primary, Production, waits for its password")
    );
    assert_eq!(says(&opened, FIRST, cx).as_deref(), Some("orders-dev"));
    opened.look(cx, |window, cx| window.hover(("source-icon", 2u64), cx));
    opened.pass(cx, std::time::Duration::from_secs(1));
    assert_eq!(
        says(&opened, "source-tip", cx).as_deref(),
        Some("Tandem waits for the password of prod-primary")
    );
    opened.press("escape", cx);
    assert_eq!(
        says(&opened, SECOND, cx).as_deref(),
        Some("prod-primary, Production")
    );
}

#[gpui_kit::test]
fn a_source_that_is_being_removed_says_so_and_does_nothing(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    let remove = Command::RemoveSource {
        source: PRIMARY,
        leave_password: false,
    };
    opened.without_runtime(cx, |cx, opened| {
        opened.send(cx, remove).unwrap();
        assert_eq!(
            says(opened, SECOND, cx).as_deref(),
            Some("prod-primary, Production, removing")
        );
        opened.click(SECOND, cx);
        assert_eq!(on_top(opened, cx).0, SourceId::new(1));
        press_button(opened, SECOND, MouseButton::Right, cx);
        assert!(entries(opened, cx).is_empty());
    });
    opened.settle(cx);
    assert!(says(&opened, SECOND, cx).is_none());
}

#[gpui_kit::test]
fn when_a_row_goes_the_focus_goes_to_the_next_one(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    let remove = |source| Command::RemoveSource {
        source: SourceId::new(source),
        leave_password: false,
    };
    opened.press("secondary-1 down", cx);
    opened.send(cx, remove(2)).unwrap();
    opened.settle(cx);
    assert_on(&opened, THIRD, cx);
    opened.press("shift-f10", cx);
    assert!(!entries(&opened, cx).is_empty());
    opened.send(cx, remove(3)).unwrap();
    opened.settle(cx);
    assert!(entries(&opened, cx).is_empty(), "it was about this source");
    assert_on(&opened, FIRST, cx);
    opened.send(cx, remove(1)).unwrap();
    opened.settle(cx);
    assert!(opened.look(cx, |window, _| has_focus(window, "sidebar")));
    opened.press("enter space", cx);
    assert!(!opened.look(cx, |window, _| window.try_find("form").is_some()));
}
