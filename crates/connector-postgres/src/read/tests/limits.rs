use std::time::Instant;

use tandem_connector_api::DatabaseCause;
use tandem_testkit::{AtLimit, Gate, Watch};
use tokio::join;
use tokio::time::timeout;

use super::*;
use crate::read::{AHEAD, PATIENCE};

const MINUTE: &str = "SELECT pg_sleep(60)";
/// Far more than the network and the server keep for us, so the server has to wait while nobody reads. Behind `FROM`,
/// the server would write all the numbers to its disk first.
const ENDLESS: &str = "SELECT generate_series(1, 1000000000) AS n, repeat('x', 1000)";

fn holding(gate: &Gate) -> Collector {
    Collector::new().at_limit([AtLimit::Hold(gate.clone())])
}

#[tokio::test]
async fn run_1_25_000_rows_arrive_in_three_steps() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let text = "SELECT n FROM generate_series(1, 25000) AS n";
        let (end, rows) = run(&session, text).await;
        assert_eq!(end, Ok(Extent::All));
        assert_eq!(rows.rows(), 25_000);
        let asked: Vec<u64> = rows.asked().iter().map(|(rows, _)| *rows).collect();
        assert_eq!(asked, [10_000, 20_000]);
        // A server without limits leaves us the whole minute.
        assert!(rows.asked().iter().all(|(_, left)| *left == PATIENCE));
    })
    .await;
}

#[tokio::test]
async fn run_2_a_cancel_ends_the_statement_on_the_server_within_a_second() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        for text in [MINUTE, ENDLESS] {
            let everything = Collector::new();
            let cancelled = async {
                until_open_on_the_server(&db, "1").await;
                sleep(Duration::from_millis(50)).await;
                let start = Instant::now();
                session.cancel().await;
                until_open_on_the_server(&db, "0").await;
                start.elapsed()
            };
            let ((end, _), took) = join!(
                run_into(&session, text, RunLimits::MOST_ROWS, everything),
                cancelled
            );
            assert!(took < Duration::from_secs(1), "{text} took {took:?}");
            let error = database_error(end);
            assert_eq!(
                (error.code.as_str(), error.cause, error.ran),
                ("57014", Some(DatabaseCause::Cancelled), true)
            );
            still_works(&session, text).await;
        }
    })
    .await;
}

/// It has to open a second connection, which the difficult server only accepts with TLS. Whenever it comes, also before
/// the statement and after it, the next one is safe.
#[tokio::test]
async fn a_cancel_at_any_time_hits_only_what_runs() {
    let server = DifficultServer::take().await;
    let session = session(&server.login()).await;
    for wait in 0..60 {
        let cancel = async {
            sleep(Duration::from_micros(wait * 250)).await;
            session.cancel().await;
        };
        let text = "SELECT pg_sleep(0.01), 'it ended'";
        let ((end, rows), ()) = join!(run(&session, text), cancel);
        if end == Ok(Extent::All) {
            assert_eq!(rows.rows(), 1);
        } else {
            let error = database_error(end);
            let cancelled = ("57014", Some(DatabaseCause::Cancelled));
            assert_eq!((error.code.as_str(), error.cause), cancelled);
        }
        still_works(&session, "a cancel").await;
    }
}

/// The runtime stops waiting for a cancel as soon as the run ends.
#[tokio::test]
async fn a_cancel_that_nobody_waits_for_does_not_hit_the_next_one() {
    let server = DifficultServer::take().await;
    let session = session(&server.login()).await;
    for wait in 0..100 {
        let short = timeout(Duration::from_micros(wait * 100), session.cancel());
        let _ = join!(run(&session, "SELECT pg_sleep(0.002)"), short);
        still_works(&session, "a cancel").await;
    }
}

#[tokio::test]
async fn a_cancel_before_the_statement_was_sent_keeps_it_from_running() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    // Both start together, and the run has to ask the server first.
    let ((end, rows), ()) = join!(run(&session, MINUTE), session.cancel());
    let error = database_error(end);
    assert_eq!(
        (error.code.as_str(), error.cause, error.ran),
        ("57014", Some(DatabaseCause::Cancelled), false)
    );
    assert_eq!(rows.columns(), None);
    still_works(&session, "a cancel").await;
}

