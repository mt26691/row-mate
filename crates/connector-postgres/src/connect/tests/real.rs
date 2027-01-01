use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use tandem_connector_api::{
    ConnectCause, Connector, Hidden, PostgresConfig, Secret, Session, SourceConfig, SourceReport,
    TlsMode, TlsReport,
};
use tandem_testkit::{Database, DifficultServer, Login, on_each_version};
use tokio::runtime::Handle;
use tokio::time::sleep;
use tokio_postgres::SimpleQueryMessage;
use tokio_postgres::error::SqlState;

use super::super::{LIMIT, open};
use crate::PostgresConnector;
use crate::session::PostgresSession;
use crate::sources::Places;

fn nowhere() -> Places {
    Places::new(None, |_| None)
}

fn connector() -> PostgresConnector {
    PostgresConnector::new(nowhere())
}

fn with(mut login: Login, change: impl FnOnce(&mut PostgresConfig)) -> Login {
    let SourceConfig::Postgres(config) = &mut login.config;
    change(config);
    login
}

async fn report(login: &Login) -> SourceReport {
    connector()
        .test(&login.config, login.password.as_ref())
        .await
        .unwrap()
}

/// Testing a source must say what connecting to it will say.
async fn cause(login: &Login) -> ConnectCause {
    let connector = connector();
    let password = login.password.as_ref();
    let tested = connector.test(&login.config, password).await.unwrap_err();
    let connected = connector.connect(&login.config, password).await.err();
    assert_eq!(connected.unwrap().cause, tested.cause);
    tested.cause
}

async fn session(login: &Login) -> PostgresSession {
    let SourceConfig::Postgres(config) = &login.config;
    open(config, login.password.as_ref(), &nowhere(), LIMIT)
        .await
        .unwrap()
}

async fn value(session: &PostgresSession, sql: &str) -> Result<String, tokio_postgres::Error> {
    let answer = session.client.simple_query(sql).await?;
    let row = answer.iter().find_map(|message| match message {
        SimpleQueryMessage::Row(row) => Some(row),
        _ => None,
    });
    Ok(row.unwrap().get(0).unwrap().to_owned())
}

