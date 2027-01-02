//! What a test can make the fake connector do.
#![cfg(test)]

use std::pin::pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use tandem_connector_api::{
    Answer, CatalogPart, CatalogScope, CatalogSink, ColumnKind, ConnectCause, ConnectError,
    Connector, DatabaseCause, DatabaseError, Extent, Language, PostgresConfig, Refusal, Relation,
    RunError, RunLimits, RunSummary, Schema, Secret, Session, SourceConfig, SourceDraft, Statement,
    StatementClass, StatementWish, TlsMode, statement_at,
};
use tandem_testkit::arrow::array::Int64Array;
use tandem_testkit::{
    AtLimit, Collector, FakeConnector, FakeLanguage, Gate, column, connect_error, database_error,
    records, schema_list, script, table,
};
use tokio::time::Instant;

const MINUTE: Duration = Duration::from_secs(60);

fn anywhere() -> SourceConfig {
    SourceConfig::Postgres(PostgresConfig {
        host: "db.example.com".into(),
        port: 5432,
        database: "shop".into(),
        role: "reader".into(),
        schema: None,
        tls: TlsMode::VerifyFull,
        authority: None,
        instance: None,
    })
}

async fn connect(fake: &FakeConnector) -> Result<Arc<dyn Session>, ConnectError> {
    fake.connect(&anywhere(), None).await
}

async fn run_into(session: &dyn Session, rows: &mut Collector) -> Result<Extent, RunError> {
    let statement = Statement {
        text: "SELECT 1".into(),
    };
    let end = session.run(&statement, RunLimits::rows(10_000), rows).await;
    end.map(|RunSummary { extent }| extent)
}

async fn run(session: &dyn Session) -> Result<Extent, RunError> {
    run_into(session, &mut Collector::new()).await
}

/// The text of a panic in a task.
fn panic_of<T>(end: Result<T, tokio::task::JoinError>) -> String {
    let Err(error) = end else {
        panic!("there was no panic")
    };
    let panic = error.into_panic();
    let text = panic.downcast_ref::<&str>().map(|text| (*text).to_owned());
    text.or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap()
}

#[tokio::test]
async fn a_million_rows_are_made_one_batch_at_a_time() {
    let fake = FakeConnector::new();
    let made = Arc::new(AtomicU64::new(0));
    let counter = made.clone();
    let id = || vec![column("id", "bigint", ColumnKind::Integer)];
    fake.on(
        "SELECT 1",
        script().made(id(), 1_000_000, move |rows| {
            counter.fetch_max(rows.end, Ordering::Relaxed);
            let ids = Int64Array::from_iter_values(rows.start as i64..rows.end as i64);
            records(vec![Arc::new(ids)])
        }),
    );
    let session = connect(&fake).await.unwrap();

    let gate = Gate::new();
    let mut rows = Collector::new().at_limit([AtLimit::Hold(gate.clone()), AtLimit::GoOn]);
    let (end, ()) = tokio::join!(run_into(&*session, &mut rows), async {
        gate.reached().await;
        assert_eq!(made.load(Ordering::Relaxed), 10_000);
        gate.open();
    });

    assert_eq!(end, Ok(Extent::All));
    assert_eq!(rows.rows(), 1_000_000);
    assert!(rows.batches().iter().all(|batch| batch.num_rows() <= 500));
}

#[tokio::test(start_paused = true)]
async fn being_slow_takes_no_time_in_a_test() {
    let (fake, really) = (FakeConnector::new(), std::time::Instant::now());
    fake.on_connect(script().wait(MINUTE));
    fake.on("SELECT 1", script().rows(1).wait(MINUTE).rows(1));

    let start = Instant::now();
    let report = fake.test(&anywhere(), None).await.unwrap();
    assert_eq!(report.took, MINUTE);
    let session = connect(&fake).await.unwrap();
    assert_eq!(run(&*session).await, Ok(Extent::All));

    assert_eq!(start.elapsed(), 3 * MINUTE);
    assert!(really.elapsed() < Duration::from_secs(10));
}