/// The server says it in `pg_stat_activity`. With the real minute, this was tried by hand.
#[tokio::test]
async fn nothing_stays_open_when_nobody_wants_more() {
    on_each_version(async |db| {
        let mut session = session(&db.login()).await;
        session.patience = Duration::from_secs(1);
        let gate = Gate::new();
        let start = Instant::now();
        let ((end, rows), ()) = join!(run_into(&session, ENDLESS, 100, holding(&gate)), async {
            gate.reached().await;
            assert_eq!(open_on_the_server(&db).await, "1");
        });
        assert_eq!(end, Ok(Extent::Limit));
        assert_eq!(rows.rows(), 100);
        assert_eq!(rows.asked()[0], (100, session.patience));
        let took = start.elapsed();
        assert!(took >= session.patience && took < Duration::from_secs(3));
        assert_eq!(open_on_the_server(&db).await, "0");
        still_works(&session, ENDLESS).await;
    })
    .await;
}

#[tokio::test]
async fn a_full_memory_ends_the_statement_on_the_server_too() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let start = Instant::now();
        let small = Collector::new().with_room_for(1);
        let (end, rows) = run_into(&session, ENDLESS, RunLimits::MOST_ROWS, small).await;
        assert_eq!((end, rows.batches().len()), (Ok(Extent::Memory), 1));
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(open_on_the_server(&db).await, "0");
        still_works(&session, ENDLESS).await;
    })
    .await;
}

/// The cap of the memory counts whole batches. Many empty cells take room too.
#[tokio::test]
async fn no_batch_is_larger_than_4_mb() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let empty = vec!["NULL"; 1_600].join(", ");
    for text in [
        ENDLESS.to_owned(),
        format!("SELECT {empty} FROM generate_series(1, 10000)"),
        "SELECT repeat('x', 900000) FROM generate_series(1, 20)".into(),
    ] {
        let stop = Collector::new().at_limit([AtLimit::Stop]);
        let (_, rows) = run_into(&session, &text, 10_000, stop).await;
        let sizes = rows
            .batches()
            .iter()
            .map(|batch| batch.get_array_memory_size());
        let most = sizes.max().unwrap();
        assert!(most < 4 << 20, "{most} bytes");
    }
}

/// What fits into the buffers on the way needs no patience: the server has finished before anybody asks for more.
#[tokio::test]
async fn a_small_result_leaves_nothing_open_while_it_waits() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let gate = Gate::new();
        let text = "SELECT n FROM generate_series(1, 11) AS n";
        let ((end, rows), ()) = join!(run_into(&session, text, 10, holding(&gate)), async {
            gate.reached().await;
            until_open_on_the_server(&db, "0").await;
            gate.open();
        });
        assert_eq!((end, rows.rows()), (Ok(Extent::All), 11));
    })
    .await;
}

#[tokio::test]
async fn a_cancel_ends_the_pause_and_the_rows_stay() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let gate = Gate::new();
    let ended = async {
        join!(run_into(&session, ENDLESS, 100, holding(&gate)), async {
            gate.reached().await;
            session.cancel().await;
        })
    };
    let ((end, rows), ()) = timeout(Duration::from_secs(2), ended).await.unwrap();
    assert_eq!((end, rows.rows()), (Ok(Extent::Limit), 100));
    assert_eq!(open_on_the_server(&db).await, "0");
    still_works(&session, ENDLESS).await;
}

/// Otherwise the server would end the statement, and with its second limit the whole session.
#[tokio::test]
async fn a_shorter_limit_of_the_server_shortens_the_pause() {
    on_each_version(async |db| {
        let mut settings = vec!["statement_timeout"];
        if db.version() >= 17 {
            settings.push("transaction_timeout");
        }
        for setting in settings {
            let (name, _) = setting.split_once('_').unwrap();
            let login = role_with(&db, name, &format!("{setting} = '2s'")).await;
            ends_before_the_server(&login, Duration::from_secs(2), setting).await;
        }
    })
    .await;
}

async fn ends_before_the_server(login: &Login, limit: Duration, setting: &str) {
    let session = session(login).await;
    let (gate, start) = (Gate::new(), Instant::now());
    let asked = async {
        let reached = timeout(PATIENCE, gate.reached()).await;
        reached.expect("there was no time for a pause");
        (start.elapsed(), Instant::now(), Watch::start())
    };
    let run = run_into(&session, ENDLESS, 100, holding(&gate));
    let ((end, rows), (before, clock, watch)) = join!(run, asked);
    let (pause, pause_on_the_clock) = (watch.elapsed(), clock.elapsed());
    let ((_, left), ours) = (rows.asked()[0], limit - AHEAD);
    // However slowly the first rows came. The server ends it only after that and `AHEAD`.
    assert!(left <= ours && left + before >= ours, "{setting}: {left:?}");
    assert!(pause < left + AHEAD, "{setting}: {pause:?} for {left:?}");
    if pause_on_the_clock < left + AHEAD {
        assert_eq!(end, Ok(Extent::Limit), "{setting}");
        still_works(&session, setting).await;
    } else {
        // We were in time, but for the wait for a core. So the server has ended it, and that is right.
        println!("{setting}: this machine was busy for {pause_on_the_clock:?}");
    }
}

