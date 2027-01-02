use std::time::Duration;

use tandem_core::{CancelReason, Command, RunEnd, RunLimits, RunState, RunTarget};
use tandem_testkit::{FakeConnector, Script, connect_error, database_error, script};
use tokio::time::{sleep, timeout};

use crate::support::{App, FakeStore, Mood, config};

const CLOSED: RunEnd = RunEnd::Cancelled(CancelReason::TabClosed);

/// Everything that a statement can do here, and a few ways to connect.
fn scripts() -> Vec<(&'static str, Script, Script)> {
    let second = Duration::from_secs(1);
    let error = || database_error("22012", "division by zero");
    let refused = || connect_error(tandem_core::ConnectCause::WrongPassword);
    vec![
        ("fast", script(), script().rows(3)),
        ("slow", script(), script().rows(3).wait(second).rows(3)),
        ("long", script(), script().rows(25_000)),
        ("fails", script(), script().rows(3).fail(error())),
        ("panics", script(), script().rows(3).panic()),
        ("hangs", script(), script().rows(3).hang()),
        ("is deaf", script(), script().deaf().wait(20 * second)),
        ("is lost", script(), script().wait(second).lose_connection()),
        ("is too large", script(), script().rows(5_000)),
        ("connects late", script().wait(second), script().rows(3)),
        ("never connects", script().hang(), script()),
        ("is refused", script().fail(refused()), script()),
        ("panics at first", script().panic(), script()),
    ]
}

#[derive(Clone, Copy, Debug)]
enum Then {
    Nothing,
    Cancel,
    CancelTwice,
    LoseConnections,
    LoadMore,
    /// Ends a pause, and is refused otherwise.
    RunAgain,
    Close,
    Drop,
}

/// The promise that the workspace relies on: a tab stays blocked until it hears that its run is over.
#[tokio::test(start_paused = true)]
async fn every_run_ends_exactly_once_whatever_happens() {
    use Then::*;
    let moments = [0, 1, 40, 1_001, 30_000].map(Duration::from_millis);
    for (name, connecting, statement) in scripts() {
        for then in [
            Nothing,
            Cancel,
            CancelTwice,
            LoseConnections,
            LoadMore,
            RunAgain,
            Close,
            Drop,
        ] {
            for moment in moments {
                let case = format!("{name}, then {then:?} after {moment:?}");
                let fake = FakeConnector::new();
                fake.on_connect(connecting.clone());
                fake.on("SELECT 1", statement.clone());
                let mut app = App::new(&fake);
                if name == "is too large" {
                    app.runtime().keep_results_within(20_000);
                }
                let tab = app.tab("SELECT 1");
                let mut runs = vec![app.run(tab)];
                listen_for(&mut app, moment).await;
                act(&mut app, &fake, then, &mut runs).await;
                // Nobody waits for ever, so what hangs is cancelled in the end.
                listen_for(&mut app, Duration::from_secs(100)).await;
                for run in &runs {
                    if app.end(*run).is_none() && app.runtime.is_some() {
                        app.cancel(*run);
                    }
                }
                listen_for(&mut app, Duration::from_secs(100)).await;
                for run in runs {
                    assert!(app.end(run).is_some(), "{case}: not over");
                    assert_eq!(app.times_finished(run), 1, "{case}: {:#?}", app.heard);
                }
            }
        }
    }
}

async fn act(app: &mut App, fake: &FakeConnector, then: Then, runs: &mut Vec<tandem_core::RunId>) {
    let run = runs[0];
    let over = app.end(run).is_some();
    match then {
        Then::Cancel if !over => app.cancel(run),
        Then::CancelTwice if !over => {
            app.cancel(run);
            app.cancel(run);
        }
        Then::LoseConnections => fake.lose_connections(),
        Then::LoadMore => {
            let more = app
                .ids
                .envelope(tandem_core::Actor::Human, Command::LoadMore { run });
            if let Ok(applied) = app.workspace.apply(more, &tandem_policy::Gate) {
                app.runtime.as_mut().unwrap().carry_out(applied.effects);
            }
        }
        Then::RunAgain => {
            let waits = matches!(
                app.workspace.run(run).unwrap().state,
                RunState::Paused { .. } | RunState::Finished(_)
            );
            if waits {
                let tab = app.workspace.tabs()[0].id;
                runs.push(app.run(tab));
            }
        }
        Then::Close => app.runtime().closer().close().await,
        Then::Drop => drop(app.runtime.take()),
        _ => {}
    }
}

async fn listen_for(app: &mut App, time: Duration) {
    let _ = timeout(time, async { while app.hear().await.is_some() {} }).await;
}

#[tokio::test(start_paused = true)]
async fn closing_ends_the_runs_on_the_server_too() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().wait(Duration::from_secs(60)));
    let mut app = App::new(&fake);
    let (one, other) = (app.tab("SELECT 1"), app.tab("SELECT 1"));
    let runs = [app.run(one), app.run(other)];
    for run in runs {
        app.until_state(run, RunState::Running).await;
    }
    let close = app.runtime().closer().close();
    for run in runs {
        assert_eq!(app.until_over(run).await, CLOSED);
    }
    assert_eq!(app.hear().await, None, "nothing comes after that");
    close.await;
    assert_eq!((fake.cancels(), fake.open_sessions()), (2, 0));
}

#[tokio::test(start_paused = true)]
async fn dropping_the_runtime_closes_it() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(20_000));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.until_paused(run, 10_000).await;
    app.runtime = None;
    assert_eq!(app.until_over(run).await, CLOSED);
    assert_eq!(app.hear().await, None);
    assert_eq!(fake.open_sessions(), 0);
}

#[tokio::test(start_paused = true)]
async fn what_was_asked_for_before_closing_is_still_saved() {
    let store = std::sync::Arc::new(FakeStore::default());
    *store.disk.lock().unwrap() = Mood::Works;
    let fake = FakeConnector::new();
    let mut app = App::with(std::sync::Arc::new(fake), store.clone());
    app.press(Command::AddSource {
        name: "new".into(),
        environment: tandem_core::Environment::Local,
        config: config(),
        password: Some(tandem_core::Secret::new("x")),
        group: None,
    });
    app.runtime().closer().close().await;
    assert_eq!(store.sources.lock().unwrap().len(), 1);
    assert_eq!(store.passwords.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_interface_that_is_gone_holds_up_nothing() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1_000_000));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    app.run_this(tab, RunTarget::All, RunLimits::rows(RunLimits::MOST_ROWS));
    sleep(Duration::from_millis(1)).await;
    let App {
        runtime, answers, ..
    } = app;
    drop(answers);
    let closer = runtime.as_ref().unwrap().closer();
    drop(runtime);
    closer.close().await;
    assert_eq!(fake.open_sessions(), 0);
}