#[tokio::test(start_paused = true)]
async fn a_read_at_its_limit_waits_as_long_as_it_says() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(10_001));
    let session = connect(&fake).await.unwrap();
    for wait in [MINUTE, Duration::from_millis(1_500)] {
        fake.wait_at_limit(wait);
        let mut rows = Collector::new().at_limit([AtLimit::Hold(Gate::new())]);
        let start = Instant::now();
        assert_eq!(run_into(&*session, &mut rows).await, Ok(Extent::Limit));
        assert_eq!(rows.asked(), [(10_000, wait)]);
        assert_eq!(start.elapsed(), wait);
    }
}

#[tokio::test]
async fn a_statement_fails_wherever_the_test_says() {
    let errors: [RunError; 4] = [
        DatabaseError {
            position: Some(7),
            ..database_error("42703", "no such column")
        }
        .into(),
        database_error("57014", "canceling statement due to statement timeout").into(),
        RunError::Refused(Refusal::OnlyReads),
        RunError::ConnectionLost,
    ];
    for error in errors {
        for rows_before in [0, 1, 700] {
            let fake = FakeConnector::new();
            fake.on("SELECT 1", script().rows(rows_before).fail(error.clone()));
            let mut rows = Collector::new();
            let session = connect(&fake).await.unwrap();
            assert_eq!(run_into(&*session, &mut rows).await, Err(error.clone()));
            assert_eq!(rows.rows(), rows_before);
        }
    }
}

#[tokio::test]
async fn a_statement_without_rows_has_no_columns() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script());
    let mut rows = Collector::new();
    let session = connect(&fake).await.unwrap();
    assert_eq!(run_into(&*session, &mut rows).await, Ok(Extent::All));
    assert_eq!(rows.columns(), Some(&[][..]));
}

#[tokio::test]
async fn a_connection_fails_for_every_cause() {
    let fake = FakeConnector::new();
    for cause in [
        ConnectCause::UnknownHost,
        ConnectCause::ClosedPort,
        ConnectCause::UntrustedCertificate,
        ConnectCause::BadCertificate,
        ConnectCause::WrongPassword,
        ConnectCause::UnknownDatabase,
        ConnectCause::NoFreeSlot,
        ConnectCause::Other,
    ] {
        fake.on_connect(script().fail(connect_error(cause.clone())));
        assert_eq!(connect(&fake).await.err().unwrap().cause, cause);
        assert_eq!(fake.test(&anywhere(), None).await.unwrap_err().cause, cause);
    }
    assert_eq!(fake.connections(), 0);
}

#[tokio::test]
async fn a_panic_ends_its_session_and_no_other() {
    let fake = FakeConnector::new();
    let (broken, fine) = (connect(&fake).await.unwrap(), connect(&fake).await.unwrap());
    fake.on("SELECT 1", script().rows(1).panic());
    let task = tokio::spawn({
        let broken = broken.clone();
        async move { run(&*broken).await }
    });
    assert_eq!(
        panic_of(task.await),
        "the fake connector panics, as the test asked"
    );

    fake.on("SELECT 1", script().rows(1));
    assert_eq!(run(&*fine).await, Ok(Extent::All));
    let again = tokio::spawn(async move { run(&*broken).await });
    assert!(panic_of(again.await).contains("must be dropped too"));
}

#[tokio::test]
async fn a_second_statement_in_a_busy_session_is_the_callers_fault() {
    let fake = FakeConnector::new();
    let gate = Gate::new();
    fake.on("SELECT 1", script().hold(&gate));
    let session = connect(&fake).await.unwrap();
    let first = tokio::spawn({
        let session = session.clone();
        async move { run(&*session).await }
    });
    gate.reached().await;

    let second = tokio::spawn(async move { run(&*session).await });
    assert!(panic_of(second.await).contains("two statements at once"));
    gate.open();
    assert_eq!(first.await.unwrap(), Ok(Extent::All));
}

