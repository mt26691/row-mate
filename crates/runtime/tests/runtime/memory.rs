//! The cap for all results together. What the process really takes is measured in `tests/resident.rs`.

use std::sync::Arc;
use std::time::Duration;

use tandem_connector_api::Connector;
use tandem_core::{
    Actor, CancelReason, ClientId, Command, Effect, Extent, Run, RunEnd, RunId, RunLimits,
    RunState, RunTarget, TabId,
};
use tandem_runtime::Cell;
use tandem_testkit::arrow::array::{ArrayRef, StringArray};
use tandem_testkit::{FakeConnector, script};
use tokio::time::{Instant, sleep};

use crate::odd::{Odd, Way};
use crate::support::App;

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const FULL: RunEnd = RunEnd::Succeeded(Extent::Memory);

/// `SELECT 1` has 5,000 rows, and `SELECT 2` more than any of these tests has room for.
fn fake() -> FakeConnector {
    let fake = FakeConnector::new();
    fake.on("SELECT 0", script());
    fake.on("SELECT 1", script().rows(5_000));
    fake.on("SELECT 2", script().rows(1_000_000));
    fake
}

/// With room for so many results of `SELECT 1`.
async fn room_for(results: f64) -> (App, usize) {
    let fake = fake();
    let mut app = App::new(&fake);
    finished(&mut app).await;
    let one = app.runtime().results().memory();
    let app = App::new(&fake);
    let cap = (one as f64 * results) as usize;
    app.runtime().keep_results_within(cap);
    (app, cap)
}

/// A result of `SELECT 1` in a tab of its own.
async fn finished(app: &mut App) -> RunId {
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, ALL);
    run
}

fn start_large(app: &mut App) -> RunId {
    let tab = app.tab("SELECT 2");
    run_without_limit(app, tab)
}

fn run_without_limit(app: &mut App, tab: TabId) -> RunId {
    let most = RunLimits::rows(RunLimits::MOST_ROWS);
    app.run_this(tab, RunTarget::All, most)
}

fn memory(app: &App) -> usize {
    app.runtime().results().memory()
}

fn is_evicted(app: &App, run: RunId) -> bool {
    let evicted = app.workspace.run(run).unwrap().evicted;
    let seen = app.runtime().results().rows(run).is_some();
    assert!(!(evicted && seen), "{run} is said to be gone and is not");
    evicted
}

async fn until_evicted(app: &mut App, run: RunId) {
    app.until(|app| is_evicted(app, run)).await;
}

#[tokio::test(start_paused = true)]
async fn a_result_that_fills_the_memory_alone_stops_and_keeps_its_rows() {
    let (mut app, cap) = room_for(2.5).await;
    let run = start_large(&mut app);
    assert_eq!(app.until_over(run).await, FULL);
    let rows = app.rows(run);
    assert_eq!(app.workspace.run(run).unwrap().tally.rows, rows as u64);
    assert!((11_000..13_000).contains(&rows), "{rows}");
    assert!((cap * 9 / 10..=cap).contains(&memory(&app)));
    let seen = app.runtime().results().rows(run).unwrap();
    let last = seen.cell(rows - 1, 0);
    assert_eq!(
        last,
        Some(Cell::Integer(rows as i64)),
        "and no row is missing"
    );
}

#[tokio::test(start_paused = true)]
async fn the_result_that_was_viewed_least_recently_goes_first() {
    let (mut app, cap) = room_for(3.5).await;
    let oldest = finished(&mut app).await;
    let (second, third) = (finished(&mut app).await, finished(&mut app).await);
    let _ = app.runtime().results().rows(oldest);

    let fourth = finished(&mut app).await;
    until_evicted(&mut app, second).await;
    app.runtime().results().viewed(third);
    let fifth = finished(&mut app).await;
    until_evicted(&mut app, oldest).await;
    for run in [third, fourth, fifth] {
        assert!(!is_evicted(&app, run));
        assert_eq!(app.rows(run), 5_000);
    }
    assert!(memory(&app) <= cap);

    let place = |wanted: &Command| {
        let mut heard = app.heard.iter();
        heard.position(|(_, heard)| heard == wanted)
    };
    let gone = place(&Command::ResultEvicted { run: second });
    let over = app
        .heard
        .iter()
        .position(|(_, heard)| matches!(heard, Command::RunFinished { run, .. } if *run == second));
    assert!(over < gone, "a run that is not over could still load more");
}

#[tokio::test(start_paused = true)]
async fn the_result_on_the_screen_stays_and_the_other_run_stops() {
    let (mut app, _) = room_for(2.5).await;
    let seen = finished(&mut app).await;
    let run = start_large(&mut app);
    app.runtime().results().viewed(seen);
    assert_eq!(app.until_over(run).await, FULL);
    assert!(!is_evicted(&app, seen));
    assert!((6_500..7_600).contains(&app.rows(run)));
}

