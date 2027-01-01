use std::sync::Arc;

use tandem_core::{CancelReason, Extent, RunEnd, RunError, RunLimits, RunState, RunTarget};
use tandem_runtime::Workers;
use tandem_testkit::{FakeConnector, Gate, script};

use crate::odd::{Odd, Way};
use crate::support::{App, FakeStore, Lock};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const BROKEN: RunEnd = RunEnd::Failed(RunError::Broken);

#[tokio::test(start_paused = true)]
async fn a_panic_ends_only_its_own_run() {
    let (fake, gate) = (FakeConnector::new(), Gate::new());
    fake.on("SELECT 1", script().rows(3).panic());
    fake.on("SELECT 2", script().rows(1).hold(&gate).rows(1));
    let mut app = App::new(&fake);
    let (bad, good) = (app.tab("SELECT 1; SELECT 2"), app.tab("SELECT 2"));
    let other = app.run(good);
    gate.reached().await;
    let run = app.run_this(bad, RunTarget::AtCursor(0), RunLimits::default());
    assert_eq!(app.until_over(run).await, BROKEN);
    assert_eq!(app.rows(run), 3);
    gate.open();
    assert_eq!(app.until_over(other).await, ALL);

    let next = app.run_this(bad, RunTarget::AtCursor(12), RunLimits::default());
    assert_eq!(app.until_over(next).await, ALL);
    assert_eq!(
        fake.connections(),
        3,
        "nobody knows what the old one was doing"
    );
}

#[tokio::test(start_paused = true)]
async fn a_connector_that_keeps_no_promise_harms_nobody_else() {
    for way in [
        Way::PanicsInSplit,
        Way::SplitsOutsideOfTheText,
        Way::SendsRowsWithoutColumns,
        Way::SendsColumnsTwice,
        Way::SendsTooFewColumns,
        Way::SendsAnUnknownType,
        Way::SaysThatItIsBroken,
    ] {
        let odd = Odd::new(&FakeConnector::new(), way);
        let mut app = App::with(Arc::new(odd), Arc::default());
        let tab = app.tab("SELECT 1");
        for _ in 0..2 {
            let run = app.run(tab);
            assert_eq!(app.until_over(run).await, BROKEN);
            if let Some(rows) = app.runtime().results().rows(run) {
                assert!(rows.is_empty(), "what cannot be shown is not taken");
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_session_that_panics_when_it_closes_is_only_closed() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().lose_connection());
    let odd = Odd::new(&fake, Way::PanicsWhenDropped);
    let mut app = App::with(Arc::new(odd), Arc::default());
    let tab = app.tab("SELECT 1");
    for _ in 0..2 {
        let run = app.run(tab);
        let end = app.until_over(run).await;
        assert_eq!(end, RunEnd::Failed(RunError::ConnectionLost));
    }
}

/// With real threads, because the connector keeps one for itself. Nothing here depends on how fast they are.
#[test]
fn a_connector_that_keeps_its_thread_holds_up_nobody_else() {
    let workers = Workers::start().unwrap();
    for connecting in [true, false] {
        let lock = Arc::new(Lock::default());
        let way = match connecting {
            true => Way::BlocksWhileConnecting(lock.clone()),
            false => Way::BlocksWhileRunning(lock.clone()),
        };
        let fake = FakeConnector::new();
        let odd = Arc::new(Odd::new(&fake, way));
        let mut app = App::on(workers.handle(), odd, Arc::new(FakeStore::default()));
        let tab = app.tab("SELECT 1");
        let run = app.run(tab);
        lock.wait_until_reached();
        let listener = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        listener.block_on(async {
            if connecting {
                app.cancel(run);
                let end = app.until_over(run).await;
                assert_eq!(end, RunEnd::Cancelled(CancelReason::ByHuman));
            } else {
                app.until_state(run, RunState::Running).await;
                let rows = app.runtime().results().rows(run).unwrap();
                assert_eq!(rows.columns().len(), 1);
                let found = app
                    .runtime()
                    .statements(&crate::support::config(), &"SELECT 1".into());
                assert_eq!(found.await.len(), 1);
            }
        });
        lock.open();
    }
}
