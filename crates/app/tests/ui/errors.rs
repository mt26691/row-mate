//! A run that fails: what is said, what is marked in the text, and how a person gets there.
//!
//! How the mark follows its line through every kind of change is tested in `src/editor/place.rs`, and what needs the
//! kit's own editor in `src/editor/tests.rs`.

mod missing;

use crate::{
    editor::{a_tab_with, able, press, run, says, sent, text},
    support::{Given, Opened, has_focus},
};
use gpui_kit::{App, TestAppContext, Window, px, test::TestWindowExt};
use std::time::Duration;
use tandem_core::{
    ConnectCause, ConnectError, DatabaseCause, DatabaseError, Environment, RunError,
};
use tandem_testkit::{Gate, Script, connect_error, database_error, script};

const SECOND: Duration = Duration::from_secs(1);

/// What stands in the lower half, from top to bottom.
#[derive(Debug, PartialEq, Eq)]
struct Told {
    plain: Option<String>,
    said: Option<String>,
    more: Vec<String>,
    how_far: String,
}

fn told(opened: &Opened, cx: &mut TestAppContext) -> Option<Told> {
    opened.look(cx, |window, _| {
        let label = |id: &'static str| Some(window.try_find(id)?.label()?.to_owned());
        let more = (0..).map_while(|at: usize| {
            let line = window.try_find(("error-more", at))?;
            Some(line.label()?.to_owned())
        });
        Some(Told {
            plain: label("error-plain"),
            said: label("error-said"),
            more: more.collect(),
            how_far: label("error-how-far")?,
        })
    })
}

/// The buttons, in their order, and whether they can be pressed.
fn buttons(opened: &Opened, cx: &mut TestAppContext) -> Vec<(String, bool)> {
    opened.look(cx, |window, _| {
        let found = ["error-again", "error-go", "error-copy"].map(|id| {
            let button = window.try_find(id)?;
            Some((button.label()?.to_owned(), button.disabled() != Some(true)))
        });
        found.into_iter().flatten().collect()
    })
}

fn missing_column(position: usize) -> DatabaseError {
    DatabaseError {
        position: Some(position),
        hint: Some("Perhaps you meant to reference the column \"orders.amount\".".into()),
        ..database_error("42703", "column \"amont\" does not exist")
    }
}

fn by(cause: DatabaseCause, code: &str, message: &str) -> DatabaseError {
    DatabaseError {
        cause: Some(cause),
        ..database_error(code, message)
    }
}

/// Runs the third of five statements, which fails at `amont`. Its comment belongs to it, and has in front of the word
/// what makes bytes, characters and columns differ.
fn third_of_five(script: impl FnOnce(DatabaseError) -> Script, cx: &mut TestAppContext) -> Opened {
    let third = "-- Đối soát 🧾: số tiền đã trả\r\nSELECT '👩‍💻 tie\u{302}\u{301}ng',\r\n\tamont\r\nFROM orders";
    let text = format!("SELECT 1;\r\nSELECT 2;\r\n{third};\r\nSELECT 4;\r\nSELECT 5;");
    let opened = a_tab_with(&text, cx);
    let error = missing_column(third.find("amont").unwrap());
    opened.connector.on(third, script(error));
    press(&opened, &["up", "up", "secondary-enter"], cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), [third]);
    opened
}

#[gpui_kit::test]
fn the_word_in_the_third_statement_is_marked_and_the_server_has_its_say(cx: &mut TestAppContext) {
    let opened = third_of_five(|error| script().wait(SECOND).fail(error), cx);
    opened.pass(cx, SECOND);
    assert_eq!(
        says(&opened, "editor-error", cx).as_deref(),
        Some("Error in line 5, at “amont”")
    );
    let expected = Told {
        plain: None,
        said: Some("42703: column \"amont\" does not exist".into()),
        more: vec![
            "Hint from PostgreSQL: Perhaps you meant to reference the column \"orders.amount\"."
                .into(),
        ],
        how_far: "Failed after 1.0 s. No rows had arrived.".into(),
    };
    assert_eq!(told(&opened, cx), Some(expected));
    assert_eq!(
        buttons(&opened, cx),
        [
            ("Go to the error".into(), true),
            ("Copy the error".into(), true)
        ]
    );
    assert_eq!(able(&opened, cx), (true, false));
}