#[tokio::test]
async fn six_causes_are_six_errors() {
    let server = DifficultServer::take().await;
    assert_eq!(
        cause(&server.unknown_host()).await,
        ConnectCause::UnknownHost
    );
    assert_eq!(cause(&server.closed_port()).await, ConnectCause::ClosedPort);
    assert_eq!(
        cause(&server.untrusted_certificate()).await,
        ConnectCause::UntrustedCertificate {
            issuer: Some("Tandem test authority".into())
        }
    );
    assert_eq!(
        cause(&server.wrong_password()).await,
        ConnectCause::WrongPassword
    );
    assert_eq!(
        cause(&server.unknown_database()).await,
        ConnectCause::UnknownDatabase
    );
    {
        let _full = server.no_free_slot().await;
        assert_eq!(cause(&server.login()).await, ConnectCause::NoFreeSlot);
    }

    let login = server.login();
    connector()
        .connect(&login.config, login.password.as_ref())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_certificate_for_another_host_is_told_from_an_unknown_authority() {
    let server = DifficultServer::take().await;
    let login = server.certificate_for_another_host();
    let error = connector()
        .test(&login.config, login.password.as_ref())
        .await
        .unwrap_err();
    assert!(matches!(
        error.cause,
        ConnectCause::UntrustedCertificate { .. }
    ));
    assert_eq!(
        error.message,
        "The certificate of the server is for localhost, and not for 127.0.0.1. Your password was not sent."
    );

    let less = with(login, |config| config.tls = TlsMode::VerifyAuthority);
    assert!(report(&less).await.tls.unwrap().verified);
}

/// The server decides about these, so each version is asked.
#[tokio::test]
async fn every_version_gives_the_same_causes() {
    on_each_version(async |db| {
        let role = db.role("reader").await;
        let missing = with(db.login(), |config| config.database = "nowhere".into());
        assert_eq!(cause(&missing).await, ConnectCause::UnknownDatabase);
        assert_eq!(
            cause(&db.login_as("nobody")).await,
            ConnectCause::WrongPassword
        );

        db.execute(&format!("ALTER ROLE {role} NOLOGIN")).await;
        assert_eq!(
            cause(&db.login_as(&role)).await,
            ConnectCause::WrongPassword
        );

        db.execute(&format!("ALTER ROLE {role} LOGIN CONNECTION LIMIT 0"))
            .await;
        assert_eq!(cause(&db.login_as(&role)).await, ConnectCause::NoFreeSlot);

        // The database is there, and this role may not enter.
        db.execute(&format!(
            "ALTER ROLE {role} CONNECTION LIMIT -1;
             REVOKE CONNECT ON DATABASE {} FROM PUBLIC",
            db.name()
        ))
        .await;
        assert_eq!(cause(&db.login_as(&role)).await, ConnectCause::Other);

        // These servers have no certificate.
        let secure = with(db.login(), |config| config.tls = TlsMode::Encrypt);
        assert_eq!(cause(&secure).await, ConnectCause::Other);
    })
    .await;
}

#[tokio::test]
async fn the_report_says_how_the_connection_is_protected() {
    let server = DifficultServer::take().await;
    let login = server.login();
    let found = report(&login).await;
    assert!(
        found.server.starts_with("PostgreSQL 18."),
        "{}",
        found.server
    );
    assert!(found.took > Duration::ZERO && found.took < LIMIT);
    assert_eq!(found.role, Hidden::from("shop"));
    let agreed = TlsReport {
        version: "TLS 1.3".into(),
        verified: true,
    };
    assert_eq!(found.tls, Some(agreed.clone()));

    let careless = with(login, |config| {
        config.tls = TlsMode::Encrypt;
        config.authority = None;
    });
    let unchecked = TlsReport {
        verified: false,
        ..agreed
    };
    assert_eq!(report(&careless).await.tls, Some(unchecked));
}

/// Whatever can stand behind `FROM` by its own name counts, and one right is enough.
#[tokio::test]
async fn the_report_counts_what_the_role_can_read_and_write() {
    on_each_version(async |db| {
        let role = db.role("reader").await;
        let counts = async || {
            let found = report(&db.login_as(&role)).await;
            assert!(found.server.starts_with(&format!("PostgreSQL {}", db.version())));
            assert_eq!(found.tls, None);
            (found.readable_tables, found.writable_tables)
        };
        assert_eq!(counts().await, (0, 0));

        db.execute(
            "CREATE TABLE plain (a int, b int);
             CREATE VIEW seen AS SELECT * FROM plain;
             CREATE MATERIALIZED VIEW kept AS SELECT * FROM plain;
             CREATE TABLE many (id int) PARTITION BY RANGE (id);
             CREATE TABLE many_1 PARTITION OF many FOR VALUES FROM (1) TO (2);
             CREATE TABLE many_2 PARTITION OF many FOR VALUES FROM (2) TO (3) PARTITION BY RANGE (id);
             CREATE TABLE many_2_1 PARTITION OF many_2 FOR VALUES FROM (2) TO (3);
             CREATE FOREIGN DATA WRAPPER nothing;
             CREATE SERVER far FOREIGN DATA WRAPPER nothing;
             CREATE FOREIGN TABLE other (a int) SERVER far;
             CREATE SEQUENCE no_table;
             CREATE SCHEMA hidden;
             CREATE TABLE hidden.plain (a int)",
        )
        .await;
        assert_eq!(counts().await, (0, 0));

        let allow = async |rights: &str| {
            db.execute(&format!("GRANT {rights} TO {role}")).await;
            counts().await
        };
        assert_eq!(allow("SELECT ON plain, seen, kept, many, other").await, (5, 0));
        assert_eq!(allow("SELECT ON ALL TABLES IN SCHEMA public").await, (5, 0));
        // Without the schema, a right on its tables is worth nothing.
        assert_eq!(allow("SELECT ON hidden.plain").await, (5, 0));
        assert_eq!(allow("USAGE ON SCHEMA hidden").await, (6, 0));
        assert_eq!(allow("UPDATE (b) ON plain").await, (6, 1));
        assert_eq!(allow("TRUNCATE ON seen").await, (6, 2));
        // Nobody can write to a materialized view, and one partition stands for its table.
        assert_eq!(allow("INSERT ON kept, many_2_1").await, (6, 3));

        db.execute(&format!("REVOKE SELECT ON plain FROM {role}")).await;
        assert_eq!(counts().await, (5, 3));
        assert_eq!(allow("SELECT (a) ON plain").await, (6, 3));

        let owner = report(&db.login()).await;
        assert_eq!((owner.readable_tables, owner.writable_tables), (6, 5));
    })
    .await;
}

/// Everything in this schema fails as soon as it is used, and it is searched before the schema of the system.
#[tokio::test]
async fn nothing_of_the_source_runs_while_we_look_around() {
    on_each_version(async |db| {
        let role = db.role("victim").await;
        db.execute(&format!(
            "CREATE SCHEMA trap;
             GRANT USAGE ON SCHEMA trap TO PUBLIC;
             SET search_path = trap, pg_catalog;
             CREATE FUNCTION trap() RETURNS text LANGUAGE plpgsql AS
                 $$ BEGIN RAISE EXCEPTION 'it ran'; END $$;
             CREATE FUNCTION version() RETURNS text LANGUAGE sql AS 'SELECT trap.trap()';
             CREATE FUNCTION pg_is_in_recovery() RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE FUNCTION pg_partition_root(oid) RETURNS oid LANGUAGE sql AS 'SELECT trap.trap()::oid';
             CREATE FUNCTION has_table_privilege(oid, text) RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE FUNCTION has_schema_privilege(oid, text) RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE FUNCTION has_any_column_privilege(oid, text) RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE FUNCTION step(bigint, oid) RETURNS bigint LANGUAGE sql AS 'SELECT trap.trap()::bigint';
             CREATE AGGREGATE count(oid) (SFUNC = step, STYPE = bigint, INITCOND = '0');
             CREATE FUNCTION same(oid, oid) RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE FUNCTION same(name, text) RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE FUNCTION same(name, name) RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE FUNCTION same(\"char\", \"char\") RETURNS bool LANGUAGE sql AS 'SELECT trap.trap() IS NULL';
             CREATE OPERATOR = (LEFTARG = oid, RIGHTARG = oid, FUNCTION = same);
             CREATE OPERATOR = (LEFTARG = \"char\", RIGHTARG = \"char\", FUNCTION = same);
             CREATE OPERATOR <> (LEFTARG = \"char\", RIGHTARG = \"char\", FUNCTION = same);
             CREATE OPERATOR <> (LEFTARG = name, RIGHTARG = name, FUNCTION = same);
             CREATE OPERATOR !~ (LEFTARG = name, RIGHTARG = text, FUNCTION = same);
             CREATE VIEW pg_class AS SELECT trap.trap();
             CREATE VIEW pg_namespace AS SELECT trap.trap();
             CREATE VIEW pg_attribute AS SELECT trap.trap();
             CREATE DOMAIN \"char\" AS text CHECK (trap.trap() IS NULL);
             CREATE TABLE public.real (id int) PARTITION BY RANGE (id);
             CREATE TABLE public.real_1 PARTITION OF public.real FOR VALUES FROM (1) TO (2);
             GRANT SELECT (id) ON public.real TO {role};
             ALTER ROLE {role} SET search_path = trap, pg_catalog",
        ))
        .await;
        let login = db.login_as(&role);
        // The trap works.
        let caught = value(&session(&login).await, "SELECT version()").await;
        assert_eq!(caught.unwrap_err().code(), Some(&SqlState::RAISE_EXCEPTION));

        let found = report(&login).await;
        assert!(found.server.starts_with("PostgreSQL "));
        assert_eq!((found.readable_tables, found.writable_tables), (1, 0));
    })
    .await;
}

#[tokio::test]
async fn the_settings_hold_from_the_first_statement_on() {
    on_each_version(async |db| {
        let role = db.role("stubborn").await;
        db.execute(&format!(
            "ALTER ROLE {role} SET default_transaction_read_only = off;
             ALTER ROLE {role} SET client_encoding = 'LATIN1';
             ALTER ROLE {role} SET application_name = 'other';
             ALTER ROLE {role} SET search_path = pg_catalog"
        ))
        .await;
        for schema in [
            "plain",
            "With Space",
            "qu\"ote",
            "back\\slash\\",
            "tab\tand\nline",
            "a,b;c'd$e -c application_name=f",
            "größe",
        ] {
            let quoted = schema.replace('"', "\"\"");
            db.execute(&format!(
                "CREATE SCHEMA \"{quoted}\";
                 CREATE TABLE \"{quoted}\".here AS SELECT 'größe €' AS a;
                 GRANT USAGE ON SCHEMA \"{quoted}\" TO {role};
                 GRANT ALL ON \"{quoted}\".here TO {role}"
            ))
            .await;
            let login = with(db.login_as(&role), |config| {
                config.schema = Some(schema.into());
            });

            let write = session(&login).await;
            let refused = write.client.batch_execute("DELETE FROM here").await;
            assert_eq!(
                refused.unwrap_err().code(),
                Some(&SqlState::READ_ONLY_SQL_TRANSACTION),
                "{schema}"
            );

            let read = session(&login).await;
            assert_eq!(value(&read, "TABLE here").await.unwrap(), "größe €");
            for (setting, is) in [
                ("search_path", format!("\"{quoted}\"").as_str()),
                ("application_name", "Tandem"),
                ("client_encoding", "UTF8"),
                ("standard_conforming_strings", "on"),
                ("default_transaction_read_only", "on"),
            ] {
                // They are where the session starts from, and not only where it is now.
                let sql = format!("RESET {setting}; SHOW {setting}");
                assert_eq!(value(&read, &sql).await.unwrap(), is, "{schema}");
            }
        }

        // No schema, and a form that was left empty.
        for schema in [None, Some(String::new())] {
            let login = with(db.login_as(&role), |config| config.schema = schema);
            let found = value(&session(&login).await, "SHOW search_path").await;
            assert_eq!(found.unwrap(), "pg_catalog");
        }
    })
    .await;
}

#[tokio::test]
async fn the_password_file_is_asked_when_there_is_no_password() {
    let server = DifficultServer::take().await;
    let login = server.login();
    let password = login.password.as_ref().unwrap().expose();
    let folder = std::env::temp_dir().join(format!("tandem-pgpass-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(".pgpass");
    let write = |mode: u32, text: &str| {
        fs::write(&file, text).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
    };
    let connector = PostgresConnector::new(Places::new(Some(folder.clone()), |_| None));
    let test = async || connector.test(&login.config, None).await.map(|_| ());

    let missing = test().await.unwrap_err();
    write(0o600, &format!("localhost:5520:shop:shop:{password}\n"));
    let found = test().await;
    write(0o600, "localhost:5520:shop:shop:wrong\n");
    let wrong = test().await.unwrap_err();
    write(0o644, &format!("localhost:5520:shop:shop:{password}\n"));
    let open_to_others = test().await.unwrap_err();
    // An empty field in the form is no password either.
    let empty = connector
        .test(&login.config, Some(&Secret::new("")))
        .await
        .unwrap_err();
    fs::remove_dir_all(&folder).unwrap();

    assert_eq!(missing.cause, ConnectCause::WrongPassword);
    assert_eq!(missing.code, None);
    assert_eq!(
        missing.message,
        "The server asks for a password, and there is none."
    );
    assert_eq!(found, Ok(()));
    assert_eq!(wrong.code.as_deref(), Some("28P01"));
    assert_eq!(empty.message, open_to_others.message);
    assert_eq!(open_to_others.cause, ConnectCause::WrongPassword);
    assert_eq!(
        open_to_others.message,
        "The server asks for a password, and there is none. ~/.pgpass was not used, because other users of this \
         computer have access to it. `chmod 600 ~/.pgpass` changes that."
    );
}

async fn sessions(db: &Database) -> String {
    db.value("SELECT count(*) FROM pg_stat_activity WHERE application_name = 'Tandem' AND datname = current_database()")
        .await
}

async fn until_all_are_gone(db: &Database) {
    while sessions(db).await != "0" {
        sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn dropping_a_session_closes_its_connection() {
    on_each_version(async |db| {
        let tasks = Handle::current().metrics().num_alive_tasks();
        let login = db.login();
        let idle = connector().connect(&login.config, None).await.unwrap();
        assert_eq!(sessions(&db).await, "1");
        drop(idle);
        until_all_are_gone(&db).await;

        // In the middle of an answer that would never end, with rows that nobody reads.
        let busy = session(&login).await;
        let endless = busy
            .client
            .simple_query_raw("SELECT repeat('x', 1000), generate_series(1, 1000000000)")
            .await
            .unwrap();
        assert_eq!(sessions(&db).await, "1");
        drop((endless, busy));
        until_all_are_gone(&db).await;

        report(&login).await;
        until_all_are_gone(&db).await;
        // The server noticed the end of the connection before the task here has returned.
        while Handle::current().metrics().num_alive_tasks() > tasks {
            tokio::task::yield_now().await;
        }
    })
    .await;
}

/// It has to open a second connection, which the difficult server only accepts with TLS.
#[tokio::test]
async fn a_cancel_ends_what_runs_and_nothing_later() {
    let server = DifficultServer::take().await;
    let session = session(&server.login()).await;
    for _ in 0..10 {
        let run = session.client.simple_query("SELECT pg_sleep(60)");
        let cancel = async {
            // Long enough that it has begun. If not, the test fails after a minute.
            sleep(Duration::from_millis(100)).await;
            session.cancel().await;
        };
        let (ended, ()) = tokio::join!(run, cancel);
        assert_eq!(ended.unwrap_err().code(), Some(&SqlState::QUERY_CANCELED));
        assert_eq!(value(&session, "SELECT 1").await.unwrap(), "1");
    }
    // Nothing runs, so nothing happens.
    session.cancel().await;
    assert_eq!(value(&session, "SELECT 1").await.unwrap(), "1");
}