/// RUN-1: then the connection is dropped after 5 seconds.
#[tokio::test(start_paused = true)]
async fn a_server_that_hangs_does_not_hear_a_cancel() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1).hang());
    let session = connect(&fake).await.unwrap();
    {
        let mut running = pin!(run(&*session));
        let soon = Duration::from_secs(5);
        assert!(tokio::time::timeout(soon, &mut running).await.is_err());
        session.cancel().await;
        assert!(tokio::time::timeout(soon, &mut running).await.is_err());
    }
    assert_eq!((fake.cancels(), fake.open_sessions()), (1, 1));
    drop(session);
    assert_eq!(fake.open_sessions(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_cancel_can_come_too_late() {
    let fake = FakeConnector::new();
    let session = connect(&fake).await.unwrap();
    let after_a_second = async || {
        tokio::time::sleep(Duration::from_secs(1)).await;
        session.cancel().await;
    };

    fake.on("SELECT 1", script().deaf().wait(MINUTE).rows(1));
    let (end, ()) = tokio::join!(run(&*session), after_a_second());
    assert_eq!(end, Ok(Extent::All));

    // The server has sent everything, but the run still waits for an answer.
    fake.on("SELECT 1", script().deaf().rows(10_001));
    let mut rows = Collector::new().at_limit([AtLimit::Hold(Gate::new())]);
    let start = Instant::now();
    let (end, ()) = tokio::join!(run_into(&*session, &mut rows), after_a_second());
    assert_eq!(end, Ok(Extent::Limit));
    assert_eq!(start.elapsed(), Duration::from_secs(1));
}

#[tokio::test]
async fn a_lost_connection_stays_lost() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(3).lose_connection());
    let session = connect(&fake).await.unwrap();
    let mut rows = Collector::new();
    assert_eq!(
        run_into(&*session, &mut rows).await,
        Err(RunError::ConnectionLost)
    );
    assert_eq!((rows.rows(), fake.open_sessions()), (3, 0));

    fake.on("SELECT 1", script().rows(3));
    assert_eq!(run(&*session).await, Err(RunError::ConnectionLost));
    assert_eq!(run(&*connect(&fake).await.unwrap()).await, Ok(Extent::All));
}

#[tokio::test]
async fn the_test_can_cut_the_network_at_any_moment() {
    let fake = FakeConnector::new();
    let (idle, paused) = (connect(&fake).await.unwrap(), connect(&fake).await.unwrap());
    fake.on("SELECT 1", script().rows(10_001));
    let gate = Gate::new();
    let mut rows = Collector::new().at_limit([AtLimit::Hold(gate.clone())]);
    let (end, ()) = tokio::join!(run_into(&*paused, &mut rows), async {
        gate.reached().await;
        fake.lose_connections();
    });
    assert_eq!(end, Err(RunError::ConnectionLost));
    assert_eq!(run(&*idle).await, Err(RunError::ConnectionLost));
    assert_eq!(fake.open_sessions(), 0);
}

#[tokio::test]
async fn what_the_test_did_not_foresee_says_so() {
    let fake = FakeConnector::new();
    let error = run(&*connect(&fake).await.unwrap()).await.unwrap_err();
    assert!(format!("{error:?}").contains("no script for this statement"));
    assert_eq!(fake.statements(), ["SELECT 1"]);
}

#[tokio::test]
#[should_panic = "a session never returns Broken"]
async fn a_script_cannot_do_what_no_session_does() {
    FakeConnector::new().on("SELECT 1", script().fail(RunError::Broken));
}

#[test]
fn cells_are_what_the_test_wrote() {
    let fake = FakeConnector::new();
    fake.on(
        "SELECT 1",
        script().text(
            ["status", "note"],
            &[[Some("paid"), None], [Some(""), Some("NULL")]],
        ),
    );
    let mut rows = Collector::new();
    // No tokio here: without waiting, any executor will do, such as the one of GPUI.
    let end = without_tokio(async { run_into(&*connect(&fake).await.unwrap(), &mut rows).await });
    assert_eq!(end, Ok(Extent::All));
    assert_eq!(rows.column(0), [Some("paid".into()), Some(String::new())]);
    assert_eq!(rows.column(1), [None, Some("NULL".into())]);
}

fn without_tokio<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    loop {
        if let Poll::Ready(end) = work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return end;
        }
    }
}

