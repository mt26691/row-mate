use std::sync::{Arc, Mutex};
use std::time::Duration;

use tandem_core::{
    Command, ConnectCause, Extent, Progress, Refusal, RunEnd, RunError, RunLimits, RunTarget,
    TextRange,
};
use tandem_runtime::Cell;
use tandem_testkit::{FakeConnector, connect_error, database_error, script};
use tokio::time::sleep;

use crate::odd::{Odd, Way};
use crate::support::{App, limits, selection};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const AT_LIMIT: RunEnd = RunEnd::Succeeded(Extent::Limit);

fn refused(why: Refusal) -> RunEnd {
    RunEnd::Failed(RunError::Refused(why))
}

#[tokio::test(start_paused = true)]
async fn a_run_brings_its_rows() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1_234));
    let mut app = App::new(&fake);
    let tab = app.tab("  SELECT 1;");
    let run = app.run(tab);
    assert!(
        app.runtime().results().rows(run).is_none(),
        "nothing has arrived"
    );

    assert_eq!(app.until_over(run).await, ALL);
    let found = app.workspace.run(run).unwrap();
    assert_eq!(found.statement, Some(TextRange::new(2, 10)));
    assert_eq!(found.tally.rows, 1_234);
    let rows = app.runtime().results().rows(run).unwrap();
    assert_eq!(rows.len(), 1_234);
    assert_eq!(*rows.columns()[1].name, "name");
    for row in [0, 499, 500, 1_233] {
        assert_eq!(rows.cell(row, 0), Some(Cell::Integer(row as i64 + 1)));
        let name = format!("row {}", row + 1);
        assert_eq!(rows.cell(row, 1), Some(Cell::Text(&name)));
    }
    assert_eq!(rows.cell(1_234, 0), None);
    assert_eq!(rows.cell(0, 2), None);
}

#[tokio::test(start_paused = true)]
async fn a_result_without_rows_has_its_columns() {
    let fake = FakeConnector::new();
    fake.on("SELECT nothing", script().rows(0));
    fake.on("SET x = 1", script());
    let mut app = App::new(&fake);
    for (text, columns) in [("SELECT nothing", 2), ("SET x = 1", 0)] {
        let tab = app.tab(text);
        let run = app.run(tab);
        assert_eq!(app.until_over(run).await, ALL);
        let rows = app.runtime().results().rows(run).unwrap();
        assert_eq!((rows.columns().len(), rows.is_empty()), (columns, true));
    }
}

#[tokio::test(start_paused = true)]
async fn only_the_statement_that_was_meant_reaches_the_server() {
    let fake = FakeConnector::new();
    fake.on_any(|_| Some(script().rows(1)));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 'á'; SELECT 2; SELECT 3");
    let cases = [
        (RunTarget::AtCursor(15), Ok(("SELECT 2", 13))),
        (RunTarget::AtCursor(31), Ok(("SELECT 3", 23))),
        (selection(12, 22), Ok(("SELECT 2", 13))),
        (selection(13, 19), Ok(("SELECT", 13))),
        (selection(0, 22), Err(Refusal::SeveralStatements)),
        (selection(12, 13), Err(Refusal::NoStatement)),
        (RunTarget::All, Err(Refusal::SeveralStatements)),
    ];
    for (target, expected) in cases {
        let run = app.run_this(tab, target, limits());
        let end = app.until_over(run).await;
        match expected {
            Ok((text, start)) => {
                assert_eq!(end, ALL);
                assert_eq!(fake.statements().last().unwrap(), text);
                let place = app.workspace.run(run).unwrap().statement;
                assert_eq!(place, Some(TextRange::new(start, start + text.len())));
            }
            Err(why) => assert_eq!(end, refused(why), "{target:?}"),
        }
    }
    assert_eq!(fake.statements().len(), 4);
}

#[tokio::test(start_paused = true)]
async fn nothing_to_run_opens_no_connection() {
    let fake = FakeConnector::new();
    let mut app = App::new(&fake);
    let tab = app.tab("  \n");
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, refused(Refusal::NoStatement));
    assert_eq!(fake.connections(), 0);
}

#[tokio::test(start_paused = true)]
async fn each_tab_keeps_a_session_of_its_own() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().wait(Duration::from_secs(1)).rows(1));
    let mut app = App::new(&fake);
    let (one, other) = (app.tab("SELECT 1"), app.tab("SELECT 1"));
    assert_eq!(fake.connections(), 0, "an open tab alone needs none");
    for _ in 0..3 {
        // At the same time, so the fake would panic if they shared one.
        let runs = [app.run(one), app.run(other)];
        for run in runs {
            assert_eq!(app.until_over(run).await, ALL);
        }
    }
    assert_eq!((fake.connections(), fake.open_sessions()), (2, 2));
}