/// It counts from the start of the statement, so the second pause is shorter than the first one.
#[tokio::test]
async fn all_pauses_share_the_time_of_the_statement() {
    let db = Database::on(18).await;
    let login = role_with(&db, "impatient", "statement_timeout = '3s'").await;
    let session = session(&login).await;
    let (first, second) = (Gate::new(), Gate::new());
    let sink =
        Collector::new().at_limit([AtLimit::Hold(first.clone()), AtLimit::Hold(second.clone())]);
    let ((end, rows), ()) = join!(run_into(&session, ENDLESS, 100, sink), async {
        first.reached().await;
        sleep(Duration::from_secs(1)).await;
        first.open();
    });
    assert_eq!(end, Ok(Extent::Limit));
    let left: Vec<Duration> = rows.asked().iter().map(|(_, left)| *left).collect();
    assert_eq!(left.len(), 2);
    assert!(left[0] >= left[1] + Duration::from_secs(1), "{left:?}");
}

#[tokio::test]
async fn too_little_time_for_a_pause_is_no_error() {
    let db = Database::on(18).await;
    let login = role_with(&db, "hasty", "statement_timeout = '400ms'").await;
    let session = session(&login).await;
    let (end, rows) = run_into(&session, ENDLESS, 100, Collector::new()).await;
    assert_eq!((end, rows.rows()), (Ok(Extent::Limit), 100));
    assert_eq!(rows.asked(), []);
    still_works(&session, ENDLESS).await;
}

/// The end of the transaction is sent along, so the server never waits for us inside of one.
#[tokio::test]
async fn a_limit_for_idle_transactions_does_not_touch_a_pause() {
    on_each_version(async |db| {
        let setting = "idle_in_transaction_session_timeout = '300ms'";
        let login = role_with(&db, "strict", setting).await;
        let session = session(&login).await;
        for rows in [11, 100_000] {
            let gate = Gate::new();
            let text = format!("SELECT generate_series(1, {rows}), repeat('x', 1000)");
            let sink = Collector::new().at_limit([AtLimit::Hold(gate.clone()), AtLimit::GoOn]);
            let ((end, got), ()) = join!(run_into(&session, &text, rows - 1, sink), async {
                gate.reached().await;
                sleep(Duration::from_secs(1)).await;
                gate.open();
            });
            assert_eq!((end, got.rows()), (Ok(Extent::All), rows));
        }
        still_works(&session, setting).await;
    })
    .await;
}

#[tokio::test]
async fn a_server_that_ends_idle_sessions_takes_no_rows_with_it() {
    on_each_version(async |db| {
        let login = role_with(&db, "brief", "idle_session_timeout = '300ms'").await;
        let session = session(&login).await;
        let gate = Gate::new();
        let text = "SELECT n FROM generate_series(1, 11) AS n";
        let ((end, rows), ()) = join!(run_into(&session, text, 10, holding(&gate)), async {
            gate.reached().await;
            sleep(Duration::from_secs(1)).await;
            gate.open();
        });
        assert_eq!((end, rows.rows()), (Ok(Extent::All), 11));
        // The app then opens a new session.
        assert_eq!(
            run(&session, "SELECT 1").await.0,
            Err(RunError::ConnectionLost)
        );
    })
    .await;
}

#[tokio::test]
async fn first_rows_do_not_wait_for_later_ones() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let gate = Gate::new();
    // The server sends what it has as soon as 8 KB are together, and then sleeps.
    let text = "SELECT repeat('x', 1000), CASE WHEN n = 21 THEN pg_sleep(3)::text END
                FROM generate_series(1, 21) AS n";
    let start = Instant::now();
    let (_, ()) = join!(run_into(&session, text, 5, holding(&gate)), async {
        gate.reached().await;
        assert!(start.elapsed() < Duration::from_secs(1));
        session.cancel().await;
    });
}

#[tokio::test]
async fn the_limit_of_the_server_is_told_from_a_cancel() {
    on_each_version(async |db| {
        let login = role_with(&db, "hasty", "statement_timeout = '300ms'").await;
        let session = session(&login).await;
        let error = error(&session, MINUTE).await;
        assert_eq!(error.code, "57014");
        let after = Some(Duration::from_millis(300));
        assert_eq!(error.cause, Some(DatabaseCause::TimeLimit { after }));
        still_works(&session, MINUTE).await;
    })
    .await;
}
