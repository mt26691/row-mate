//! Databases of one test each, and the difficult server. Needs the servers of `scripts/dev-env.sh pg`.
#![cfg(test)]

use std::future::Future;
use std::io::{BufRead, BufReader};
use std::pin::pin;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use tandem_connector_api::{PostgresConfig, SourceConfig, TlsMode};
use tandem_testkit::{Database, DifficultServer, Login, on_each_version, versions};

fn postgres(login: &Login) -> &PostgresConfig {
    let SourceConfig::Postgres(config) = &login.config else {
        panic!("not PostgreSQL")
    };
    config
}

fn psql_program() -> String {
    let folder = std::env::var("TANDEM_DEV").unwrap_or("/opt/tandem-dev".into());
    format!("{folder}/pg/envs/pg18/bin/psql")
}

/// PostgreSQL's own client, so that nobody judges himself here. What it printed, or what went wrong.
fn psql(login: &Login, sql: &str) -> Result<String, String> {
    let config = postgres(login);
    let (mode, checks) = match config.tls {
        TlsMode::Off => ("disable", false),
        TlsMode::Encrypt => ("require", false),
        TlsMode::VerifyAuthority => ("verify-ca", true),
        TlsMode::VerifyFull => ("verify-full", true),
    };
    let authority = match &config.authority {
        Some(file) => file.clone(),
        None if checks => "system".into(),
        None => "".into(),
    };
    let output = Command::new(psql_program())
        .args(["--no-psqlrc", "--no-password", "-At", "-c", sql])
        .env("PGHOST", &config.host)
        .env("PGPORT", config.port.to_string())
        .env("PGDATABASE", &config.database)
        .env("PGUSER", &config.role)
        .env(
            "PGPASSWORD",
            login.password.as_ref().map_or("", |p| p.expose()),
        )
        .env("PGSSLMODE", mode)
        .env("PGSSLROOTCERT", authority)
        .output()
        .unwrap();
    if output.status.success() {
        Ok(String::from_utf8(output.stdout).unwrap().trim().to_owned())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    }
}

/// Whether the server still has a database or a role that starts with this.
async fn exists(judge: &Database, name: &str) -> bool {
    let sql = format!(
        "SELECT count(*) FROM (SELECT datname::text AS name FROM pg_database
           UNION ALL SELECT rolname::text FROM pg_roles) AS names WHERE starts_with(name, '{name}')"
    );
    judge.value(&sql).await != "0"
}