/// No agent can start a run before S5, so this hands one over as the workspace will.
#[tokio::test(start_paused = true)]
async fn an_agent_does_not_evict_what_the_human_started_last() {
    let (mut app, _) = room_for(2.5).await;
    let seen = finished(&mut app).await;
    let mut run = Run::clone(app.workspace.run(seen).unwrap());
    let source = app.workspace.source(run.source).unwrap().clone();
    run.id = RunId::new(1);
    run.tab = TabId::new(1);
    run.text = "SELECT 2".into();
    run.limits = RunLimits::rows(RunLimits::MOST_ROWS);
    run.actor = Actor::Agent {
        client: ClientId::new(1),
        label: "agent".into(),
    };
    let id = run.id;
    let start = Effect::StartRun {
        run: Arc::new(run),
        source,
    };
    app.runtime.as_mut().unwrap().carry_out(vec![start]);
    app.until(|app| app.times_finished(id) == 1).await;
    assert!(!is_evicted(&app, seen));
    assert!((6_500..7_600).contains(&app.rows(id)));
}

#[tokio::test(start_paused = true)]
async fn a_connector_that_does_not_wait_while_the_rows_do_makes_no_hole() {
    let odd = Odd::new(&fake(), Way::HurriesOn);
    let mut app = App::with(Arc::new(odd), Arc::default());
    let first = finished(&mut app).await;
    let held = app.runtime().results().rows(first).unwrap();
    app.runtime().keep_results_within(memory(&app));
    let run = start_large(&mut app);
    until_evicted(&mut app, first).await;
    sleep(Duration::from_millis(500)).await;
    drop(held);
    assert_eq!(app.until_over(run).await, ALL);
    let rows = app.runtime().results().rows(run).unwrap();
    let cells = [0, 999, 1_000, 1_999].map(|row| rows.cell(row, 0));
    assert_eq!(cells, [1, 1, 2, 2].map(|value| Some(Cell::Integer(value))));
}

#[tokio::test(start_paused = true)]
async fn a_run_that_can_load_more_is_never_evicted() {
    let (mut app, cap) = room_for(3.5).await;
    let tab = app.tab("SELECT 2");
    let paused = app.run(tab);
    app.until_paused(paused, 10_000).await;
    let other = start_large(&mut app);
    assert_eq!(app.until_over(other).await, FULL);
    assert_eq!(app.rows(paused), 10_000);

    app.runtime().results().viewed(paused);
    app.press(Command::LoadMore { run: paused });
    assert_eq!(app.until_over(paused).await, FULL);
    assert!(app.rows(paused) > 14_000, "the other one made room");
    assert!(is_evicted(&app, other));
    assert!(memory(&app) <= cap);
}

#[tokio::test(start_paused = true)]
async fn runs_that_fill_the_memory_together_stop_and_the_one_on_the_screen_keeps_its_rows() {
    let (mut app, cap) = room_for(4.0).await;
    let runs = [(); 3].map(|()| start_large(&mut app));
    while runs.iter().any(|run| app.end(*run).is_none()) {
        assert!(app.hear().await.is_some());
        assert!(memory(&app) <= cap);
    }
    for run in runs {
        assert_eq!(app.end(run), Some(FULL));
    }
    // How many rows each one got depends on who asked first.
    assert!(!is_evicted(&app, runs[2]), "the human started it last");
    let counted = app.workspace.run(runs[2]).unwrap().tally.rows;
    assert_eq!(app.rows(runs[2]) as u64, counted);
    assert!(memory(&app) > cap * 9 / 10, "nobody stopped too early");
}

#[tokio::test(start_paused = true)]
async fn the_cap_holds_while_nobody_listens() {
    let (mut app, cap) = room_for(3.5).await;
    let mut runs = Vec::new();
    for _ in 0..4 {
        runs.push(start_large(&mut app));
        let small = app.tab("SELECT 1");
        runs.push(app.run(small));
    }
    for _ in 0..100 {
        sleep(Duration::from_secs(1)).await;
        assert!(memory(&app) <= cap);
    }
    // What is left can be little: a large result goes as a whole if the run that was started last needs its room. But
    // no run stopped and no result went while everything still had room, which is 17,500 rows.
    let mut together = 0;
    for run in runs {
        app.until_over(run).await;
        together += app.workspace.run(run).unwrap().tally.rows;
    }
    assert!(together > 15_000, "{together}");
}

#[tokio::test(start_paused = true)]
async fn nothing_goes_in_vain() {
    let make = |text: &str, number| {
        let size = if text == "SELECT 1" { 1_000 } else { 50_000 };
        let value = Arc::new(StringArray::from(vec!["x".repeat(size)])) as ArrayRef;
        (number == 0).then(|| vec![value])
    };
    let odd = Odd::new(&fake(), Way::Makes(make));
    let mut app = App::with(Arc::new(odd), Arc::default());
    app.runtime().keep_results_within(40_000);
    let small = finished(&mut app).await;
    let run = start_large(&mut app);
    assert_eq!(app.until_over(run).await, FULL);
    assert_eq!(app.rows(run), 0, "one value is larger than everything");
    assert!(
        !is_evicted(&app, small),
        "and would be without this one too"
    );
}

