//! Giving a tab another source.

use super::*;
use std::time::Duration;
use tandem_testkit::script;

const ON_ORDERS: &str = "Source of this tab: orders-dev, Development";
const ON_BILLING: &str = "Source of this tab: billing-dev, Development";

fn ran(opened: &Opened, cx: &mut TestAppContext) {
    opened.connector.on("SELECT 1", script().rows(3));
    press(opened, &["secondary-enter"], cx);
    for _ in 0..10 {
        opened.pass(cx, Duration::from_millis(4));
    }
}

#[track_caller]
fn assert_changed(opened: &Opened, cx: &mut TestAppContext) {
    assert_eq!(
        says(opened, "editor-source", cx).as_deref(),
        Some(ON_BILLING)
    );
    assert_eq!(
        ["run-state", "run-more"].map(|id| says(opened, id, cx).unwrap()),
        [
            "This tab is on billing-dev now",
            "Nothing has run there yet. The text is unchanged."
        ]
    );
    assert_eq!(
        opened.connector.statements(),
        ["SELECT 1"],
        "only the one before"
    );
    assert_eq!(text_of(opened, 0, cx), "SELECT 1");
    assert_focus(opened, "editor", cx);
}

#[gpui_kit::test]
fn with_the_mouse(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    ran(&opened, cx);
    assert_eq!(
        says(&opened, "editor-source", cx).as_deref(),
        Some(ON_ORDERS)
    );
    click(&opened, "editor-source", cx);
    opened.look(cx, |window, _| {
        let foot = "Runs nothing. The rows of orders-dev go.";
        assert!(window.try_find_by_label(foot).is_some());
    });
    choose(&opened, "billing-dev, Development", cx);
    assert_changed(&opened, cx);
    // And there it runs.
    click(&opened, "run-run", cx);
    opened.pass(cx, Duration::from_millis(50));
    assert_eq!(opened.connector.statements(), ["SELECT 1", "SELECT 1"]);
}

#[gpui_kit::test]
fn with_the_keys_alone(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    ran(&opened, cx);
    // The third one in the menu of the tab, and the source behind the one it is on.
    press(&opened, &["shift-f10", "down", "down", "down", "enter"], cx);
    press(&opened, &["down", "enter"], cx);
    assert_changed(&opened, cx);
}

#[gpui_kit::test]
fn the_menu_of_another_tab_goes_there_first(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press_button(&opened, tab(2), MouseButton::Right, cx);
    choose(&opened, "Change source…", cx);
    assert_eq!(bar(&opened, cx).1, Some(2));
    choose(&opened, "orders-dev, Development", cx);
    assert_eq!(
        says(&opened, "editor-source", cx).as_deref(),
        Some(ON_ORDERS)
    );
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn escape_changes_nothing(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    click(&opened, "editor-source", cx);
    press(&opened, &["escape"], cx);
    assert_eq!(
        says(&opened, "editor-source", cx).as_deref(),
        Some(ON_ORDERS)
    );
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_read_that_is_under_way_is_cancelled(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened
        .connector
        .on("SELECT 1", script().wait(Duration::from_secs(60)));
    press(&opened, &["secondary-enter"], cx);
    click(&opened, "editor-source", cx);
    choose(&opened, "billing-dev, Development", cx);
    opened.pass(cx, Duration::from_secs(1));
    assert_eq!(opened.connector.cancels(), 1);
    assert_changed(&opened, cx);
}

#[gpui_kit::test]
fn a_tab_whose_source_is_gone_asks_for_another_one(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .tab(7, "", "SELECT 1")
        .open(cx);
    assert_bar(&opened, &["No name"], 0, cx);
    assert_eq!(
        says(&opened, "editor-source", cx).as_deref(),
        Some("Choose a source")
    );
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(
        says(&opened, "editor-refused", cx).as_deref(),
        Some("The source of this tab is gone. Nothing was sent.")
    );
    click(&opened, "editor-source", cx);
    choose(&opened, "orders-dev, Development", cx);
    assert_bar(&opened, &["orders-dev"], 0, cx);
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, Duration::from_millis(50));
    assert_eq!(opened.connector.statements(), ["SELECT 1"]);
}
