//! After a restart. What the disk keeps is not tested here: the store is a stand-in that has these tabs.

use super::*;
use std::time::Duration;
use tandem_testkit::script;

#[gpui_kit::test]
fn the_tabs_are_back_and_nothing_has_run_or_connected(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    let names = ["refunds today", "failed captures", "daily totals"];
    assert_bar(&opened, &names, 0, cx);
    assert_focus(&opened, "editor", cx);
    for at in 0..3 {
        assert_eq!(
            ["run-state", "run-more"].map(|id| says(&opened, id, cx).unwrap()),
            [
                "Results are not kept after a restart. Run again.",
                "The text is back. Nothing has connected yet."
            ],
            "tab {at}"
        );
        assert_eq!(
            [0usize, 1].map(|at| says(&opened, ("status", at), cx).unwrap())[0],
            "Not connected"
        );
        press(&opened, &["ctrl-tab"], cx);
        opened.pass(cx, Duration::from_secs(5));
    }
    assert_eq!(opened.connector.statements(), Vec::<String>::new());
    assert_eq!(opened.connector.connections(), 0);
}

#[gpui_kit::test]
fn run_is_offered_and_the_others_say_that_something_has_connected(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.connector.on("SELECT 1", script().rows(1));
    click(&opened, "run-run", cx);
    opened.pass(cx, Duration::from_millis(50));
    assert_eq!(opened.connector.statements(), ["SELECT 1"]);
    assert!(!there(&opened, "run-run", cx), "there are rows now");
    press(&opened, &["ctrl-tab"], cx);
    assert_eq!(
        says(&opened, "run-more", cx).as_deref(),
        Some("The text is back.")
    );
}

/// The button goes when the run begins, and the focus must not go with it.
#[gpui_kit::test]
fn run_by_key_from_the_button_keeps_the_focus_in_the_results(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["f6", "tab"], cx);
    assert_focus(&opened, "run-run", cx);
    press(&opened, &["enter"], cx);
    opened.pass(cx, Duration::from_millis(50));
    press(&opened, &["f6"], cx);
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_tab_in_which_nothing_ever_ran_does_not_speak_of_results(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    click(&opened, FIRST, cx);
    press(&opened, &["secondary-w", "secondary-shift-t"], cx);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("Nothing has run here yet")
    );
    assert!(!there(&opened, "run-run", cx));
}

#[gpui_kit::test]
fn closed_tabs_can_be_reopened_after_a_restart(cx: &mut TestAppContext) {
    let hours = |hours: u64| Duration::from_secs(hours * 60 * 60);
    let opened = Given::new()
        .source("orders-dev")
        .closed_tab(1, "refunds today", "SELECT 1", hours(0))
        .closed_tab(1, "feature flags", "SELECT 2", hours(2))
        .closed_tab(9, "of a source that is gone", "SELECT 3", hours(30))
        .open(cx);
    assert_eq!(
        says(&opened, "nothing-reopen", cx).as_deref(),
        Some("Reopen “refunds today”")
    );
    assert!(there(&opened, "closed-last", cx));
    click(&opened, ("closed-reopen", 1003u64), cx);
    assert_bar(&opened, &["of a source that is gone"], 0, cx);
    assert_eq!(text_of(&opened, 0, cx), "SELECT 3");
    press(&opened, &["secondary-shift-t"], cx);
    assert_bar(
        &opened,
        &["refunds today", "of a source that is gone"],
        0,
        cx,
    );
    assert_eq!(opened.connector.connections(), 0);
}