#[gpui_kit::test]
fn the_common_causes_have_a_sentence_and_keep_the_text_of_the_server(cx: &mut TestAppContext) {
    let limit = DatabaseCause::TimeLimit {
        after: Some(SECOND * 30),
    };
    let cases = [
        (
            DatabaseCause::StoppedByReplica,
            "The replica had to apply a change from the primary and stopped your query. Run it again. If it keeps \
             happening, make the query shorter.",
            Some("Run again"),
        ),
        (
            limit,
            "The server stops this role after 30 s. Ask for fewer rows, or raise statement_timeout in this tab first.",
            Some("Run again"),
        ),
        (
            DatabaseCause::TimeLimit { after: None },
            "The server has a time limit for this role and stopped your query. Ask for fewer rows, or raise \
             statement_timeout in this tab first.",
            Some("Run again"),
        ),
        (
            DatabaseCause::NoFreeConnection,
            "The server has no free connection. Run again in a moment, or close connections you no longer need.",
            Some("Run again"),
        ),
        (
            DatabaseCause::MissingPrivilege,
            "tester may not do this. Ask the owner for the privilege, or choose a source with another role.",
            None,
        ),
        (
            DatabaseCause::AbortedTransaction,
            "An error ended this transaction. PostgreSQL refuses every statement until you roll back.",
            None,
        ),
    ];
    for (cause, sentence, again) in cases {
        let error = by(cause, "57014", "máy chủ nói gì đó");
        let opened = run(script().fail(error), cx);
        let told = told(&opened, cx).unwrap();
        assert_eq!(told.plain.as_deref(), Some(sentence));
        assert_eq!(told.said.as_deref(), Some("57014: máy chủ nói gì đó"));
        let buttons = buttons(&opened, cx);
        let first = again.unwrap_or("Copy the error");
        assert_eq!(buttons[0], (first.to_owned(), true), "{sentence}");
        // Without a position there is no mark, and nowhere to go.
        assert_eq!(says(&opened, "editor-error", cx), None);
        assert!(buttons.iter().all(|(name, _)| name != "Go to the error"));
    }
}

#[gpui_kit::test]
fn what_the_server_named_is_said(cx: &mut TestAppContext) {
    let error = DatabaseError {
        schema: Some("billing".into()),
        table: Some("payouts".into()),
        ..by(
            DatabaseCause::MissingPrivilege,
            "42501",
            "permission denied for table payouts",
        )
    };
    let opened = run(script().fail(error), cx);
    let Told { plain, more, .. } = told(&opened, cx).unwrap();
    let plain = plain.unwrap();
    assert!(more.is_empty(), "the table is not named twice");
    assert!(
        plain.starts_with("tester may not read billing.payouts. Ask its owner for SELECT"),
        "{plain}"
    );

    let error = DatabaseError {
        detail: Some("Failing row contains (37, null).".into()),
        schema: Some("billing".into()),
        table: Some("payouts".into()),
        column: Some("amount".into()),
        constraint: Some("payouts_amount_check".into()),
        ..database_error("23514", "new row violates check constraint")
    };
    let opened = run(script().fail(error), cx);
    assert_eq!(
        told(&opened, cx).unwrap().more,
        [
            "Failing row contains (37, null).",
            "Table billing.payouts, column amount, constraint payouts_amount_check.",
        ]
    );
}

#[gpui_kit::test]
fn a_run_that_did_not_get_an_answer_says_so(cx: &mut TestAppContext) {
    // All of them wait, because a run that takes no time by the clock of the test is measured by the real one.
    let cases = [
        (
            script().rows(400).wait(SECOND).lose_connection(),
            "Connection lost after 400 rows. More rows may exist. A new run opens a new connection.",
            "Failed after 1.0 s.",
            "Connect and run again",
        ),
        (
            script().wait(SECOND).lose_connection(),
            "The connection to orders-dev was lost before the first row. A new run opens a new connection.",
            "Failed after 1.0 s.",
            "Connect and run again",
        ),
        (
            script().wait(SECOND).panic(),
            "Tandem itself has a fault here. It is not in your statement. Run it again.",
            "Failed after 1.0 s. No rows had arrived.",
            "Run again",
        ),
    ];
    for (script, plain, how_far, again) in cases {
        let opened = run(script, cx);
        opened.pass(cx, SECOND);
        let expected = Told {
            plain: Some(plain.into()),
            said: None,
            more: Vec::new(),
            how_far: how_far.into(),
        };
        assert_eq!(told(&opened, cx), Some(expected));
        // Nobody else said anything that could be copied.
        assert_eq!(buttons(&opened, cx), [(again.into(), true)]);
    }
    let opened = run(
        script().fail(RunError::Refused(tandem_core::Refusal::OnlyReads)),
        cx,
    );
    let told = told(&opened, cx).unwrap();
    assert_eq!(
        told.plain.as_deref(),
        Some(
            "This version only reads. It runs what it knows to only read, and this statement is not on that list."
        )
    );
    assert_eq!(told.how_far, "The statement was not run.");
    assert!(buttons(&opened, cx).is_empty());
}

