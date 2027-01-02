//! What a server can make us hold. A process of its own, because the memory of a process belongs to all its threads.
#![cfg(test)]
#![cfg(target_os = "linux")]

use tandem_connector_api::{Connector, RunError, RunLimits, Session, Statement};
use tandem_connector_postgres::PostgresConnector;
use tandem_connector_postgres::sources::Places;
use tandem_testkit::{Collector, Database};

/// The most that this process has used until now, in bytes.
fn most() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("VmHWM:"));
    let number = line.unwrap().split_whitespace().nth(1).unwrap();
    number.parse::<usize>().unwrap() * 1024
}

async fn run(session: &dyn Session, text: &str) -> Result<Vec<Option<String>>, RunError> {
    let statement = Statement { text: text.into() };
    let mut rows = Collector::new();
    let limits = RunLimits::default();
    session.run(&statement, limits, &mut rows).await?;
    let has_rows = rows.columns().is_some_and(|columns| !columns.is_empty());
    Ok(if has_rows { rows.column(0) } else { Vec::new() })
}

#[tokio::test]
async fn a_notice_of_any_size_takes_no_memory_and_ends_no_session() {
    let db = Database::on(18).await;
    let connector = PostgresConnector::new(Places::new(None, |_| None));
    let login = db.login();
    let session = connector.connect(&login.config, None).await.unwrap();
    let raise = |bytes: u32| format!("DO $$ BEGIN RAISE NOTICE '%', repeat('x', {bytes}); END $$");
    run(&*session, &raise(1_000)).await.unwrap();
    let pid = run(&*session, "SELECT pg_backend_pid()").await.unwrap();
    let before = most();

    run(&*session, &raise(200_000_000)).await.unwrap();
    let grown = most().saturating_sub(before);
    println!(
        "{} MB before, and {} MB more for a notice of 200 MB",
        before >> 20,
        grown >> 20
    );
    assert!(grown < 20_000_000, "{grown} bytes more");
    assert_eq!(
        run(&*session, "SELECT pg_backend_pid()").await.unwrap(),
        pid
    );
}
