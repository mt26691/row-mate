//! What the libraries under us write, and we ourselves, when everything is written. A process of its own, because there
//! is one log for all threads.
#![cfg(test)]

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use tandem_connector_api::{
    CatalogPart, CatalogScope, CatalogSink, ConnectCause, Connector, RunError, RunLimits, Session,
    SourceConfig, Statement,
};
use tandem_connector_postgres::PostgresConnector;
use tandem_connector_postgres::sources::Places;
use tandem_testkit::{Collector, Database, DifficultServer, Login};
use tracing::level_filters::LevelFilter;

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_log_names_no_password_no_source_and_nothing_the_server_says() {
    // A notice can hold whatever a function of the source puts into it, such as a row.
    let db = Database::on(18).await;
    db.execute(
        "CREATE FUNCTION greet() RETURNS event_trigger LANGUAGE plpgsql AS
             $$ BEGIN RAISE NOTICE 'row-marker'; END $$;
         CREATE EVENT TRIGGER greet ON login EXECUTE FUNCTION greet();
         CREATE FUNCTION number(text) RETURNS int IMMUTABLE LANGUAGE sql AS 'SELECT 1';
         CREATE SCHEMA \"row-marker\"; CREATE TABLE \"row-marker\".\"row-marker\" (
             a text DEFAULT 'row-marker', b text GENERATED ALWAYS AS (a || 'row-marker') STORED,
             c int DEFAULT number('row-marker'));
         CREATE INDEX ON \"row-marker\".\"row-marker\" ((a || 'row-marker')) WHERE a <> 'row-marker';
         CREATE TABLE \"row-marker\".p (a text) PARTITION BY LIST (a);
         CREATE TABLE \"row-marker\".p1 PARTITION OF \"row-marker\".p FOR VALUES IN ('row-marker');
         COMMENT ON TABLE \"row-marker\".p IS 'row-marker'; COMMENT ON SCHEMA \"row-marker\" IS 'row-marker';
         COMMENT ON FUNCTION number IS 'row-marker';
         -- The pages are read again because of this, and the log says that they are.
         DELETE FROM pg_proc WHERE proname = 'number'",
    )
    .await;
    let server = DifficultServer::take().await;

    // Only now, because what the test itself does is written too.
    let log = Log::default();
    let writer = log.clone();
    tracing_subscriber::fmt()
        .with_max_level(LevelFilter::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let connector = PostgresConnector::new(Places::new(None, |_| None));
    let mut secrets = vec!["row-marker".to_owned(), db.name().to_owned()];
    let mut causes = Vec::new();
    for login in [
        db.login(),
        server.login(),
        server.wrong_password(),
        server.unknown_host(),
        server.untrusted_certificate(),
        server.certificate_for_another_host(),
        server.unknown_database(),
    ] {
        let Login { config, password } = &login;
        let tested = connector.test(config, password.as_ref()).await;
        let connected = connector.connect(config, password.as_ref()).await;
        let error = tested.as_ref().err();
        causes.push(error.map(|error| error.cause.clone()));
        secrets.extend(password.iter().map(|password| password.expose().to_owned()));
        secrets.extend(error.map(|error| error.message.clone()));
        let SourceConfig::Postgres(config) = config else {
            panic!("not PostgreSQL")
        };
        // `shop`, `wrong` and `localhost` are words that could stand anywhere, so they count in quotes only.
        for name in [&config.role, &config.database, &config.host] {
            secrets.extend([format!("\"{name}\""), format!("={name}")]);
        }
        // What the runtime may log of it.
        tracing::info!(?tested, connected = ?connected.err(), ?login.config, "an answer");
    }

    let login = db.login();
    let session = connector.connect(&login.config, None).await.unwrap();
    let notice = run(&*session, "DO $$ BEGIN RAISE WARNING 'row-marker'; END $$").await;
    let rows = run(&*session, "SELECT 'row-marker' AS \"row-marker\"").await;
    let error = run(&*session, "SELECT 'row-marker'::int").await;
    let refused = run(&*session, "DELETE FROM \"row-marker\"").await;
    let mut parts = Parts::default();
    for scope in [
        CatalogScope::Schemas,
        CatalogScope::Schema("row-marker".into()),
        CatalogScope::Schema("no row-marker".into()),
    ] {
        let end = session.catalog(&scope, &mut parts).await;
        tracing::info!(?end, "a catalog");
    }
    // The list, the tables in one piece or two, and the functions and types.
    assert!(matches!(parts.0.len(), 4..=5), "{:?}", parts.0);
    let ended = "SELECT 'row-marker', pg_terminate_backend(pg_backend_pid())";
    let ended = run(&*session, ended).await;
    assert!(notice.is_ok() && rows.is_ok() && error.is_err() && refused.is_err());
    assert_eq!(ended, Err(RunError::ConnectionLost));

    assert_eq!(causes[..2], [None, None]);
    assert_eq!(causes[2], Some(ConnectCause::WrongPassword));
    assert!(causes[3..].iter().all(Option::is_some));
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    // The first is the driver's own, so what the libraries write does arrive here.
    let said = "the server ended the session";
    for written in [
        "reads a part of the catalog again",
        "the catalog was not read",
        "executing simple query",
        "not connected",
        "connected took",
        said,
    ] {
        assert!(
            log.contains(written),
            "`{written}` is not in the log:\n{log}"
        );
    }
    // The driver writes down every statement when it is asked to write everything. The app asks only our own crates.
    // One of them can have many lines, and only the first says from whom it is.
    let mut is_of_the_driver = false;
    let without_statements = log.lines().filter(|line| {
        if line.starts_with("20") && line.contains("Z ") {
            is_of_the_driver = line.contains(" tokio_postgres::");
        }
        !is_of_the_driver
    });
    let log = without_statements.collect::<Vec<_>>().join("\n");
    for secret in secrets {
        assert!(!log.contains(&secret), "`{secret}` is in the log:\n{log}");
    }
}

#[derive(Default)]
struct Parts(Vec<CatalogPart>);

impl CatalogSink for Parts {
    fn take(&mut self, part: CatalogPart) {
        self.0.push(part);
    }
}

/// What the runtime may log of it too.
async fn run(session: &dyn Session, text: &str) -> Result<(), RunError> {
    let statement = Statement { text: text.into() };
    let mut rows = Collector::new();
    let end = session
        .run(&statement, RunLimits::default(), &mut rows)
        .await;
    tracing::info!(?statement, ?end, columns = ?rows.columns(), "a run");
    end.map(|_| ())
}