#[tokio::test(start_paused = true)]
async fn a_result_without_rows_makes_no_room_and_stays() {
    let (mut app, _) = room_for(1.5).await;
    let tab = app.tab("SELECT 0");
    let empty = app.run(tab);
    app.until_over(empty).await;
    let first = finished(&mut app).await;
    finished(&mut app).await;
    until_evicted(&mut app, first).await;
    assert!(!is_evicted(&app, empty));
}

#[tokio::test(start_paused = true)]
async fn an_evicted_result_counts_until_the_interface_lets_go_of_it() {
    let (mut app, cap) = room_for(1.5).await;
    let first = finished(&mut app).await;
    let held = app.runtime().results().rows(first).unwrap();
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    until_evicted(&mut app, first).await;
    sleep(Duration::from_secs(1)).await;
    while app.answers.try_next().is_some() {}
    assert!(app.end(run).is_none());
    assert!(app.rows(run) < 5_000, "there is no room yet");
    assert!(memory(&app) <= cap);
    assert_eq!(held.cell(4_999, 0), Some(Cell::Integer(5_000)));
    drop(held);
    assert_eq!(app.until_over(run).await, ALL);
    assert_eq!(app.rows(run), 5_000);
}

#[tokio::test(start_paused = true)]
async fn an_interface_that_never_lets_go_does_not_hold_up_a_run_for_long() {
    let (mut app, _) = room_for(1.5).await;
    let first = finished(&mut app).await;
    let _held = app.runtime().results().rows(first).unwrap();
    let start = Instant::now();
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, FULL);
    assert_eq!(start.elapsed().as_secs(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_run_that_waits_for_room_can_be_cancelled_or_closed() {
    for close in [false, true] {
        let (mut app, _) = room_for(1.5).await;
        let first = finished(&mut app).await;
        let _held = app.runtime().results().rows(first).unwrap();
        let tab = app.tab("SELECT 1");
        let run = app.run(tab);
        until_evicted(&mut app, first).await;
        let start = Instant::now();
        let reason = if close {
            app.runtime().closer().close().await;
            CancelReason::TabClosed
        } else {
            app.cancel(run);
            CancelReason::ByHuman
        };
        assert_eq!(app.until_over(run).await, RunEnd::Cancelled(reason));
        assert!(start.elapsed() < Duration::from_millis(100));
        assert!(close || app.rows(run) > 0);
    }
}

#[tokio::test(start_paused = true)]
async fn the_next_run_of_a_tab_needs_no_room_beside_the_one_before() {
    let (mut app, _) = room_for(1.2).await;
    let tab = app.tab("SELECT 1");
    let mut grid = None;
    for _ in 0..3 {
        let run = app.run(tab);
        app.until_state(run, RunState::Running).await;
        // Until now the grid has shown the rows of the run before.
        drop(grid);
        assert_eq!(app.until_over(run).await, ALL);
        grid = app.runtime().results().rows(run);
    }
    let evicted = |(_, heard): &(_, Command)| matches!(heard, Command::ResultEvicted { .. });
    assert!(!app.heard.iter().any(evicted));
}

#[tokio::test(start_paused = true)]
async fn a_lower_cap_counts_for_the_next_rows() {
    let (mut app, cap) = room_for(3.5).await;
    for _ in 0..3 {
        finished(&mut app).await;
    }
    app.runtime().keep_results_within(cap / 3);
    let run = finished(&mut app).await;
    assert_eq!(app.rows(run), 5_000);
    assert!(memory(&app) <= cap / 3);
}

#[tokio::test(start_paused = true)]
async fn a_connector_that_goes_on_after_the_end_makes_no_hole() {
    let odd = Odd::new(&fake(), Way::IgnoresStop);
    let mut app = App::with(Arc::new(odd), Arc::default());
    app.runtime().keep_results_within(4_000);
    let run = start_large(&mut app);
    assert_eq!(
        app.until_over(run).await,
        FULL,
        "whatever the connector says"
    );
    assert_eq!(app.rows(run), 0);
    assert_eq!(app.workspace.run(run).unwrap().tally.rows, 0);
}

#[tokio::test(start_paused = true)]
async fn a_connector_that_hangs_when_the_memory_is_full_is_given_up() {
    let fake = fake();
    let odd = Odd::new(&fake, Way::HangsAfterStop);
    let mut app = App::with(Arc::new(odd), Arc::default());
    app.runtime().keep_results_within(4_000);
    let start = Instant::now();
    let tab = app.tab("SELECT 2");
    for connections in 1..3 {
        let run = run_without_limit(&mut app, tab);
        let end = app.until_over(run).await;
        assert_eq!(
            end,
            RunEnd::Abandoned(None),
            "nobody knows whether it has stopped"
        );
        assert_eq!(fake.connections(), connections);
    }
    let patience = fake.capabilities().cancel.unwrap();
    assert_eq!(start.elapsed(), patience * 2);
}
