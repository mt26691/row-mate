//! A SQL tab as a person uses it: what the bracket marks, and what Run and Cancel do.
//!
//! What needs the kit's own editor, such as composing a syllable, is in `src/editor/tests.rs`.

use crate::support::{Given, Opened, has_focus};
use gpui_kit::{TestAppContext, Window, test::TestWindowExt};
use std::time::Duration;
use tandem_core::{ConnectCause, DatabaseError, Environment};
use tandem_testkit::{Gate, Script, connect_error, database_error, script};

const SECOND: Duration = Duration::from_secs(1);

/// A window with an empty tab on `orders-dev`.
fn a_tab(cx: &mut TestAppContext) -> Opened {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, cx| window.click(("source", 1u64), cx));
    opened
}

fn a_tab_with(text: &str, cx: &mut TestAppContext) -> Opened {
    let opened = a_tab(cx);
    paste(&opened, text, cx);
    opened
}

/// Writing it would close each quote and bracket.
fn paste(opened: &Opened, text: &str, cx: &mut TestAppContext) {
    let text = gpui_kit::ClipboardItem::new_string(text.to_owned());
    opened.look(cx, |window, cx| {
        cx.write_to_clipboard(text);
        window.press("secondary-v", cx);
    });
}

fn press(opened: &Opened, keys: &[&str], cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| {
        for key in keys {
            window.press(key, cx);
        }
    });
}

fn label(window: &Window, id: &'static str) -> Option<String> {
    Some(window.try_find(id)?.label()?.to_owned())
}

/// What is written there now.
fn says(opened: &Opened, id: &'static str, cx: &mut TestAppContext) -> Option<String> {
    opened.look(cx, |window, _| label(window, id))
}

/// The title and the sentence in the lower half.
fn progress(opened: &Opened, cx: &mut TestAppContext) -> (String, String) {
    opened.look(cx, |window, _| {
        let of = |id| label(window, id).unwrap();
        (of("run-state"), of("run-more"))
    })
}

#[track_caller]
fn shows(opened: &Opened, title: &str, more: &str, cx: &mut TestAppContext) {
    assert_eq!(progress(opened, cx), (title.to_owned(), more.to_owned()));
}

/// Whether Run and Cancel can be pressed.
fn able(opened: &Opened, cx: &mut TestAppContext) -> (bool, bool) {
    opened.look(cx, |window, _| {
        let able = |id: &'static str| window.find(id).disabled() != Some(true);
        (able("editor-run"), able("editor-cancel"))
    })
}

fn sent(opened: &Opened) -> Vec<String> {
    opened.connector.statements()
}

/// Opens a tab, runs `SELECT 1` in it, which does what `script` says, and waits until all is quiet.
fn run(script: Script, cx: &mut TestAppContext) -> Opened {
    let opened = a_tab_with("SELECT 1", cx);
    opened.connector.on("SELECT 1", script);
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    opened
}

#[gpui_kit::test]
fn the_row_above_the_text_names_the_source_and_its_environment(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source_of("orders-primary", Environment::Production)
        .open(cx);
    opened.look(cx, |window, cx| window.click(("source", 1u64), cx));
    opened.look(cx, |window, _| {
        assert_eq!(window.find("editor-source").label(), Some("orders-primary"));
        let environment = window.find("editor-environment");
        assert_eq!(environment.label(), Some("Production"));
        assert!(environment.visible());
    });
}

#[gpui_kit::test]
fn the_bracket_follows_the_cursor_and_run_sends_what_it_marks(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1;\n\nSELECT\n  2;\nSELECT 3", cx);
    let bracket = |opened: &Opened, cx: &mut TestAppContext| says(opened, "editor-bracket", cx);
    assert_eq!(bracket(&opened, cx).as_deref(), Some("Run sends line 5"));
    press(&opened, &["up"], cx);
    assert_eq!(
        bracket(&opened, cx).as_deref(),
        Some("Run sends lines 3 to 4")
    );
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT\n  2"]);
}

#[gpui_kit::test]
fn the_bracket_does_not_wait_for_an_answer(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1;\n\nSELECT 2, 3", cx);
    opened.settle(cx);
    opened.without_runtime(cx, |cx, opened| {
        let mut after = |key: &str| {
            press(opened, &[key], cx);
            says(opened, "editor-bracket", cx)
        };
        assert_eq!(after("left").as_deref(), Some("Run sends line 3"));
        assert_eq!(after("enter").as_deref(), Some("Run sends lines 3 to 4"));
        assert_eq!(after("x").as_deref(), Some("Run sends lines 3 to 4"));
        assert_eq!(after("secondary-home"), None, "nobody knows what is there");
    });
    let answered = says(&opened, "editor-bracket", cx);
    assert_eq!(answered.as_deref(), Some("Run sends line 1"));
}

#[gpui_kit::test]
fn a_selection_runs_alone(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1, 2", cx);
    press(&opened, &["shift-left", "shift-left", "shift-left"], cx);
    // Only the selection counts, so leave just `, 2` out.
    press(&opened, &["left", "shift-home"], cx);
    assert_eq!(
        says(&opened, "editor-bracket", cx).as_deref(),
        Some("Run sends line 1")
    );
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 1"]);
}