#[test]
fn an_address_is_read_as_the_test_says() {
    let fake = FakeConnector::new();
    let draft = SourceDraft {
        config: anywhere(),
        password: None,
    };
    fake.on_address("postgres://db.example.com/shop", draft.clone());
    assert_eq!(
        fake.read_address("postgres://db.example.com/shop"),
        Ok(draft)
    );
    assert!(
        fake.read_address("postgres://elsewhere.example.com")
            .is_err()
    );
}

#[test]
fn the_fake_language_finds_the_statement_at_a_cursor() {
    let text = "SELECT 'ế';\n\nDELETE FROM orders ; SELECT f(1)\n";
    let found = FakeLanguage.split(text);
    let at = |cursor: usize| {
        statement_at(&found, cursor)
            .map(|statement| &text[statement.range.start()..statement.range.end()])
    };
    let (first, second) = (text.find("\n\n").unwrap(), text.find("DELETE").unwrap());
    assert_eq!(at(0), Some("SELECT 'ế'"));
    assert_eq!(at(first), Some("SELECT 'ế'"), "after the semicolon");
    assert_eq!(at(first + 1), Some("SELECT 'ế'"), "on the empty line below");
    assert_eq!(at(second), Some("DELETE FROM orders"));
    assert_eq!(
        at(text.find("; SELECT").unwrap() + 1),
        Some("DELETE FROM orders")
    );
    assert_eq!(at(text.len()), Some("SELECT f(1)"));
    assert_eq!(
        statement_at(&FakeLanguage.split("SELECT 1;\n\n\nSELECT 2"), 11),
        None
    );
}

#[test]
fn the_fake_language_opens_a_table_by_its_name() {
    let open = |schema: &str, name: &str| {
        let relation = table(schema, name, &[]).relation;
        FakeLanguage.build(&StatementWish::OpenTable(relation))
    };
    assert_eq!(open("public", "orders_2"), "SELECT * FROM public.orders_2;");
    assert_eq!(
        open("Sales", "2nd \"Order\""),
        r#"SELECT * FROM "Sales"."2nd ""Order""";"#
    );
}

/// What a test of the tree needs: a schema that is half there, a cancel in the middle, and a part that cannot be read.
#[tokio::test(start_paused = true)]
async fn a_catalog_arrives_as_the_test_says() {
    #[derive(Default)]
    struct Names(Arc<Mutex<Vec<String>>>);
    impl CatalogSink for Names {
        fn take(&mut self, part: CatalogPart) {
            let mut names = self.0.lock().unwrap();
            match part {
                CatalogPart::Schemas(list) => names.extend(list.path),
                CatalogPart::Relations(more) => {
                    names.extend(more.into_iter().map(|one| one.relation.name));
                }
                CatalogPart::Functions(functions) => names.push(match functions {
                    Ok(all) => format!("{} functions", all.len()),
                    Err(error) => error.code,
                }),
                CatalogPart::Types(types) => names.push(format!("{} types", types.unwrap().len())),
            }
        }
    }

    let public = CatalogScope::Schema("public".into());
    let fake = FakeConnector::new();
    let tables = ["a", "b", "c"].map(|name| table("public", name, &[]).into());
    let content = Schema {
        relations: tables.into(),
        functions: Err(Box::new(database_error("42501", "permission denied"))),
        ..Schema::new("public")
    };
    fake.set_catalog(schema_list(std::slice::from_ref(&content)), vec![content]);
    let gate = Gate::new();
    fake.on_catalog(public.clone(), script().rows(2).hold(&gate));

    let session = connect(&fake).await.unwrap();
    let mut names = Names::default();
    let seen = names.0.clone();
    let (end, ()) = tokio::join!(session.catalog(&public, &mut names), async {
        gate.reached().await;
        assert_eq!(*seen.lock().unwrap(), ["a", "b"]);
        gate.open();
    });
    assert_eq!(end, Ok(()));
    assert_eq!(
        *seen.lock().unwrap(),
        ["a", "b", "c", "42501", "0 types"],
        "all of it, and why one part is not"
    );

    fake.on_catalog(public.clone(), script().rows(1).wait(MINUTE));
    let (end, ()) = tokio::join!(session.catalog(&public, &mut names), async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        session.cancel().await;
    });
    let Err(RunError::Database(error)) = end else {
        panic!("{end:?}");
    };
    assert_eq!(error.cause, Some(DatabaseCause::Cancelled));
    seen.lock().unwrap().clear();
    let end = session.catalog(&CatalogScope::Schemas, &mut names).await;
    assert_eq!(end, Ok(()), "the session goes on");
    assert_eq!(*seen.lock().unwrap(), ["public"]);
    assert_eq!(
        fake.catalogs(),
        [public.clone(), public, CatalogScope::Schemas]
    );
}

