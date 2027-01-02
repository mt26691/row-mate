use std::time::Duration;

use tandem_core::{Command, Extent, Progress, RunEnd, RunLimits, RunState, RunTarget};
use tandem_testkit::{FakeConnector, Script, script};
use tokio::time::{Instant, sleep};

use crate::support::App;

fn often(times: usize, pause: Duration) -> Script {
    (0..times).fold(script(), |script, _| script.rows(500).wait(pause))
}

fn start(script: Script) -> (App, tandem_core::RunId) {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script);
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let most = RunLimits::rows(RunLimits::MOST_ROWS);
    let run = app.run_this(tab, RunTarget::All, most);
    (app, run)
}

fn rows_reported(app: &App, run: tandem_core::RunId) -> Vec<(Instant, u64)> {
    let reports = app.progress(run).into_iter();
    let rows = reports.filter_map(|(at, progress)| match progress {
        Progress::Rows(tally) => Some((at, tally.rows)),
        _ => None,
    });
    rows.collect()
}

#[tokio::test(start_paused = true)]
async fn a_fast_run_reports_thirty_times_a_second_at_most() {
    let (mut app, run) = start(often(2_000, Duration::from_millis(2)));
    assert_eq!(app.until_over(run).await, RunEnd::Succeeded(Extent::All));
    let reports = rows_reported(&app, run);
    assert!(reports.len() > 50, "and not much less: {}", reports.len());
    for (from, _) in &reports {
        let second = Duration::from_secs(1);
        let within = reports
            .iter()
            .filter(|(at, _)| at >= from && *at - *from < second);
        assert!(within.count() <= 30);
    }
}

#[tokio::test(start_paused = true)]
async fn the_first_rows_are_reported_at_once() {
    let wait = Duration::from_secs(5);
    let (mut app, run) = start(script().wait(wait).rows(500).wait(wait));
    let begin = Instant::now();
    app.until_state(run, RunState::Streaming).await;
    assert_eq!(begin.elapsed(), wait);
    assert_eq!(app.rows(run), 500);
}

#[tokio::test(start_paused = true)]
async fn what_comes_before_a_silence_is_reported_too() {
    let (mut app, run) = start(
        script()
            .rows(500)
            .wait(Duration::from_millis(1))
            .rows(7)
            .hang(),
    );
    let begin = Instant::now();
    app.until(|app| app.workspace.run(run).unwrap().tally.rows == 507)
        .await;
    assert!(begin.elapsed() < Duration::from_millis(40));
    assert_eq!(rows_reported(&app, run).len(), 2);
}

#[tokio::test(start_paused = true)]
async fn an_interface_that_is_behind_slows_the_run_down() {
    let pause = Duration::from_millis(40);
    let (mut app, run) = start(often(1_000, pause));
    sleep(Duration::from_secs(600)).await;
    // The channel holds 256 commands. Three came before the rows, and one batch is on its way.
    let loaded = app.rows(run);
    assert_eq!(loaded / 500, 256 - 3 + 1, "the run waits");

    assert_eq!(
        app.until_over(run).await,
        RunEnd::Succeeded(Extent::All),
        "and goes on when somebody listens"
    );
    assert_eq!(app.rows(run), 500_000);
    assert_eq!(app.workspace.run(run).unwrap().tally.rows, 500_000);
}

#[tokio::test(start_paused = true)]
async fn a_run_can_be_cancelled_although_the_interface_is_behind() {
    let (mut app, run) = start(often(1_000, Duration::from_millis(40)));
    sleep(Duration::from_secs(600)).await;
    let loaded = app.rows(run);
    app.cancel(run);
    sleep(Duration::from_secs(1)).await;
    app.until_over(run).await;
    let tally = app.workspace.run(run).unwrap().tally;
    assert_eq!(app.rows(run) as u64, tally.rows);
    assert!(app.rows(run) <= loaded + 500, "only what was on its way");
    assert!(matches!(
        app.heard.last(),
        Some((_, Command::RunFinished { .. }))
    ));
}
