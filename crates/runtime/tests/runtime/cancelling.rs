use std::sync::Arc;
use std::time::Duration;

use tandem_connector_api::{Capabilities, Connector};
use tandem_core::{
    CancelReason, Command, DatabaseCause, DatabaseError, Extent, RunEnd, RunState, RunTarget, Tally,
};
use tandem_testkit::{FakeConnector, Gate, Script, database_error, script};
use tokio::sync::Semaphore;
use tokio::time::{Instant, sleep};

use crate::odd::{Odd, Way};
use crate::support::{App, FakeStore, limits};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const CANCELLED: RunEnd = RunEnd::Cancelled(CancelReason::ByHuman);

fn fake(script_: Script) -> FakeConnector {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script_);
    fake.on("SELECT 2", script().rows(1));
    fake
}

/// Both statements are in one tab, so they use one session.
fn second(app: &mut App) -> tandem_core::RunId {
    let tab = app.workspace.tabs()[0].id;
    app.run_this(tab, RunTarget::AtCursor(12), limits())
}

fn first(app: &mut App) -> tandem_core::RunId {
    let tab = app.tab("SELECT 1; SELECT 2");
    app.run_this(tab, RunTarget::AtCursor(0), limits())
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_run_is_over_when_the_server_says_so() {
    let fake = fake(script().rows(3).wait(Duration::from_secs(60)));
    let mut app = App::new(&fake);
    let run = first(&mut app);
    app.until_state(run, RunState::Streaming).await;
    let start = Instant::now();
    app.cancel(run);
    assert_eq!(app.until_over(run).await, CANCELLED);
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(app.rows(run), 3, "they had arrived, so they stay");

    let next = second(&mut app);
    assert_eq!(app.until_over(next).await, ALL);
    assert_eq!(fake.connections(), 1, "the session is still good");
}

#[tokio::test(start_paused = true)]
async fn a_run_that_waits_for_its_connection_is_cancelled_at_once() {
    let fake = fake(script().rows(1));
    let gate = Gate::new();
    fake.on_connect(script().hold(&gate));
    let mut app = App::new(&fake);
    let run = first(&mut app);
    gate.reached().await;
    let start = Instant::now();
    app.cancel(run);
    assert_eq!(app.until_over(run).await, CANCELLED);
    assert_eq!(start.elapsed(), Duration::ZERO);
    assert_eq!(app.workspace.run(run).unwrap().tally, Tally::default());
    assert_eq!(fake.statements().len(), 0);

    fake.on_connect(script());
    let next = second(&mut app);
    assert_eq!(app.until_over(next).await, ALL);
}

#[tokio::test(start_paused = true)]
async fn a_cancel_in_the_same_moment_sends_nothing() {
    let fake = fake(script().rows(1));
    let mut app = App::new(&fake);
    let run = first(&mut app);
    app.cancel(run);
    assert_eq!(app.until_over(run).await, CANCELLED);
    assert_eq!(fake.statements().len(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_never_answers_loses_its_session() {
    let fake = fake(script().rows(3).hang());
    let mut app = App::new(&fake);
    let run = first(&mut app);
    app.until_state(run, RunState::Streaming).await;
    let start = Instant::now();
    app.cancel(run);
    let end = app.until_over(run).await;
    let abandoned = RunEnd::Abandoned(Some(CancelReason::ByHuman));
    assert_eq!(end, abandoned, "nobody knows whether it has stopped");
    let patience = fake.capabilities().cancel.unwrap();
    assert_eq!(start.elapsed().as_secs(), patience.as_secs());
    assert!(fake.cancels() > 1, "one that comes too early does nothing");
    assert_eq!(app.rows(run), 3);

    let next = second(&mut app);
    assert_eq!(app.until_over(next).await, ALL);
    assert_eq!((fake.connections(), fake.open_sessions()), (2, 1));
}

/// A request to Google is a program that has to start, and then travels. PostgreSQL needs a moment.
#[tokio::test(start_paused = true)]
async fn a_connector_says_how_long_its_cancel_may_take() {
    const LONG: Duration = Duration::from_secs(30);
    let slow = script().rows(3).deaf().wait(Duration::from_secs(20));
    let cancelled = DatabaseError {
        cause: Some(DatabaseCause::Cancelled),
        ..database_error("stopped", "Job execution was cancelled")
    };
    let abandoned = RunEnd::Abandoned(Some(CancelReason::ByHuman));
    for (cancel, answer, end, after) in [
        (Some(LONG), slow.clone().fail(cancelled), CANCELLED, 20),
        (Some(LONG), slow.hang(), abandoned.clone(), 30),
        (None, script().rows(3).hang(), abandoned, 5),
    ] {
        let fake = fake(answer);
        fake.set_capabilities(Capabilities {
            cancel,
            ..fake.capabilities()
        });
        let mut app = App::new(&fake);
        let run = first(&mut app);
        app.until_state(run, RunState::Streaming).await;
        let start = Instant::now();
        app.cancel(run);
        assert_eq!(app.until_over(run).await, end, "{cancel:?}");
        assert_eq!(start.elapsed().as_secs(), after, "{cancel:?}");
        assert_eq!(app.rows(run), 3);
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_that_comes_too_late_changes_nothing() {
    let fake = fake(script().rows(1).deaf().wait(Duration::from_secs(3)).rows(1));
    let mut app = App::new(&fake);
    let run = first(&mut app);
    app.until_state(run, RunState::Streaming).await;
    app.cancel(run);
    assert_eq!(app.until_over(run).await, ALL);
    assert_eq!(app.rows(run), 2);
}

#[tokio::test(start_paused = true)]
async fn an_error_that_came_before_the_cancel_is_told() {
    // The server uses one code for its own time limit and for a cancel.
    let too_slow = DatabaseError {
        cause: Some(DatabaseCause::TimeLimit { after: None }),
        ..database_error("57014", "canceling statement due to statement timeout")
    };
    // So does an administrator who ends the statement, and a connector names no cause then.
    let by_somebody_else = database_error("57014", "canceling statement due to user request");
    let by_zero = database_error("22012", "division by zero");
    for error in [by_zero, too_slow, by_somebody_else] {
        let late = script().deaf().wait(Duration::from_secs(1));
        let fake = fake(late.fail(error.clone()));
        let mut app = App::new(&fake);
        let run = first(&mut app);
        app.until_state(run, RunState::Running).await;
        app.cancel(run);
        let end = app.until_over(run).await;
        assert_eq!(end, RunEnd::Failed(error.into()));
    }
}

#[tokio::test(start_paused = true)]
async fn a_run_that_waits_at_its_limit_can_be_cancelled() {
    for more in [script().rows(20_000), script().rows(10_001).deaf().hang()] {
        let fake = fake(more);
        let mut app = App::new(&fake);
        let run = first(&mut app);
        app.until_paused(run, 10_000).await;
        app.cancel(run);
        assert_eq!(app.until_over(run).await, CANCELLED);
        assert_eq!(app.rows(run), 10_000);
        assert_eq!(fake.open_sessions(), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn a_run_that_goes_on_after_its_limit_can_be_cancelled() {
    let fake = fake(script().rows(10_001).wait(Duration::from_secs(60)));
    let mut app = App::new(&fake);
    let run = first(&mut app);
    app.until_paused(run, 10_000).await;
    app.press(Command::LoadMore { run });
    app.until(|app| app.workspace.run(run).unwrap().tally.rows == 10_001)
        .await;
    app.cancel(run);
    assert_eq!(app.until_over(run).await, CANCELLED);
}

#[tokio::test(start_paused = true)]
async fn the_next_statement_waits_for_a_cancel_that_is_still_on_its_way() {
    let fake = fake(script().wait(Duration::from_secs(60)));
    let way = Arc::new(Semaphore::new(0));
    let odd = Odd::new(&fake, Way::CancelsLate(way.clone()));
    let mut app = App::with(Arc::new(odd), Arc::default());
    let run = first(&mut app);
    app.until_state(run, RunState::Running).await;
    app.cancel(run);
    assert_eq!(
        app.until_over(run).await,
        CANCELLED,
        "nobody waits for that"
    );

    let next = second(&mut app);
    sleep(Duration::from_secs(2)).await;
    assert_eq!(
        fake.statements().len(),
        1,
        "it could be hit by the old cancel"
    );
    way.add_permits(1);
    assert_eq!(app.until_over(next).await, ALL);
    assert_eq!(fake.connections(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_cancel_that_never_arrives_costs_the_session() {
    for way in [Way::HangsInCancel, Way::PanicsInCancel] {
        let fake = fake(script().wait(Duration::from_secs(2)).rows(1));
        let odd = Odd::new(&fake, way);
        let mut app = App::with(Arc::new(odd), Arc::new(FakeStore::default()));
        let run = first(&mut app);
        app.until_state(run, RunState::Running).await;
        app.cancel(run);
        assert_eq!(app.until_over(run).await, ALL, "the run ended by itself");
        let next = second(&mut app);
        assert_eq!(app.until_over(next).await, ALL);
    }
}