/// A wrong password is not among these: the run waits until the human has answered.
#[gpui_kit::test]
fn a_source_that_cannot_be_reached_says_it_as_its_form_does(cx: &mut TestAppContext) {
    let certificate = "The certificate of the server expired on 2026-11-30.";
    let cases = [
        (
            ConnectCause::UnknownHost,
            None,
            "no such host",
            "No server has this name.",
        ),
        (
            ConnectCause::ClosedPort,
            None,
            "Connection refused",
            "The server refused the connection on port 5432.",
        ),
        (
            ConnectCause::UnknownDatabase,
            Some("3D000"),
            "database does not exist",
            "There is no database “orders” on this server.",
        ),
        (
            ConnectCause::NoFreeSlot,
            Some("53300"),
            "sorry, too many clients already",
            "The server has no free connection.",
        ),
        (
            ConnectCause::Other,
            Some("57P03"),
            "the database system is starting up",
            "Tandem could not connect.",
        ),
        (
            ConnectCause::NoAnswer,
            None,
            "the server did not answer in 10 s",
            "Tandem could not connect.",
        ),
        (
            ConnectCause::BadCertificate,
            None,
            certificate,
            "The server’s certificate is not valid.",
        ),
        (
            ConnectCause::UntrustedCertificate,
            None,
            certificate,
            "does not trust the server’s certificate.",
        ),
    ];
    for (cause, code, message, begins) in cases {
        let opened = a_tab_with("SELECT 1", cx);
        let error = ConnectError {
            cause,
            code: code.map(Into::into),
            message: message.into(),
        };
        opened.connector.on_connect(script().fail(error));
        press(&opened, &["secondary-enter"], cx);
        opened.settle(cx);
        let told = told(&opened, cx).unwrap();
        let plain = told.plain.unwrap();
        assert!(plain.contains(begins), "{plain}");
        assert_eq!(told.how_far, "The statement was not sent to orders-dev.");
        // What the connector said about a certificate explains it, so it stands there once.
        let said = match message == certificate {
            true => {
                assert!(plain.ends_with(certificate), "{plain}");
                None
            }
            false => Some(match code {
                Some(code) => format!("{code}: {message}"),
                None => message.to_owned(),
            }),
        };
        assert_eq!(told.said, said);
        assert_eq!(
            buttons(&opened, cx)[0],
            ("Connect and run again".into(), true)
        );
        assert_eq!(says(&opened, "editor-error", cx), None);
    }
}

#[gpui_kit::test]
fn run_again_sends_the_statement_that_failed_wherever_the_cursor_is(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1;\n\nSELECT 2;\n\nSELECT 3", cx);
    opened.connector.on(
        "SELECT 2",
        script().fail(by(DatabaseCause::StoppedByReplica, "40001", "conflict")),
    );
    press(&opened, &["up", "up", "secondary-enter"], cx);
    opened.settle(cx);
    press(&opened, &["secondary-end", ","], cx);
    opened.look(cx, |window, cx| window.click("error-again", cx));
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 2", "SELECT 2"]);

    press(&opened, &["up", "up", "end", "left", "4"], cx);
    assert_eq!(text(&opened, cx), "SELECT 1;\n\nSELECT 24;\n\nSELECT 3,");
    assert_eq!(buttons(&opened, cx)[0], ("Run again".into(), false));
    let how_far = told(&opened, cx).unwrap().how_far;
    assert!(
        how_far.ends_with("The statement has changed since. Run sends it as it is now."),
        "{how_far}"
    );
}