#[gpui_kit::test]
fn several_selected_statements_are_not_sent(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1;\nSELECT 2;", cx);
    press(&opened, &["secondary-a"], cx);
    assert_eq!(says(&opened, "editor-bracket", cx), None);
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(
        says(&opened, "editor-refused", cx).as_deref(),
        Some("Several statements are selected. This version runs one at a time.")
    );
    assert!(sent(&opened).is_empty());
    press(&opened, &["right"], cx);
    assert_eq!(
        says(&opened, "editor-refused", cx),
        None,
        "it is no longer true"
    );
}

#[gpui_kit::test]
fn without_a_statement_run_says_what_is_missing(cx: &mut TestAppContext) {
    let opened = a_tab(cx);
    assert_eq!(says(&opened, "editor-bracket", cx), None);
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(
        says(&opened, "editor-refused", cx).as_deref(),
        Some("There is nothing to run yet. Write a statement first.")
    );
    shows(
        &opened,
        "Nothing has run here yet",
        "Put the cursor in a statement. The bracket beside the line numbers shows what will run.",
        cx,
    );
}

#[gpui_kit::test]
fn a_run_without_a_statement_leaves_the_last_result_alone(cx: &mut TestAppContext) {
    let opened = run(script().rows(3), cx);
    press(&opened, &["enter", ";", "enter", "enter", "enter"], cx);
    press(&opened, &["secondary-enter"], cx);
    let refused = says(&opened, "editor-refused", cx).unwrap();
    assert!(refused.starts_with("There is no statement at the cursor."));
    assert_eq!(progress(&opened, cx).0, "3 rows, all loaded");
}

#[gpui_kit::test]
fn who_is_faster_than_the_bracket_is_not_refused(cx: &mut TestAppContext) {
    let opened = a_tab(cx);
    opened.connector.on("SELECT 42", script().rows(1));
    opened.look(cx, |window, cx| {
        window.input("SELECT 42", cx);
        window.press("secondary-enter", cx);
        assert_eq!(label(window, "editor-refused"), None);
    });
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 42"]);
}

#[gpui_kit::test]
fn a_run_goes_through_its_states(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    let (connected, first, last) = (Gate::new(), Gate::new(), Gate::new());
    opened.connector.on_connect(script().hold(&connected));
    let answer = script().hold(&first).rows(3_500).hold(&last).rows(1);
    opened.connector.on("SELECT 1", answer);
    assert_eq!(able(&opened, cx), (true, false));

    press(&opened, &["secondary-enter"], cx);
    shows(
        &opened,
        "Waiting for a connection",
        "orders-dev is opening a session for this tab.",
        cx,
    );
    assert_eq!(able(&opened, cx), (false, true));
    assert!(says(&opened, "grid-not-built", cx).is_none());

    connected.open();
    opened.settle(cx);
    opened.pass(cx, SECOND * 4 + SECOND / 5);
    shows(
        &opened,
        "Running for 4.2 s",
        "Waiting for the first row from orders-dev.",
        cx,
    );
    opened.pass(cx, SECOND / 10);
    assert_eq!(progress(&opened, cx).0, "Running for 4.3 s");

    first.open();
    opened.pass(cx, SECOND);
    shows(&opened, "3,500 rows so far", "Running for 5.3 s", cx);
    assert_eq!(able(&opened, cx), (false, true));

    last.open();
    opened.settle(cx);
    assert_eq!(progress(&opened, cx).0, "3,501 rows, all loaded");
    assert_eq!(able(&opened, cx), (true, false));
    let missing = says(&opened, "grid-not-built", cx);
    assert_eq!(
        missing.as_deref(),
        Some("This version cannot show rows yet.")
    );
}

#[gpui_kit::test]
fn a_cancelled_run_waits_for_the_server(cx: &mut TestAppContext) {
    let opened = run(script().rows(500).deaf().wait(SECOND * 60), cx);
    opened.pass(cx, SECOND);
    press(&opened, &["secondary-."], cx);
    opened.pass(cx, SECOND * 2);
    shows(
        &opened,
        "Cancelling…",
        "orders-dev was asked to stop 2 s ago. After 5 s Tandem closes the connection.",
        cx,
    );
    assert_eq!(able(&opened, cx), (false, false));
    assert_eq!(says(&opened, "run-cancel", cx), None, "once is enough");
    opened.pass(cx, SECOND * 4);
    let (title, more) = progress(&opened, cx);
    assert!(title.starts_with("Cancelled after 6."), "{title}");
    assert_eq!(more, "500 rows had arrived.");
    assert_eq!(able(&opened, cx), (true, false));
}

#[gpui_kit::test]
fn a_run_that_never_left_says_that_nothing_was_sent(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    opened.connector.on_connect(script().hold(&Gate::new()));
    press(&opened, &["secondary-enter"], cx);
    opened.look(cx, |window, cx| window.click("editor-cancel", cx));
    opened.settle(cx);
    shows(&opened, "Cancelled", "Nothing was sent to orders-dev.", cx);
    assert!(sent(&opened).is_empty());
}

