//! What is written at [`Connector`], [`Session`], [`RowSink`](tandem_connector_api::RowSink) and [`Language`], as checks
//! that every connector has to pass: the real ones, and [`FakeConnector`](crate::FakeConnector), so that what is tested
//! with the fake one also holds for the others.
//!
//! What only the server knows, such as whether a cancelled statement is really gone there, is not checked here.

mod catalog;

use std::future::{Future, poll_fn};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;
use std::time::Duration;

use tandem_connector_api::{
    Connector, DatabaseCause, DatabaseError, Extent, Findings, Language, LineState, RunError,
    RunLimits, RunSummary, Session, Statement,
};
use tandem_core::Rope;
use tokio::time::{Instant, sleep, timeout};

use crate::{AtLimit, Collector, Gate, Login};

pub use catalog::{GivenCatalog, check_catalog};

/// What the checks have to know about one kind of server. They only read. For PostgreSQL:
///
/// | | |
/// | --- | --- |
/// | `impatient` | a role with `statement_timeout = '2s'` |
/// | `count` | `SELECT n FROM generate_series(1, {rows}) AS n` |
/// | `count_and_fail` | `SELECT n, 1 / ({rows} + 1 - n) FROM generate_series(1, {rows} + 1) AS n` |
/// | `wrong` | `SELECT nothing FROM nowhere` |
/// | `slow` | `SELECT pg_sleep(60)` |
pub struct Given {
    pub login: Login,
    /// A login with which a paused read may wait for a few seconds only. The checks sit this time out.
    pub impatient: Login,
    /// A login that the server refuses.
    pub refused: Login,
    /// A statement with exactly this many rows, whose first column counts from 1.
    pub count: fn(u64) -> String,
    /// The same, but after this many rows comes an error instead of the next one.
    pub count_and_fail: fn(u64) -> String,
    /// A statement that the server does not accept.
    pub wrong: String,
    /// A statement that runs for a minute or longer.
    pub slow: String,
}

/// For what has to end by itself, and then takes no time worth speaking of.
const SOON: Duration = Duration::from_secs(5);