/// BigQuery has a request for the names in a dataset, and one for each table.
#[tokio::test]
async fn a_catalog_can_tell_the_columns_later() {
    #[derive(Default)]
    struct Parts(Vec<CatalogPart>);
    impl CatalogSink for Parts {
        fn take(&mut self, part: CatalogPart) {
            self.0.push(part);
        }
    }
    let fake = FakeConnector::new();
    let orders = Relation {
        rows: Some(7),
        size: Some(1_024),
        clustering: vec!["id".into()],
        ..table("public", "orders", &[("id", "int8")])
    };
    let content = Schema {
        relations: vec![orders.clone().into()],
        ..Schema::new("public")
    };
    fake.set_catalog(schema_list(std::slice::from_ref(&content)), vec![content]);
    fake.tell_columns_later();
    let session = connect(&fake).await.unwrap();
    let read = async |scope: CatalogScope| {
        let mut parts = Parts::default();
        let end = session.catalog(&scope, &mut parts).await;
        end.map(|()| parts.0.remove(0))
    };

    let Ok(CatalogPart::Schemas(list)) = read(CatalogScope::Schemas).await else {
        panic!("no list");
    };
    assert_eq!(list.schemas[0].tables, None);

    let one = |name: &str| CatalogScope::Relation {
        schema: "public".into(),
        name: name.into(),
    };
    let listed = read(CatalogScope::Schema("public".into())).await.unwrap();
    let CatalogPart::Relations(listed) = listed else {
        panic!("no tables");
    };
    let known = (&listed[0].columns, listed[0].rows, listed[0].size);
    assert_eq!(known, (&None, None, None));
    assert_eq!(listed[0].clustering, ["id"]);
    let alone = read(one("orders")).await;
    assert_eq!(alone, Ok(CatalogPart::Relations(vec![orders])));
    let Err(RunError::Database(error)) = read(one("customers")).await else {
        panic!("there is no such table");
    };
    assert_eq!(error.cause, Some(DatabaseCause::DoesNotExist));
}

#[tokio::test(start_paused = true)]
async fn the_databases_of_a_server_come_or_the_reason_why_not() {
    let fake = FakeConnector::new();
    fake.set_databases(&["shop", "billing"]);
    fake.demand_password("right");
    let (config, reach) = (anywhere(), Duration::from_secs(3));
    let ask = async |password: &str| {
        let password = Secret::new(password);
        let found = fake.databases(&config, Some(&password), reach).await;
        found.map_err(|error| error.cause)
    };
    assert_eq!(
        ask("right").await,
        Ok(vec!["shop".into(), "billing".into()])
    );
    assert_eq!(ask("wrong").await, Err(ConnectCause::WrongPassword));

    fake.on_connect(script().hang());
    let start = Instant::now();
    assert_eq!(ask("right").await, Err(ConnectCause::NoAnswer));
    assert_eq!(start.elapsed(), reach);
}

#[test]
fn the_fake_language_calls_only_the_obvious_a_read() {
    let look = |text| FakeLanguage.quick_look(text);
    assert_eq!(look("select * from orders").class, StatementClass::Read);
    for doubtful in [
        "SELECT f(1)",
        "SELECT * FROM t FOR UPDATE",
        "SELECT 1 INTO t",
        "WITH x",
        "((",
        "",
    ] {
        assert_eq!(look(doubtful).class, StatementClass::Unknown, "{doubtful}");
    }
    assert_eq!(look("DELETE FROM orders").missing_where, Answer::Yes);
    assert_eq!(
        look("DELETE FROM orders WHERE id = 1").missing_where,
        Answer::No
    );
}
