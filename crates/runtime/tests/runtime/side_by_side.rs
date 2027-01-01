use std::sync::Arc;
use std::time::Instant;

use tandem_core::{Command, Extent, RunEnd, RunId, RunLimits, RunState, RunTarget};
use tandem_runtime::{Cell, Workers};
use tandem_testkit::{FakeConnector, database_error, script};

use crate::support::App;

/// On real threads, because the other tests share one and can never catch two things in the same moment. What is
/// cancelled here is cancelled somewhere in the middle, each time somewhere else.
#[test]
fn many_tabs_at_once_on_real_threads() {
    let workers = Workers::start().unwrap();
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(3_000));
    fake.on("SELECT 2", script().rows(25_000));
    fake.on(
        "SELECT 3",
        script().rows(700).fail(database_error("22012", "no")),
    );
    fake.on("SELECT 4", script().rows(700).panic());
    fake.on("SELECT 5", script().rows(700).lose_connection());
    let mut app = App::on(workers.handle(), Arc::new(fake.clone()), Arc::default());
    let tabs = [1, 2, 3, 4, 5, 1, 2].map(|number| app.tab(&format!("SELECT {number}")));
    let listener = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    for round in 0..60 {
        app.heard.clear();
        // The runs of 25,000 rows are paused since the last round, and end with this.
        let limits = RunLimits::rows(10_000);
        let runs = tabs.map(|tab| app.run_this(tab, RunTarget::All, limits));
        listener.block_on(async {
            for _ in 0..round % 20 {
                app.hear().await;
            }
            for (at, run) in runs.into_iter().enumerate() {
                if (at + round) % 3 == 0 && app.end(run).is_none() {
                    app.cancel(run);
                }
            }
            for run in runs {
                app.until(|app| {
                    let state = &app.workspace.run(run).unwrap().state;
                    matches!(state, RunState::Paused { .. } | RunState::Finished(_))
                })
                .await;
                check_rows(&app, run);
            }
        });
        let finished = |run: RunId| app.times_finished(run);
        for run in runs {
            assert_eq!(finished(run), usize::from(app.end(run).is_some()));
        }
    }
    workers.finish(&app.runtime().closer());
    assert_eq!(fake.open_sessions(), 0);
}

/// What the workspace says about a result is what a grid finds in it.
fn check_rows(app: &App, run: RunId) {
    let (tally, end) = (app.workspace.run(run).unwrap().tally, app.end(run));
    let Some(rows) = app.runtime().results().rows(run) else {
        assert_eq!(tally.rows, 0, "{end:?}");
        return;
    };
    assert_eq!(rows.len() as u64, tally.rows, "{end:?}");
    for row in (0..rows.len()).step_by(333) {
        assert_eq!(rows.cell(row, 0), Some(Cell::Integer(row as i64 + 1)));
    }
}

#[test]
fn quitting_stops_the_servers_and_returns() {
    let workers = Workers::start().unwrap();
    let fake = FakeConnector::new();
    let gate = tandem_testkit::Gate::new();
    fake.on("SELECT 1", script().hold(&gate));
    let mut app = App::on(workers.handle(), Arc::new(fake.clone()), Arc::default());
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    let listener = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    listener.block_on(gate.reached());
    workers.finish(&app.runtime().closer());
    assert_eq!((fake.cancels(), fake.open_sessions()), (1, 0));
    listener.block_on(async { while app.hear().await.is_some() {} });
    let closed = RunEnd::Cancelled(tandem_core::CancelReason::TabClosed);
    assert_eq!(app.end(run), Some(closed));
    assert!(matches!(
        app.heard.last(),
        Some((_, Command::RunFinished { .. }))
    ));
}

/// Every tab has a grid that holds what it shows, as in the app, and lets go of it when it hears that the rows are gone.
#[test]
fn many_grids_under_a_small_cap() {
    const CAP: usize = 700_000;
    let workers = Workers::start().unwrap();
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(3_000));
    fake.on("SELECT 2", script().rows(1_000_000));
    fake.on("SELECT 3", script().rows(9_000).panic());
    let mut app = App::on(workers.handle(), Arc::new(fake.clone()), Arc::default());
    app.runtime().keep_results_within(CAP);
    let tabs = [1, 2, 3, 1, 2, 1].map(|number| app.tab(&format!("SELECT {number}")));
    let listener = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let (mut evicted, mut full) = (0, 0);
    for round in 0..40 {
        app.heard.clear();
        let runs = tabs.map(|tab| app.run_this(tab, RunTarget::All, RunLimits::rows(1_000_000)));
        let mut grids = tabs.map(|_| None);
        listener.block_on(async {
            while runs.iter().any(|run| app.end(*run).is_none()) {
                assert!(app.hear().await.is_some());
                for (grid, run) in grids.iter_mut().zip(runs) {
                    *grid = app.runtime().results().rows(run);
                }
                app.runtime().results().viewed(runs[round % runs.len()]);
                assert!(app.runtime().results().memory() <= CAP);
            }
        });
        for run in runs {
            assert_eq!(app.times_finished(run), 1);
            let memory = Some(RunEnd::Succeeded(Extent::Memory));
            full += usize::from(app.end(run) == memory);
            evicted += usize::from(app.workspace.run(run).unwrap().evicted);
        }
    }
    assert!(full > 40 && evicted > 40, "{full} full, {evicted} evicted");

    // Everything that was ever counted is given back, by a thread of its own.
    listener.block_on(app.runtime().closer().close());
    let start = Instant::now();
    while app.runtime().results().memory() > 0 {
        assert!(start.elapsed().as_secs() < 10);
        std::thread::yield_now();
    }
}