#[gpui_kit::test]
fn a_lost_connection_is_opened_again(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    let error = connect_error(ConnectCause::UnknownHost);
    opened.connector.on_connect(script().fail(error));
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    opened.connector.on_connect(script());
    opened.connector.on("SELECT 1", script().rows(3));
    opened.look(cx, |window, cx| window.click("error-again", cx));
    opened.settle(cx);
    assert_eq!(told(&opened, cx), None);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("3 rows, all loaded")
    );
}

#[gpui_kit::test]
fn f2_and_the_button_go_to_the_error_from_everywhere(cx: &mut TestAppContext) {
    for by_key in [true, false] {
        let opened = third_of_five(|error| script().fail(error), cx);
        press(&opened, &["secondary-home"], cx);
        opened.look(cx, |window, cx| {
            // In the results, where a person is after pressing Tab.
            tab_to(window, "error-copy", cx);
        });
        opened.look(cx, |window, cx| match by_key {
            true => window.press("f2", cx),
            false => window.click("error-go", cx),
        });
        // Where the cursor is shows what is written there.
        press(&opened, &["x"], cx);
        assert!(text(&opened, cx).contains("\txamont\r\n"));
    }
}

#[gpui_kit::test]
fn without_an_error_f2_changes_nothing(cx: &mut TestAppContext) {
    let opened = run(script().rows(3), cx);
    press(&opened, &["f2", "x"], cx);
    assert_eq!(text(&opened, cx), "SELECT 1x");
    assert_eq!(says(&opened, "editor-refused", cx), None);
}

#[gpui_kit::test]
fn the_mark_goes_with_its_line_and_f2_says_why(cx: &mut TestAppContext) {
    let opened = third_of_five(|error| script().fail(error), cx);
    press(
        &opened,
        &["secondary-home", "enter", "secondary-end", "x"],
        cx,
    );
    assert_eq!(
        says(&opened, "editor-error", cx).as_deref(),
        Some("Error in line 6, at “amont”")
    );
    press(&opened, &["f2", "x"], cx);
    assert_eq!(says(&opened, "editor-error", cx), None);
    assert_eq!(buttons(&opened, cx)[0], ("Go to the error".into(), false));
    let now = told(&opened, cx).unwrap();
    assert!(
        now.how_far
            .ends_with("The line with the error has changed since.")
    );
    assert!(now.said.is_some(), "the server's text stays");

    press(&opened, &["f2"], cx);
    assert_eq!(
        says(&opened, "editor-refused", cx).as_deref(),
        Some("The line with the error has changed since.")
    );
}

#[gpui_kit::test]
fn what_is_typed_while_the_statement_runs_moves_the_mark(cx: &mut TestAppContext) {
    let gate = Gate::new();
    let opened = third_of_five(|error| script().hold(&gate).fail(error), cx);
    press(
        &opened,
        &["secondary-home", "enter", "enter", "secondary-end", "x"],
        cx,
    );
    gate.open();
    opened.settle(cx);
    assert_eq!(
        says(&opened, "editor-error", cx).as_deref(),
        Some("Error in line 7, at “amont”")
    );
    press(&opened, &["f2", "y"], cx);
    assert!(text(&opened, cx).contains("\tyamont\r\n"));
}

#[gpui_kit::test]
fn the_next_run_takes_the_error_away_and_the_same_one_comes_again(cx: &mut TestAppContext) {
    let gate = Gate::new();
    let opened = a_tab_with("SELECT amont", cx);
    let held = gate.clone();
    opened.connector.on(
        "SELECT amont",
        script().hold(&held).fail(missing_column("SELECT ".len())),
    );
    let announced = |cx: &mut TestAppContext| says(&opened, "error-announced", cx);
    let once =
        "The run failed. 42703 column \"amont\" does not exist. Error in line 1, at “amont”.";

    press(&opened, &["secondary-enter"], cx);
    assert_eq!(announced(cx), None);
    gate.open();
    opened.settle(cx);
    assert_eq!(announced(cx).as_deref(), Some(once));
    // The mark moves, and the announcement does not change, or it would be read again.
    press(&opened, &["secondary-home", "enter"], cx);
    assert_eq!(announced(cx).as_deref(), Some(once));
    opened.pass(cx, SECOND * 4);
    assert_eq!(announced(cx), None);
    assert!(told(&opened, cx).is_some());

    press(&opened, &["secondary-end", "secondary-enter"], cx);
    opened.settle(cx);
    assert_eq!(sent(&opened).len(), 2);
    let again = announced(cx).unwrap();
    assert!(again.ends_with("Error in line 2, at “amont”."), "{again}");
}