/// Waits, because other tests may hold up the server with a paused read.
async fn gone(judge: &Database, name: &str) {
    let start = Instant::now();
    while exists(judge, name).await {
        assert!(
            start.elapsed() < Duration::from_secs(100),
            "{name} stays on {}",
            judge.version()
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn a_test_gets_a_database_on_every_version_and_leaves_nothing() {
    let seen = std::cell::RefCell::new(Vec::new());
    on_each_version(async |db| {
        db.execute("CREATE TABLE orders (id int); INSERT INTO orders VALUES (1), (2), (3)")
            .await;
        let reader = db.role("reader").await;
        db.execute(&format!("GRANT SELECT ON orders TO {reader}"))
            .await;
        assert_eq!(db.value("SELECT count(*) FROM orders").await, "3");
        assert_eq!(
            db.value("SHOW server_version_num").await[..2],
            db.version().to_string()
        );

        let reads = "SELECT current_user, count(*) FROM orders";
        assert_eq!(
            psql(&db.login_as(&reader), reads),
            Ok(format!("{reader}|3"))
        );
        let refused = psql(&db.login_as(&reader), "DELETE FROM orders").unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
        seen.borrow_mut().push((db.version(), db.name().to_owned()));
    })
    .await;

    let seen = seen.into_inner();
    assert_eq!(
        seen.iter().map(|(version, _)| *version).collect::<Vec<_>>(),
        versions()
    );
    for (version, name) in seen {
        gone(&Database::on(version).await, &name).await;
    }
}

#[tokio::test]
async fn a_test_that_panics_leaves_nothing_either() {
    let version = versions()[0];
    let db = Database::on(version).await;
    let name = db.name().to_owned();
    db.role("reader").await;
    let (mut session, output) = stuck(&db).await;

    let test = tokio::spawn(async move {
        assert_eq!(db.value("SELECT 1").await, "2", "this is the failing test");
    });
    assert!(test.await.unwrap_err().is_panic());
    gone(&Database::on(version).await, &name).await;
    drop(output);
    assert!(!session.wait().unwrap().success(), "its session was ended");
}

/// A `psql` in the middle of a large result that nobody reads on, so the server waits to send more.
async fn stuck(db: &Database) -> (Child, BufReader<ChildStdout>) {
    let login = db.login();
    let config = postgres(&login);
    let mut child = Command::new(psql_program())
        .args([
            "--no-psqlrc",
            "-h",
            &config.host,
            "-p",
            &config.port.to_string(),
        ])
        .args(["-U", &config.role, "-d", &config.database])
        .args([
            "-c",
            "COPY (SELECT generate_series(1, 100000000)) TO STDOUT",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "1\n");
    let waits = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event = 'ClientWrite'";
    while db.value(waits).await != "1" {
        thread::sleep(Duration::from_millis(10));
    }
    (child, output)
}

#[test]
fn many_tests_at_once_do_not_meet() {
    let version = versions()[0];
    let one_test = move || {
        block_on(async {
            let db = Database::on(version).await;
            db.execute("CREATE TABLE mine (id int)").await;
            assert_eq!(db.value("SELECT count(*) FROM mine").await, "0");
            db.name().to_owned()
        })
    };
    let tests: Vec<_> = (0..24).map(|_| thread::spawn(one_test)).collect();
    let mut names: Vec<String> = tests.into_iter().map(|test| test.join().unwrap()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 24);
    block_on(async {
        let judge = Database::on(version).await;
        for name in names {
            gone(&judge, &name).await;
        }
    });
}

/// `DROP DATABASE` waits for every session of the server, and one whose rows nobody reads does not answer.
#[tokio::test]
async fn a_paused_read_of_one_test_does_not_stop_another() {
    let version = versions()[0];
    let paused = Database::on(version).await;
    let (mut session, output) = stuck(&paused).await;

    let start = Instant::now();
    let other = Database::on(version).await;
    let name = other.name().to_owned();
    drop(other);
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );

    drop((paused, output));
    session.wait().unwrap();
    gone(&Database::on(version).await, &name).await;
}

/// Not in tokio either, like a test of a screen.
fn block_on<T>(work: impl Future<Output = T>) -> T {
    struct Wakes(Thread);
    impl Wake for Wakes {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Wakes(thread::current())));
    let mut work = pin!(work);
    loop {
        if let Poll::Ready(end) = work.as_mut().poll(&mut Context::from_waker(&waker)) {
            return end;
        }
        thread::park();
    }
}

const VERSION_FOR_ANOTHER_PROCESS: &str = "TESTKIT_MAKES_A_DATABASE";

/// This program again, as another test that is running. Its first line is the name of its database.
fn another_process(version: u16) -> (Child, String) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "only_as_another_process",
            "--ignored",
            "--nocapture",
            "--quiet",
        ])
        .env(VERSION_FOR_ANOTHER_PROCESS, version.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(child.stdout.take().unwrap());
    let name = output
        .lines()
        .map(Result::unwrap)
        .find(|line| line.starts_with("tandem_test_"));
    (child, name.unwrap())
}

#[tokio::test]
#[ignore = "started by `what_a_killed_test_left_is_dropped_by_the_next_one`"]
async fn only_as_another_process() {
    let version = std::env::var(VERSION_FOR_ANOTHER_PROCESS)
        .unwrap()
        .parse()
        .unwrap();
    let db = Database::on(version).await;
    db.role("reader").await;
    println!("\n{}", db.name());
    // Until it is killed, or the process that started it is gone.
    std::io::stdin().read_line(&mut String::new()).unwrap();
}

