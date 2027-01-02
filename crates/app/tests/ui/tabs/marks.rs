//! What a tab says while another one is on top.

use super::*;
use std::time::Duration;
use tandem_testkit::{Gate, Script, database_error, script};

const SECOND: Duration = Duration::from_secs(1);

/// Runs what is in the tab on top and goes to the next one.
fn run_and_leave(opened: &Opened, script: Script, statement: &str, cx: &mut TestAppContext) {
    opened.connector.on(statement, script);
    press(opened, &["secondary-enter", "ctrl-tab"], cx);
}

fn arrive(opened: &Opened, cx: &mut TestAppContext) {
    for _ in 0..10 {
        opened.pass(cx, Duration::from_millis(4));
    }
}

#[gpui_kit::test]
fn a_run_that_ends_elsewhere_is_marked_until_somebody_looks(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    let gate = Gate::new();
    let rows = script().hold(&gate).rows(18);
    run_and_leave(&opened, rows, "SELECT 1", cx);
    let names = ["refunds today, running", "failed captures", "daily totals"];
    assert_bar(&opened, &names, 1, cx);
    gate.open();
    arrive(&opened, cx);
    assert_eq!(bar(&opened, cx).0[0], "refunds today, done");
    assert_eq!(
        says(&opened, "tabs-announced", cx).as_deref(),
        Some("refunds today: done, 18 rows")
    );
    press(&opened, &["ctrl-shift-tab"], cx);
    assert_eq!(bar(&opened, cx).0[0], "refunds today", "never on top");
    press(&opened, &["ctrl-tab"], cx);
    assert_eq!(bar(&opened, cx).0[0], "refunds today", "it was seen");
}

#[gpui_kit::test]
fn a_run_that_ends_in_the_tab_on_top_marks_nothing(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.connector.on("SELECT 1", script().rows(1));
    press(&opened, &["secondary-enter"], cx);
    arrive(&opened, cx);
    press(&opened, &["ctrl-tab"], cx);
    assert_eq!(bar(&opened, cx).0[0], "refunds today");
    assert!(!there(&opened, "tabs-announced", cx));
}

#[gpui_kit::test]
fn a_failure_and_silence_are_marked_and_a_cancel_is_not(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    let fails = script().wait(SECOND).fail(database_error(
        "42P01",
        "relation \"refund\" does not exist",
    ));
    run_and_leave(&opened, fails, "SELECT 1", cx);
    // The second one is cancelled at once, and the server says so.
    let slow = script().wait(60 * SECOND);
    opened.connector.on("SELECT 2", slow);
    press(&opened, &["secondary-enter", "secondary-.", "ctrl-tab"], cx);
    // The third one does not react to a cancel.
    opened.connector.on("SELECT 3", script().deaf().hang());
    press(&opened, &["secondary-enter", "secondary-.", "ctrl-tab"], cx);
    opened.pass(cx, 10 * SECOND);
    arrive(&opened, cx);
    press(&opened, &["ctrl-tab"], cx);
    let names = [
        "refunds today",
        "failed captures",
        "daily totals, no answer",
    ];
    assert_bar(&opened, &names, 1, cx);
}

#[gpui_kit::test]
fn several_ends_become_one_sentence(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    open_elsewhere(&opened, "free", cx);
    press(&opened, &["ctrl-tab"], cx);
    for (at, statement) in ["SELECT 1", "SELECT 2", "SELECT 3"].into_iter().enumerate() {
        let wait = script().wait(SECOND * (at as u32 + 1)).rows(5);
        run_and_leave(&opened, wait, statement, cx);
    }
    assert_eq!(bar(&opened, cx).1, Some(3));
    opened.pass(cx, SECOND);
    arrive(&opened, cx);
    let told = |cx: &mut TestAppContext| says(&opened, "tabs-announced", cx);
    assert_eq!(told(cx).as_deref(), Some("refunds today: done, 5 rows"));
    for _ in 0..3 {
        opened.pass(cx, SECOND);
        arrive(&opened, cx);
    }
    assert_eq!(told(cx).as_deref(), Some("refunds today: done, 5 rows"));
    for _ in 0..3 {
        opened.pass(cx, SECOND);
    }
    assert_eq!(told(cx).as_deref(), Some("2 tabs are done"));
    for _ in 0..6 {
        opened.pass(cx, SECOND);
    }
    assert_eq!(told(cx), None, "and then it is quiet");
}

#[gpui_kit::test]
fn the_button_of_the_list_shows_the_strongest_mark_out_of_sight(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev");
    let given = (0..60).fold(given, |given, at| {
        given.tab(1, &format!("captures per provider {at}"), "SELECT 1")
    });
    let opened = given.open(cx);
    let fails = script().wait(SECOND).fail(database_error("42P01", "no"));
    opened.connector.on("SELECT 1", fails);
    press(&opened, &["secondary-enter", "ctrl-shift-tab"], cx);
    opened.pass(cx, 2 * SECOND);
    arrive(&opened, cx);
    press(&opened, &["secondary-3"], cx);
    opened.look(cx, |window, cx| window.input("failed", cx));
    assert_eq!(
        says(&opened, ("tabs-row", 1001u64), cx).as_deref(),
        Some("captures per provider 0, failed, orders-dev, Development")
    );
}

#[gpui_kit::test]
fn the_tooltip_says_how_the_newest_run_went(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    run_and_leave(&opened, script().rows(34), "SELECT 1", cx);
    arrive(&opened, cx);
    opened.look(cx, |window, cx| window.hover(tab(0), cx));
    opened.pass(cx, SECOND);
    assert_eq!(
        says(&opened, "tab-tip", cx).as_deref(),
        Some("refunds today. orders-dev, Development. Done just now, 34 rows")
    );
}
