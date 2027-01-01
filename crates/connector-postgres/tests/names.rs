//! The driver counts the names of what it prepares, for all sessions of a process together. So this has a process of
//! its own.
#![cfg(test)]

use tandem_connector_api::{Connector, Extent, RunLimits, Session, Statement};
use tandem_connector_postgres::PostgresConnector;
use tandem_connector_postgres::sources::Places;
use tandem_testkit::{Collector, Database};

async fn run(session: &dyn Session, text: &str) -> Vec<Option<String>> {
    let statement = Statement { text: text.into() };
    let mut rows = Collector::new();
    let end = session
        .run(&statement, RunLimits::default(), &mut rows)
        .await;
    assert_eq!(end.unwrap().extent, Extent::All, "{text}");
    let has_columns = rows.columns().is_some_and(|columns| !columns.is_empty());
    if has_columns {
        rows.column(0)
    } else {
        Vec::new()
    }
}

#[tokio::test]
async fn names_that_the_human_gives_to_statements_are_not_in_our_way() {
    let db = Database::on(18).await;
    let connector = PostgresConnector::new(Places::new(None, |_| None));
    let login = db.login();
    let session = connector.connect(&login.config, None).await.unwrap();
    let names = "DO $$ BEGIN FOR n IN 0..9 LOOP
                     EXECUTE format('PREPARE s%s AS SELECT %s', n + 5, n + 5);
                 END LOOP; END $$";
    run(&*session, names).await;
    for _ in 0..10 {
        assert_eq!(run(&*session, "SELECT 1").await, [Some("1".to_owned())]);
    }
    assert_eq!(run(&*session, "EXECUTE s7").await, [Some("7".to_owned())]);
    let left = "SELECT count(*) FROM pg_prepared_statements WHERE name <> 's7' AND from_sql";
    assert_eq!(run(&*session, left).await, [Some("9".to_owned())]);
    // What we prepared is gone again, apart from this very question.
    let ours = "SELECT count(*) FROM pg_prepared_statements WHERE NOT from_sql";
    assert_eq!(run(&*session, ours).await, [Some("1".to_owned())]);
}