#[tokio::test]
async fn what_a_killed_test_left_is_dropped_by_the_next_one() {
    let judge = Database::on(versions()[0]).await;
    let (mut killed, left) = another_process(judge.version());
    let (mut running, used) = another_process(judge.version());
    killed.kill().unwrap();
    killed.wait().unwrap();

    // More than one, because the server needs a moment until it has noticed the end of the killed one.
    let mut names = vec![left.clone(), used.clone()];
    let start = Instant::now();
    while exists(&judge, &left).await {
        assert!(
            start.elapsed() < Duration::from_secs(100),
            "nobody drops {left}"
        );
        let (mut next, name) = another_process(judge.version());
        next.kill().unwrap();
        next.wait().unwrap();
        names.push(name);
    }
    assert!(exists(&judge, &used).await, "it belongs to a running test");

    running.kill().unwrap();
    running.wait().unwrap();
    for name in names {
        judge
            .execute(&format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))
            .await;
        judge
            .execute(&format!("DROP ROLE IF EXISTS {name}_reader"))
            .await;
    }
}

#[tokio::test]
async fn a_wrong_statement_shows_what_the_server_says() {
    let db = Database::on(versions()[0]).await;
    let test = tokio::spawn(async move { db.execute("SELECT nothing").await });
    let message = test
        .await
        .unwrap_err()
        .into_panic()
        .downcast::<String>()
        .unwrap();
    assert!(
        message.contains("column \"nothing\" does not exist (42703)"),
        "{message}"
    );
}

#[tokio::test]
async fn the_difficult_server_lets_the_right_login_in() {
    let server = DifficultServer::take().await;
    let sql = "SELECT current_user, ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()";
    assert_eq!(psql(&server.login(), sql), Ok("shop|t".into()));
}

#[tokio::test]
async fn the_difficult_server_fails_in_every_way() {
    let server = DifficultServer::take().await;
    let mut plain = server.login();
    let SourceConfig::Postgres(config) = &mut plain.config else {
        panic!("not PostgreSQL")
    };
    config.tls = TlsMode::Off;
    let no_password = Login {
        password: None,
        ..server.login()
    };

    for (login, expected) in [
        (server.unknown_host(), "could not translate host name"),
        (server.closed_port(), "Connection refused"),
        (server.untrusted_certificate(), "certificate verify failed"),
        (
            server.certificate_for_another_host(),
            "does not match host name",
        ),
        (server.wrong_password(), "password authentication failed"),
        (
            server.unknown_database(),
            "database \"nowhere\" does not exist",
        ),
        (plain, "no encryption"),
        (no_password, "no password supplied"),
    ] {
        let error = psql(&login, "SELECT 1").unwrap_err();
        assert!(error.contains(expected), "expected {expected}: {error}");
    }
}

#[tokio::test]
async fn the_difficult_server_has_five_connections() {
    let server = DifficultServer::take().await;
    let full = server.no_free_slot().await;
    let error = psql(&server.login(), "SELECT 1").unwrap_err();
    assert!(
        error.contains("remaining connection slots are reserved"),
        "{error}"
    );
    drop(full);

    let five: Vec<_> = (0..5)
        .map(|_| {
            let login = server.login();
            thread::spawn(move || psql(&login, "SELECT 1 FROM pg_sleep(0.5)"))
        })
        .collect();
    for one in five {
        assert_eq!(one.join().unwrap(), Ok("1".into()));
    }
}

/// Each would use up the connections of the others.
#[tokio::test]
async fn one_test_at_a_time_has_the_difficult_server() {
    let server = DifficultServer::take().await;
    let next = tokio::spawn(DifficultServer::take());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!next.is_finished());
    drop(server);
    let server = next.await.unwrap();
    assert_eq!(psql(&server.login(), "SELECT 1"), Ok("1".into()));
}