#[gpui_kit::test]
fn a_run_can_be_cancelled_from_the_results(cx: &mut TestAppContext) {
    for by_key in [true, false] {
        let opened = run(script().hang(), cx);
        // The Cancel button there is what can have the focus below. In a text, Tab is a letter.
        opened.look(cx, |window, cx| {
            let button = window.find("run-cancel");
            assert_eq!(button.label(), Some("Cancel"));
            for _ in 0..30 {
                if has_focus(window, "run-cancel") {
                    break;
                }
                window.focus_next(cx);
                window.render_frame(cx);
            }
            assert!(has_focus(window, "run-cancel"));
            match by_key {
                true => window.press("secondary-.", cx),
                false => window.press("enter", cx),
            }
        });
        assert_eq!(progress(&opened, cx).0, "Cancelling…");
        assert_eq!(opened.connector.cancels(), 1);
        // The button is gone. Its tab still hears the keys.
        opened.look(cx, |window, _| assert!(has_focus(window, "run")));
        opened.pass(cx, SECOND * 6);
        press(&opened, &["secondary-enter"], cx);
        opened.settle(cx);
        assert_eq!(sent(&opened).len(), 2);
    }
}

#[gpui_kit::test]
fn cancel_does_nothing_while_nothing_runs(cx: &mut TestAppContext) {
    let opened = run(script().rows(1), cx);
    press(&opened, &["secondary-."], cx);
    assert_eq!(says(&opened, "editor-refused", cx), None);
    assert_eq!(opened.connector.cancels(), 0);
    assert_eq!(progress(&opened, cx).0, "1 row, all loaded");
}

#[gpui_kit::test]
fn a_second_run_has_to_wait_for_the_first(cx: &mut TestAppContext) {
    let opened = run(script().hang(), cx);
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(
        says(&opened, "editor-refused", cx).as_deref(),
        Some("The last statement is not over yet. Cancel it first.")
    );
    press(&opened, &["secondary-."], cx);
    assert_eq!(says(&opened, "editor-refused", cx), None);
}

#[gpui_kit::test]
fn at_the_limit_both_run_and_cancel_work(cx: &mut TestAppContext) {
    let opened = run(script().rows(25_000), cx);
    opened.pass(cx, SECOND);
    assert_eq!(progress(&opened, cx).0, "10,000 rows, more available");
    assert_eq!(able(&opened, cx), (true, true));
    press(&opened, &["secondary-."], cx);
    opened.settle(cx);
    let (title, more) = progress(&opened, cx);
    assert!(title.starts_with("Cancelled after"), "{title}");
    assert_eq!(more, "10,000 rows had arrived.");
}

#[gpui_kit::test]
fn a_run_that_fails_says_so_and_why(cx: &mut TestAppContext) {
    let missing = || DatabaseError {
        position: Some(15),
        ..database_error("42703", "column \"amont\" does not exist")
    };
    let failures = [
        (
            script().fail(missing()),
            "The run failed",
            "orders-dev answered 42703: column \"amont\" does not exist",
        ),
        (
            script().rows(500).wait(SECOND).lose_connection(),
            "Connection lost after 500 rows",
            "More rows exist.",
        ),
        (
            script().lose_connection(),
            "The run failed",
            "The connection to orders-dev was lost before the first row.",
        ),
        (
            script().panic(),
            "The run failed",
            "The fault is in Tandem and not in the statement.",
        ),
    ];
    for (script, title, more) in failures {
        let opened = run(script, cx);
        opened.pass(cx, SECOND);
        shows(&opened, title, more, cx);
        assert_eq!(able(&opened, cx), (true, false));
    }
}

#[gpui_kit::test]
fn a_source_that_cannot_be_reached_is_named(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    let error = connect_error(ConnectCause::WrongPassword);
    let message = error.message.clone();
    opened.connector.on_connect(script().fail(error));
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    let more = format!("There is no connection to orders-dev: {message}");
    shows(&opened, "The run failed", &more, cx);
}

#[gpui_kit::test]
fn a_tab_keeps_its_cursor_and_its_history_while_another_is_on_top(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1;\nSELECT 2;", cx);
    press(&opened, &["up", "shift-home"], cx);
    press(&opened, &["secondary-t"], cx);
    assert_eq!(says(&opened, "editor-bracket", cx), None);
    press(&opened, &["ctrl-shift-tab"], cx);
    assert_eq!(
        says(&opened, "editor-bracket", cx).as_deref(),
        Some("Run sends line 1")
    );
    // The selection is replaced, and undone is what was done before the other tab opened.
    press(&opened, &["x"], cx);
    assert_eq!(text(&opened, cx), "x\nSELECT 2;");
    press(&opened, &["secondary-z", "secondary-z"], cx);
    assert_eq!(text(&opened, cx), "");
}

/// Of the first tab.
fn text(opened: &Opened, cx: &mut TestAppContext) -> String {
    opened.settle(cx);
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].text.to_string())
}