#[tokio::test(start_paused = true)]
async fn rows_come_in_steps_until_all_are_loaded() {
    let fake = FakeConnector::new();
    fake.on(
        "SELECT 1",
        script().wait(Duration::from_secs(2)).rows(25_000),
    );
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    for rows in [10_000, 20_000] {
        app.until_paused(run, rows).await;
        assert_eq!(app.rows(run) as u64, rows);
        sleep(Duration::from_secs(59)).await;
        app.press(Command::LoadMore { run });
    }
    assert_eq!(app.until_over(run).await, ALL);
    assert_eq!(app.rows(run), 25_000);
    let tally = app.workspace.run(run).unwrap().tally;
    assert_eq!(tally.rows, 25_000);
    let worked = tally.took;
    assert!(
        worked >= Duration::from_secs(2) && worked < Duration::from_secs(3),
        "the pauses are not work, and it says {worked:?}"
    );
    assert_eq!(fake.statements().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_pause_says_how_long_it_lasts_and_then_the_run_is_over() {
    let fake = FakeConnector::new();
    fake.wait_at_limit(Duration::from_secs(7));
    fake.on("SELECT 1", script().rows(11));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let run = app.run_this(tab, RunTarget::All, RunLimits::rows(10));
    app.until_paused(run, 10).await;
    let last = app.progress(run).pop().unwrap().1;
    assert!(matches!(last, Progress::Paused { left, .. } if left == Duration::from_secs(7)));
    assert_eq!(app.until_over(run).await, AT_LIMIT);
    assert_eq!(app.rows(run), 10, "they stay");

    let again = app.run(tab);
    assert_eq!(app.until_over(again).await, ALL);
    assert_eq!(fake.connections(), 1, "the session is still good");
}

#[tokio::test(start_paused = true)]
async fn another_run_ends_the_paused_one_and_takes_its_session() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(30));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let first = app.run_this(tab, RunTarget::All, RunLimits::rows(10));
    app.until_paused(first, 10).await;
    let second = app.run_this(tab, RunTarget::All, RunLimits::rows(20));
    assert_eq!(app.rows(first), 10, "until there are others");
    app.until_paused(second, 20).await;
    assert!(
        app.runtime().results().rows(first).is_none(),
        "nobody sees them any more"
    );
    assert_eq!(app.times_finished(first), 1);
    assert_eq!(app.end(first), Some(AT_LIMIT));
    assert_eq!((fake.connections(), fake.cancels()), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn a_result_goes_when_nobody_can_see_it_any_more() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(10));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let first = app.run(tab);
    app.until_over(first).await;
    let held = app.runtime().results().rows(first).unwrap();
    let second = app.run(tab);
    app.until_over(second).await;
    assert!(app.runtime().results().rows(first).is_none());
    assert_eq!(held.len(), 10, "what a grid still holds stays readable");
}

#[tokio::test(start_paused = true)]
async fn rows_that_nobody_can_see_any_more_leave_the_memory() {
    let batches = Arc::new(Mutex::new(Vec::new()));
    let odd = Odd::new(
        &FakeConnector::new(),
        Way::RemembersItsRows(batches.clone()),
    );
    let mut app = App::with(Arc::new(odd), Arc::default());
    let (tab, other) = (app.tab("SELECT 1"), app.tab("SELECT 1"));
    for tab in [tab, other, tab] {
        let run = app.run(tab);
        app.until_over(run).await;
    }
    let in_memory = || {
        let batches = batches.lock().unwrap();
        let there = batches.iter().map(|batch| batch.strong_count() > 0);
        there.collect::<Vec<_>>()
    };
    // Another thread frees them, a moment later.
    sleep(Duration::from_millis(1)).await;
    assert_eq!(in_memory(), [false, true, true]);
    app.runtime().closer().close().await;
    sleep(Duration::from_millis(1)).await;
    assert_eq!(in_memory(), [false; 3]);
}

#[tokio::test(start_paused = true)]
async fn rows_that_came_with_the_end_are_there_too() {
    let odd = Odd::new(&FakeConnector::new(), Way::LeavesItsRows);
    let mut app = App::with(Arc::new(odd), Arc::default());
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Succeeded(Extent::All));
    assert_eq!(app.rows(run), 2);
    assert_eq!(app.workspace.run(run).unwrap().tally.rows, 2);
}

#[tokio::test(start_paused = true)]
async fn what_the_server_says_is_the_end_and_the_rows_before_it_stay() {
    let error = database_error("22012", "division by zero");
    let fake = FakeConnector::new();
    fake.on("SELECT 1/0", script().rows(3).fail(error.clone()));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1/0");
    for _ in 0..2 {
        let run = app.run(tab);
        let end = app.until_over(run).await;
        assert_eq!(end, RunEnd::Failed(error.clone().into()));
        assert_eq!(app.rows(run), 3);
    }
    assert_eq!(
        fake.connections(),
        1,
        "an error is no reason to connect again"
    );
}

#[tokio::test(start_paused = true)]
async fn a_lost_connection_keeps_its_rows_and_the_next_run_connects_again() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(500).lose_connection());
    fake.on("SELECT 2", script().rows(1));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1; SELECT 2");
    let run = app.run_this(tab, RunTarget::AtCursor(0), limits());
    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Failed(RunError::ConnectionLost));
    assert_eq!(app.rows(run), 500);

    let run = app.run_this(tab, RunTarget::AtCursor(12), limits());
    assert_eq!(app.until_over(run).await, ALL);
    assert_eq!(fake.connections(), 2);
    assert_eq!(fake.statements().len(), 2, "nothing is sent twice");
}

#[tokio::test(start_paused = true)]
async fn a_failed_connection_says_why_and_the_next_run_tries_again() {
    let error = connect_error(ConnectCause::NoFreeSlot);
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1));
    fake.on_connect(script().fail(error.clone()));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Failed(RunError::Connect(error)));
    assert_eq!(fake.statements(), Vec::<String>::new());

    fake.on_connect(script());
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, ALL);
}