#[gpui_kit::test]
fn a_run_takes_the_old_error_away_at_once(cx: &mut TestAppContext) {
    let opened = third_of_five(|error| script().fail(error), cx);
    opened.connector.on("SELECT 5", script().hang());
    press(&opened, &["secondary-end", "secondary-enter"], cx);
    assert_eq!(told(&opened, cx), None);
    assert_eq!(says(&opened, "editor-error", cx), None);
    // Nor can it be gone to.
    press(&opened, &["f2", "x"], cx);
    assert!(text(&opened, cx).ends_with("SELECT 5;x"));
}

#[gpui_kit::test]
fn an_error_in_one_tab_is_not_seen_in_another(cx: &mut TestAppContext) {
    let opened = third_of_five(|error| script().fail(error), cx);
    press(&opened, &["secondary-t"], cx);
    assert_eq!(told(&opened, cx), None);
    press(&opened, &["f2"], cx);
    assert_eq!(says(&opened, "editor-refused", cx), None);
    press(&opened, &["ctrl-shift-tab"], cx);
    assert!(told(&opened, cx).is_some());
    assert!(says(&opened, "editor-error", cx).is_some());
}

#[gpui_kit::test]
fn rows_that_had_arrived_stay_above_the_error(cx: &mut TestAppContext) {
    let long = vec!["một dòng dài"; 60].join("\n");
    for message in ["division by zero", &long] {
        let error = database_error("22012", message);
        let opened = run(script().rows(300).fail(error), cx);
        let how_far = told(&opened, cx).unwrap().how_far;
        assert!(how_far.ends_with("300 rows had arrived."), "{how_far}");
        opened.look(cx, |window, _| {
            let bounds = |id: &'static str| window.find(id).bounds();
            let (grid, rows, error) = (bounds("grid"), bounds("rows"), bounds("error"));
            assert!(rows.bottom() <= error.top());
            assert!(error.bottom() <= grid.bottom() + px(1.));
            assert!(error.size.height <= grid.size.height * (2. / 3.) + px(1.));
            // However long the text is, it can be seen how many they are and what can be done.
            assert!(bounds("error-how-far").bottom() <= grid.bottom());
            assert!(bounds("error-copy").bottom() <= grid.bottom());
            if message != long {
                assert!(error.size.height < grid.size.height * 0.45);
            }
        });
    }
}

#[gpui_kit::test]
fn a_long_text_is_whole_and_wraps(cx: &mut TestAppContext) {
    let lines = (1..=20).map(|n| format!("dòng {n}"));
    for message in ["x".repeat(5_000), lines.collect::<Vec<_>>().join("\n")] {
        let opened = run(script().fail(database_error("XX000", &message)), cx);
        let said = told(&opened, cx).unwrap().said.unwrap();
        assert_eq!(said, format!("XX000: {message}"));
        opened.look(cx, |window, _| {
            let bounds = |id: &'static str| window.find(id).bounds();
            let (pane, said) = (bounds("error"), bounds("error-said"));
            assert!(said.right() <= pane.right(), "{said:?} in {pane:?}");
            assert!(said.size.height > px(20. * 17.), "{said:?} in {pane:?}");
        });
    }
}

#[gpui_kit::test]
fn what_does_not_fit_can_be_read_without_a_mouse(cx: &mut TestAppContext) {
    let message = ["một dòng"; 100].join("\n");
    let opened = run(script().fail(database_error("XX000", &message)), cx);
    let last = |cx: &mut TestAppContext| {
        opened.look(cx, |window, _| {
            let bounds = |id: &'static str| window.find(id).bounds();
            bounds("error-said").bottom() <= bounds("error-copy").top()
        })
    };
    assert!(!last(cx));
    opened.look(cx, |window, cx| tab_to(window, "error-text", cx));
    press(&opened, &["end"], cx);
    assert!(last(cx));
    press(&opened, &["home"], cx);
    assert!(!last(cx));
    // A short text is no stop on the way to the buttons.
    let opened = run(script().fail(database_error("XX000", "một dòng")), cx);
    opened.look(cx, |window, cx| {
        for _ in 0..30 {
            window.focus_next(cx);
            window.render_frame(cx);
            assert!(!has_focus(window, "error-text"));
        }
    });
}