/// Runs all checks, one after the other, and panics at the first rule that does not hold. Needs tokio with its clock.
pub async fn check(connector: &dyn Connector, given: &Given) {
    let connect = || async {
        let login = &given.login;
        connector
            .connect(&login.config, login.password.as_ref())
            .await
            .expect("the login of the contract test must work")
    };
    let count = given.count;

    rule("the columns come even if no row does", async {
        let session = connect().await;
        let rows = expect_end(&*session, &count(0), 10, Collector::new(), Extent::All).await;
        assert!(rows.columns().is_some(), "no columns");
        assert_eq!(rows.rows(), 0);
        still_works(&*session, given).await;
    })
    .await;

    rule("all rows arrive, in the order of the server", async {
        let session = connect().await;
        let rows = expect_end(
            &*session,
            &count(1_234),
            10_000,
            Collector::new(),
            Extent::All,
        )
        .await;
        assert_counted(&rows, 1_234);
        assert_eq!(rows.asked(), []);
    })
    .await;

    rule("nobody is asked at the limit if no row is left", async {
        let session = connect().await;
        let rows = expect_end(&*session, &count(10), 10, Collector::new(), Extent::All).await;
        assert_counted(&rows, 10);
        assert_eq!(rows.asked().len(), 0, "questions");
    })
    .await;

    rule("`GoOn` at the limit means one page more", async {
        let session = connect().await;
        let rows = expect_end(&*session, &count(25), 10, Collector::new(), Extent::All).await;
        assert_counted(&rows, 25);
        let asked_after =
            |rows: &Collector| -> Vec<u64> { rows.asked().iter().map(|(rows, _)| *rows).collect() };
        assert_eq!(asked_after(&rows), [10, 20]);

        let larger_at_first = RunLimits::rows(10).with_another_page(20);
        let mut rows = Collector::new();
        let statement = Statement {
            text: count(45).into(),
        };
        let end = session.run(&statement, larger_at_first, &mut rows).await;
        assert_eq!(
            end,
            Ok(RunSummary {
                extent: Extent::All
            })
        );
        assert_counted(&rows, 45);
        assert_eq!(asked_after(&rows), [30, 40]);
    })
    .await;

    rule("`Stop` at the limit ends the run there", async {
        let session = connect().await;
        let stop = Collector::new().at_limit([AtLimit::Stop]);
        let rows = expect_end(&*session, &count(11), 10, stop, Extent::Limit).await;
        assert_counted(&rows, 10);
        still_works(&*session, given).await;
    })
    .await;

    rule(
        "`Stop` for a batch ends the run because of the memory",
        async {
            let session = connect().await;
            let small = Collector::new().with_room_for(1);
            let rows = expect_end(&*session, &count(25_000), 100_000, small, Extent::Memory).await;
            assert_eq!(rows.batches().len(), 1);
            still_works(&*session, given).await;
        },
    )
    .await;

    rule("a read that nobody continues ends by itself", async {
        let login = &given.impatient;
        let session = connector
            .connect(&login.config, login.password.as_ref())
            .await
            .expect("the impatient login of the contract test must work");
        let silent = Collector::new().at_limit([AtLimit::Hold(Gate::new())]);
        let start = Instant::now();
        let rows = expect_end(&*session, &count(11), 10, silent, Extent::Limit).await;
        assert_counted(&rows, 10);
        let (_, left) = rows.asked()[0];
        assert!(
            start.elapsed() < left + SOON,
            "it said {left:?} and took {:?}",
            start.elapsed()
        );
        still_works(&*session, given).await;
    })
    .await;

    rule("a statement the server refuses is its error", async {
        let session = connect().await;
        let (end, rows) = run(&*session, &given.wrong, 10, Collector::new()).await;
        let error = expect_database_error(end);
        assert!(!error.code.is_empty(), "an error without a code");
        assert_ne!(
            error.cause,
            Some(DatabaseCause::Cancelled),
            "nobody cancelled it"
        );
        if let Some(position) = error.position {
            assert!(
                given.wrong.is_char_boundary(position),
                "position {position} is not in the statement"
            );
        }
        assert_eq!(rows.rows(), 0);
        still_works(&*session, given).await;
    })
    .await;

    rule("rows that came before an error stay", async {
        let session = connect().await;
        let statement = (given.count_and_fail)(1_234);
        let (end, rows) = run(&*session, &statement, 10_000, Collector::new()).await;
        expect_database_error(end);
        assert_counted(&rows, 1_234);
        still_works(&*session, given).await;
    })
    .await;

    rule("one session does not wait for another", async {
        let (held, free) = (connect().await, connect().await);
        let gate = Gate::new();
        let waiting = Collector::new().at_limit([AtLimit::Hold(gate.clone())]);
        let text = count(11);
        let (rows, ()) = tokio::join!(expect_end(&*held, &text, 10, waiting, Extent::All), async {
            gate.reached().await;
            still_works(&*free, given).await;
            gate.open();
        });
        assert_counted(&rows, 11);
    })
    .await;

    rule(
        "a refused login is an error of `connect` and of `test`",
        async {
            let login = &given.refused;
            let connected = connector.connect(&login.config, login.password.as_ref());
            let connected = connected.await.err().map(|error| error.cause);
            let tested = connector.test(&login.config, login.password.as_ref());
            let tested = tested.await.err().map(|error| error.cause);
            assert!(connected.is_some(), "it connected");
            assert_eq!(connected, tested);
        },
    )
    .await;

    rule("a test names the server", async {
        let login = &given.login;
        let report = connector
            .test(&login.config, login.password.as_ref())
            .await
            .expect("the login of the contract test must work");
        match report.found {
            Findings::Database(found) => assert!(!found.server.is_empty()),
            Findings::BigQuery(found) => assert!(
                found.datasets.is_ok() || found.queries.is_ok(),
                "a test that found nothing that works is a failed one"
            ),
        }
    })
    .await;

    if let Some(patience) = connector.capabilities().cancel {
        check_cancel(given, patience, connect).await;
    }

    rule("statements are found in any text", async {
        check_language(&*connector.language(), given);
    })
    .await;
}

