//! All of this is between us and the server, so it runs against real ones.

use std::time::Duration;

use arrow::array::{Array, ArrayRef};
use arrow::datatypes::DataType;
use arrow::util::display::{ArrayFormatter, FormatOptions};
use tandem_connector_api::{
    DatabaseError, Extent, RunError, RunLimits, Session, SourceConfig, Statement,
};
use tandem_testkit::contract::{self, Given};
use tandem_testkit::{Collector, Database, DifficultServer, Login, on_each_version};
use tokio::time::sleep;

use crate::PostgresConnector;
use crate::connect::{LIMIT, open};
use crate::session::PostgresSession;
use crate::sources::Places;

mod columns;
mod errors;
mod kinds;
mod limits;
mod only_reads;
mod values;

pub(crate) async fn session(login: &Login) -> PostgresSession {
    let SourceConfig::Postgres(config) = &login.config else {
        panic!("not PostgreSQL")
    };
    let nowhere = Places::new(None, |_| None);
    open(config, login.password.as_ref(), &nowhere, LIMIT)
        .await
        .unwrap()
}

/// A role whose sessions start with one setting of their own.
pub(crate) async fn role_with(db: &Database, name: &str, setting: &str) -> Login {
    let role = db.role(name).await;
    db.execute(&format!("ALTER ROLE {role} SET {setting}"))
        .await;
    db.login_as(&role)
}

async fn run_into(
    session: &PostgresSession,
    text: &str,
    limit: u64,
    mut rows: Collector,
) -> (Result<Extent, RunError>, Collector) {
    let statement = Statement { text: text.into() };
    let end = session
        .run(&statement, RunLimits::rows(limit), &mut rows)
        .await;
    (end.map(|summary| summary.extent), rows)
}

pub(crate) async fn run(
    session: &PostgresSession,
    text: &str,
) -> (Result<Extent, RunError>, Collector) {
    run_into(session, text, 10_000, Collector::new()).await
}

/// The values as the server wrote them, built again from what became of them. Arrow does it on its own, so it also shows
/// that a number means the right day.
fn written(values: &ArrayRef) -> Vec<Option<String>> {
    let options = FormatOptions::default()
        .with_date_format(Some("%Y-%m-%d"))
        .with_timestamp_format(Some("%Y-%m-%d %H:%M:%S%.6f"));
    let formatter = ArrayFormatter::try_new(values, &options).unwrap();
    let text = |row| {
        let text = formatter.value(row).to_string();
        match values.data_type() {
            DataType::Boolean => text[..1].to_owned(),
            DataType::Timestamp(..) => {
                let text = text.trim_end_matches('0');
                text.strip_suffix('.').unwrap_or(text).to_owned()
            }
            _ => text,
        }
    };
    let rows = 0..values.len();
    rows.map(|row| values.is_valid(row).then(|| text(row)))
        .collect()
}

fn texts(rows: &Collector, column: usize) -> Vec<Option<String>> {
    let batches = rows.batches().iter();
    batches
        .flat_map(|batch| written(batch.column(column)))
        .collect()
}

/// Every row of a statement that must work, its cells next to each other. NULL is `-`.
pub(crate) async fn rows(session: &PostgresSession, text: &str) -> Vec<String> {
    let (end, rows) = run(session, text).await;
    assert_eq!(end, Ok(Extent::All), "{text}");
    let columns: Vec<_> = (0..rows.columns().unwrap().len())
        .map(|at| texts(&rows, at))
        .collect();
    let row = |at: usize| {
        let cells = columns
            .iter()
            .map(|cells| cells[at].as_deref().unwrap_or("-"));
        cells.collect::<Vec<_>>().join(" ")
    };
    (0..rows.rows() as usize).map(row).collect()
}

pub(crate) async fn error(session: &PostgresSession, text: &str) -> DatabaseError {
    database_error(run(session, text).await.0)
}

fn database_error(end: Result<Extent, RunError>) -> DatabaseError {
    match end {
        Err(RunError::Database(error)) => *error,
        other => panic!("expected what the server said, and got {other:?}"),
    }
}

/// Neither hangs, nor sees a row of the statement before, nor has become able to write.
pub(crate) async fn still_works(session: &PostgresSession, after: &str) {
    assert!(
        session.heard.is_idle(),
        "a transaction is open after {after}"
    );
    let next = rows(
        session,
        "SELECT 'next', current_setting('transaction_read_only')",
    )
    .await;
    assert_eq!(next, ["next on"], "after {after}");
}

/// How many of our sessions have a query or a transaction open, as the server sees it.
async fn open_on_the_server(db: &Database) -> String {
    db.value(
        "SELECT count(*) FROM pg_stat_activity
         WHERE application_name = 'Tandem' AND datname = current_database()
           AND (state <> 'idle' OR xact_start IS NOT NULL)",
    )
    .await
}

async fn until_open_on_the_server(db: &Database, sessions: &str) {
    while open_on_the_server(db).await != sessions {
        sleep(Duration::from_millis(5)).await;
    }
}

pub(crate) fn given(login: Login, impatient: Login, refused: Login) -> Given {
    Given {
        login,
        impatient,
        refused,
        count: |rows| format!("SELECT n FROM generate_series(1, {rows}) AS n"),
        count_and_fail: |rows| {
            format!("SELECT n, 1 / ({rows} + 1 - n) FROM generate_series(1, {rows} + 1) AS n")
        },
        wrong: "SELECT nothing FROM nowhere".into(),
        slow: "SELECT pg_sleep(60)".into(),
    }
}

pub(crate) fn connector() -> PostgresConnector {
    PostgresConnector::new(Places::new(None, |_| None))
}

#[tokio::test]
async fn the_contract_holds_on_every_version() {
    on_each_version(async |db| {
        let impatient = role_with(&db, "impatient", "statement_timeout = '2s'").await;
        let given = given(db.login(), impatient, db.login_as("nobody"));
        contract::check(&connector(), &given).await;
    })
    .await;
}

#[tokio::test]
async fn the_contract_holds_through_tls() {
    let server = DifficultServer::take().await;
    // That server has no such role, and its time has nothing to do with TLS.
    let db = Database::on(18).await;
    let impatient = role_with(&db, "impatient", "statement_timeout = '2s'").await;
    let given = given(server.login(), impatient, server.wrong_password());
    contract::check(&connector(), &given).await;
}