/// Presses Tab until this has the focus. In the editor, Tab is a letter.
fn tab_to(window: &mut Window, id: &'static str, cx: &mut App) {
    for _ in 0..30 {
        if has_focus(window, id) {
            return;
        }
        window.focus_next(cx);
        window.render_frame(cx);
    }
    panic!("Tab does not lead to {id}");
}

#[gpui_kit::test]
fn a_text_without_end_shows_its_beginning_and_is_copied_whole(cx: &mut TestAppContext) {
    let message = "á".repeat(12_000);
    let opened = run(script().fail(database_error("XX000", &message)), cx);
    let said = told(&opened, cx).unwrap().said.unwrap();
    let missing = "\n2,000 more characters are not shown. “Copy the error” takes all of it.";
    assert!(said.ends_with(missing), "{}", &said[said.len() - 100..]);
    assert_eq!(copied(&opened, cx), format!("XX000: {message}"));
}

/// Presses the button and returns what it put into the clipboard.
fn copied(opened: &Opened, cx: &mut TestAppContext) -> String {
    opened.look(cx, |window, cx| window.click("error-copy", cx));
    cx.read_from_clipboard().unwrap().text().unwrap()
}

#[gpui_kit::test]
fn the_error_is_copied_without_a_word_of_ours(cx: &mut TestAppContext) {
    let error = DatabaseError {
        detail: Some("Chi tiết".into()),
        table: Some("payouts".into()),
        constraint: Some("payouts_amount_check".into()),
        ..by(
            DatabaseCause::MissingPrivilege,
            "42501",
            "permission denied\r\nfor table payouts",
        )
    };
    let opened = run(script().fail(error), cx);
    assert_eq!(
        copied(&opened, cx),
        "42501: permission denied\nfor table payouts\nDETAIL: Chi tiết\nTABLE NAME: payouts\n\
         CONSTRAINT NAME: payouts_amount_check"
    );
    assert_eq!(buttons(&opened, cx).last().unwrap().0, "Copied");
    opened.pass(cx, SECOND * 2);
    assert_eq!(buttons(&opened, cx).last().unwrap().0, "Copy the error");
}

#[gpui_kit::test]
fn a_stranger_cannot_change_what_stands_around_its_text(cx: &mut TestAppContext) {
    let error = DatabaseError {
        table: Some("pay\u{202e}stuo\nx".into()),
        hint: Some("<a href='https://example.com'>press here</a> **now**".into()),
        ..by(
            DatabaseCause::MissingPrivilege,
            "42501",
            "column \"\u{200b}amount\"\u{202e} \u{1b}[31m\0",
        )
    };
    let opened = run(script().fail(error), cx);
    let told = told(&opened, cx).unwrap();
    assert!(
        told.plain
            .unwrap()
            .starts_with("tester may not read pay[U+202E]stuo x.")
    );
    assert_eq!(
        told.said.unwrap(),
        "42501: column \"[U+200B]amount\"[U+202E] [U+001B][31m[U+0000]"
    );
    assert_eq!(
        told.more[0],
        "Hint from PostgreSQL: <a href='https://example.com'>press here</a> **now**"
    );
}

#[gpui_kit::test]
fn the_keys_of_the_tab_work_when_a_focused_button_goes(cx: &mut TestAppContext) {
    let opened = run(
        script().fail(by(DatabaseCause::StoppedByReplica, "40001", "conflict")),
        cx,
    );
    opened.look(cx, |window, cx| {
        tab_to(window, "error-again", cx);
    });
    opened.connector.on("SELECT 1", script().hang());
    press(&opened, &["enter"], cx);
    opened.settle(cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "run")));
    press(&opened, &["enter", "space"], cx);
    assert_eq!(opened.connector.statements().len(), 2);
    assert_eq!(able(&opened, cx), (false, true));
    press(&opened, &["secondary-."], cx);
    opened.settle(cx);
    assert_eq!(opened.connector.cancels(), 1);
}

#[gpui_kit::test]
fn the_error_on_production_names_its_source(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source_of("orders-primary", Environment::Production)
        .open(cx);
    opened.look(cx, |window, cx| window.click(("source", 1u64), cx));
    crate::editor::paste(&opened, "SELECT 1", cx);
    opened.connector.on("SELECT 1", script().lose_connection());
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    let plain = told(&opened, cx).unwrap().plain.unwrap();
    assert!(plain.starts_with("The connection to orders-primary was lost"));
}