/// After `patience` the runtime gives up a connection that was asked to cancel (RUN-1), so a connector must be faster.
async fn check_cancel<F: Future<Output = Arc<dyn Session>>>(
    given: &Given,
    patience: Duration,
    connect: impl Fn() -> F,
) {
    rule("a cancel ends a statement that is at work", async {
        let session = connect().await;
        expect_cancelled(cancelled(&*session, &given.slow, patience).await);
        still_works(&*session, given).await;
    })
    .await;

    rule("a cancel ends a run that waits at its limit", async {
        let session = connect().await;
        let gate = Gate::new();
        let waiting = Collector::new().at_limit([AtLimit::Hold(gate.clone())]);
        let text = (given.count)(11);
        let asked = async {
            gate.reached().await;
            session.cancel().await;
        };
        let ends_soon = async { tokio::join!(run(&*session, &text, 10, waiting), asked).0 };
        let (end, rows) = timeout(patience, ends_soon)
            .await
            .expect("the run did not end after a cancel");
        // The server may have finished before. Then it has nothing to say about the cancel, and the run stops here.
        if end
            != Ok(RunSummary {
                extent: Extent::Limit,
            })
        {
            expect_cancelled(end);
        }
        assert_counted(&rows, 10);
        still_works(&*session, given).await;
    })
    .await;

    rule("a cancel without a run does not hit the next one", async {
        let session = connect().await;
        // Often, because a connector that returns too early gets away with it most of the time.
        for _ in 0..50 {
            session.cancel().await;
            still_works(&*session, given).await;
        }
    })
    .await;
}

fn check_language(language: &dyn Language, given: &Given) {
    let statement = (given.count)(3);
    let found = language.split(&statement);
    assert_eq!(found.len(), 1, "one statement is one statement");
    assert_eq!(
        &statement[Range::from(found[0].range)],
        statement,
        "the range is the whole statement"
    );

    for empty in ["", " ", "\n\n", "\t\r\n"] {
        assert_eq!(language.split(empty), [], "{empty:?} has no statement");
    }

    let broken = "((( '";
    let texts = [
        broken.to_owned(),
        format!("  {statement}  \n\n"),
        format!("{statement};\n\n{statement};"),
        format!("{statement} -- xếp theo ngày 🗓\n"),
        "ế".into(),
        ";;".into(),
    ];
    for text in &texts {
        check_colors(language, text);
        let rope = Rope::from(text.as_str());
        let mut before = 0;
        for span in language.split(text) {
            assert!(
                span.range.fits(&rope) && span.reach.fits(&rope),
                "{text:?}: outside of it"
            );
            assert!(!span.range.is_empty(), "{text:?}: an empty statement");
            assert!(
                span.reach.touches(span.range.start()) && span.reach.touches(span.range.end()),
                "{text:?}: a statement out of its own reach"
            );
            assert!(before <= span.range.start(), "{text:?}: statements overlap");
            before = span.range.end();
            let found = &text[Range::from(span.range)];
            assert_eq!(found, found.trim(), "{text:?}: space around a statement");
            language.quick_look(found);
        }
    }
    assert!(
        !language.split(broken).is_empty(),
        "text that does not parse is a statement too"
    );
}

/// Nothing but a wrong connector can make an editor draw a color beside its word.
fn check_colors(language: &dyn Language, text: &str) {
    let (mut state, mut found) = (LineState::default(), Vec::new());
    for line in text.split_inclusive('\n') {
        let (above, rope) = (state, Rope::from(line));
        state = language.color(line, &above, &mut found);
        let mut before = 0;
        for (range, _) in &found {
            assert!(
                before <= range.start() && !range.is_empty() && range.fits(&rope),
                "{text:?}: a color out of its order, empty or outside of the line"
            );
            before = range.end();
        }
        let first = std::mem::take(&mut found);
        let again = language.color(line, &above, &mut found);
        assert!(
            again == state && std::mem::take(&mut found) == first,
            "{text:?}: another answer for the same line"
        );
    }
}

async fn run(
    session: &dyn Session,
    text: &str,
    limit: u64,
    mut rows: Collector,
) -> (Result<RunSummary, RunError>, Collector) {
    let statement = Statement { text: text.into() };
    let end = session
        .run(&statement, RunLimits::rows(limit), &mut rows)
        .await;
    (end, rows)
}

async fn expect_end(
    session: &dyn Session,
    text: &str,
    limit: u64,
    rows: Collector,
    extent: Extent,
) -> Collector {
    let (end, rows) = run(session, text, limit, rows).await;
    assert_eq!(end, Ok(RunSummary { extent }));
    rows
}

async fn still_works(session: &dyn Session, given: &Given) {
    let (end, rows) = run(session, &(given.count)(3), 10, Collector::new()).await;
    assert_eq!(
        end,
        Ok(RunSummary {
            extent: Extent::All
        }),
        "the next statement"
    );
    assert_counted(&rows, 3);
}

/// Asks again until the run ends, because a cancel that comes before the statement is at work may do nothing.
async fn cancelled(
    session: &dyn Session,
    text: &str,
    patience: Duration,
) -> Result<RunSummary, RunError> {
    let ended = AtomicBool::new(false);
    let running = async {
        let (end, _) = run(session, text, 10, Collector::new()).await;
        ended.store(true, Ordering::Relaxed);
        end
    };
    let asking = async {
        loop {
            sleep(Duration::from_millis(100)).await;
            if ended.load(Ordering::Relaxed) {
                break;
            }
            session.cancel().await;
        }
    };
    timeout(patience, async { tokio::join!(running, asking).0 })
        .await
        .expect("the run did not end after a cancel")
}

fn expect_database_error(end: Result<RunSummary, RunError>) -> Box<DatabaseError> {
    match end {
        Err(RunError::Database(error)) => error,
        other => panic!("expected what the server said, and got {other:?}"),
    }
}

fn expect_cancelled(end: Result<RunSummary, RunError>) {
    assert_eq!(
        expect_database_error(end).cause,
        Some(DatabaseCause::Cancelled),
        "nobody can tell that it ended because of the cancel"
    );
}

/// The first column says 1, 2, 3 and so on.
fn assert_counted(rows: &Collector, expected: u64) {
    assert_eq!(rows.rows(), expected, "the number of rows");
    for (row, cell) in rows.column(0).into_iter().enumerate() {
        assert_eq!(cell, Some((row + 1).to_string()), "the order of the rows");
    }
}

/// Gives a broken rule its name, and ends a check that hangs.
async fn rule(name: &str, check: impl Future<Output = ()>) {
    let mut check = pin!(timeout(Duration::from_secs(120), check));
    let end =
        poll_fn(
            |context| match catch_unwind(AssertUnwindSafe(|| check.as_mut().poll(context))) {
                Ok(Poll::Pending) => Poll::Pending,
                Ok(Poll::Ready(Ok(()))) => Poll::Ready(Ok(())),
                Ok(Poll::Ready(Err(_))) => Poll::Ready(Err("it never ended".to_owned())),
                Err(panic) => Poll::Ready(Err(message(&*panic))),
            },
        )
        .await;
    if let Err(what) = end {
        panic!("The connector breaks its contract. {name}: {what}");
    }
}

/// What `panic!` was called with.
fn message(panic: &(dyn std::any::Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| (*text).to_owned());
    text.or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic without a text".into())
}
