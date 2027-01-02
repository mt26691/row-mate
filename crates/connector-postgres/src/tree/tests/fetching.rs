//! What goes wrong between us and the server, and what stays behind.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tandem_connector_api::Session;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};
use tokio_postgres::error::SqlState;

use super::*;

/// The check of a domain runs while the server looks at a statement. Each type here does something else then, and is
/// used as `'{a}'::quiet[]`.
const DOMAINS: &str = r"
    CREATE FUNCTION quiet(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        RETURN length($1) > 0;
    END $$;
    CREATE DOMAIN quiet AS text CHECK (quiet(VALUE));
    CREATE FUNCTION no_printing(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        PERFORM set_config('debug_print_rewritten', 'off', true);
        RETURN true;
    END $$;
    CREATE DOMAIN no_printing AS text CHECK (no_printing(VALUE));
    CREATE FUNCTION no_notices(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        PERFORM set_config('client_min_messages', 'error', true);
        RETURN true;
    END $$;
    CREATE DOMAIN no_notices AS text CHECK (no_notices(VALUE));
    CREATE FUNCTION another_way(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        PERFORM set_config('debug_pretty_print', 'on', true);
        RETURN true;
    END $$;
    CREATE DOMAIN another_way AS text CHECK (another_way(VALUE));
    CREATE FUNCTION another_encoding(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        PERFORM set_config('client_encoding', 'GBK', true);
        RETURN true;
    END $$;
    CREATE DOMAIN another_encoding AS text CHECK (another_encoding(VALUE));
    CREATE FUNCTION forges(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        RAISE LOG 'rewritten parse tree:' USING DETAIL = '({QUERY :commandType 1 :targetList forged})';
        RETURN true;
    END $$;
    CREATE DOMAIN forges AS text CHECK (forges(VALUE));
    CREATE FUNCTION forges_alone(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        PERFORM set_config('debug_print_rewritten', 'off', true);
        RAISE LOG 'rewritten parse tree:' USING DETAIL = '({QUERY :commandType 1 :targetList forged})';
        RETURN true;
    END $$;
    CREATE DOMAIN forges_alone AS text CHECK (forges_alone(VALUE));
    CREATE FUNCTION raises(text) RETURNS bool LANGUAGE plpgsql AS $$ BEGIN
        RAISE EXCEPTION 'marker';
    END $$;
    CREATE DOMAIN raises AS text CHECK (raises(VALUE));";

/// A session that somebody has set up for a search for errors, and how a text was read long ago.
const ODD_SETTINGS: &str =
    "debug_print_rewritten=on debug_pretty_print=on client_min_messages=debug1";

/// Everything that `SET` can change, and where its value comes from.
async fn settings(session: &PostgresSession) -> BTreeMap<String, (String, String)> {
    let all = ask(session, "SELECT name, setting, source FROM pg_settings").await;
    let all = all.chunks(3);
    all.map(|one| (one[0].clone(), (one[1].clone(), one[2].clone())))
        .collect()
}

/// Everything is as before. A language that was loaded meanwhile has brought its own settings.
async fn is_as_before(
    session: &PostgresSession,
    before: &BTreeMap<String, (String, String)>,
    when: &str,
) {
    let mut now = settings(session).await;
    now.retain(|name, _| before.contains_key(name));
    assert_eq!(&now, before, "{when}");
}

/// The server wraps its lines at a blank.
fn has_column(tree: &Tree, name: &str) -> bool {
    let text = tree.text.replace('\n', " ");
    text.contains(&format!(":resname {name} "))
}

async fn role_with(db: &Database, name: &str, settings: &str) -> Login {
    let role = db.role(name).await;
    for setting in settings.split_whitespace() {
        db.execute(&format!("ALTER ROLE {role} SET {setting}"))
            .await;
    }
    db.login_as(&role)
}

fn refused<T: fmt::Debug>(tree: Result<T, NoTree>) -> Box<DbError> {
    match tree {
        Err(NoTree::Refused(said)) => said,
        other => panic!("expected an error of the server and got {other:?}"),
    }
}

/// Whether what the server said about the last one of a few statements reaches us.
async fn still_works(session: &PostgresSession) {
    let tree = look(session, "SELECT 1 AS still_works").await.unwrap();
    assert!(has_column(&tree, "still_works"));
    assert_eq!(read(&tree.text).unwrap().len(), 1);
}

#[tokio::test]
async fn without_a_transaction_nothing_goes_out() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let pid = ask(&session, "SELECT pg_backend_pid()").await.remove(0);
    let last = format!("SELECT query FROM pg_stat_activity WHERE pid = {pid}");
    let tree = fetch(&session, "SELECT 'marker'", Whose::Agent).await;
    assert!(matches!(tree, Err(NoTree::NoTransaction)), "{tree:?}");
    assert_eq!(db.value(&last).await, "SELECT pg_backend_pid()");

    // One that has failed is none either.
    ask(&session, "BEGIN").await;
    assert!(session.client.simple_query("SELECT 1/0").await.is_err());
    // The driver passes an error on before the end of its answer, which says what has become of the transaction.
    ask(&session, "").await;
    let tree = fetch(&session, "SELECT 'marker'", Whose::Agent).await;
    assert!(matches!(tree, Err(NoTree::NoTransaction)), "{tree:?}");
    assert_eq!(db.value(&last).await, "");
    ask(&session, "ROLLBACK").await;
    still_works(&session).await;
}

#[tokio::test]
async fn a_text_without_a_tree_of_its_own_is_not_known() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        for text in ["", " ", "-- nothing", ";"] {
            assert_eq!(doubt(look(&session, text).await), Doubt::NoTree, "{text}");
        }
        for (text, expected) in [
            ("SELECT 1; \0 DROP TABLE a".to_owned(), Doubt::ZeroByte),
            (format!("SELECT 1{}", " ".repeat(LONGEST)), Doubt::TooLong),
        ] {
            assert_eq!(doubt(look(&session, &text).await), expected);
        }
        still_works(&session).await;
    })
    .await;
}

#[tokio::test]
async fn an_error_of_the_server_is_passed_on_and_not_printed() {
    on_each_version(async |db| {
        db.execute(DOMAINS).await;
        let session = session(&db.login()).await;
        for (text, code) in [
            (
                "SELECT 'marker'::int",
                SqlState::INVALID_TEXT_REPRESENTATION,
            ),
            ("SELECT 1; SELECT 2", SqlState::SYNTAX_ERROR),
            ("SELECT marker", SqlState::UNDEFINED_COLUMN),
            ("SELECT '{a}'::raises[]", SqlState::RAISE_EXCEPTION),
        ] {
            let tree = look(&session, text).await;
            let printed = format!("{tree:?}");
            assert!(!printed.contains("marker"), "{printed}");
            assert_eq!(*refused(tree).code(), code, "{text}");
        }
        still_works(&session).await;
    })
    .await;
}

/// The code of somebody else that runs during the look. Each one twice, because the second time its own statements are
/// prepared already, and the server prints nothing of them.
#[tokio::test]
async fn a_function_that_runs_meanwhile_cannot_replace_the_tree() {
    on_each_version(async |db| {
        db.execute(DOMAINS).await;
        let role = db.role("agent").await;
        let session = session(&db.login_as(&role)).await;
        for time in ["first", "second"] {
            for (domain, expected) in [
                ("quiet", None),
                ("forges", None),
                ("no_printing", Some(Doubt::NoTree)),
                ("no_notices", Some(Doubt::NoTree)),
                ("forges_alone", Some(Doubt::NoTree)),
                ("another_way", Some(Doubt::Changed)),
                ("another_encoding", Some(Doubt::Changed)),
            ] {
                let text = format!("SELECT '{{a}}'::{domain}[] AS own");
                let tree = look(&session, &text).await;
                match expected {
                    Some(expected) => assert_eq!(doubt(tree), expected, "{domain}, {time}"),
                    None => {
                        let tree = tree.unwrap();
                        assert!(has_column(&tree, "own"), "{domain}, {time}");
                        assert!(!tree.text.contains("forged"), "{domain}, {time}");
                        assert_eq!(read(&tree.text).unwrap().len(), 1);
                    }
                }
            }
        }
        // The name of a column in another encoding, which the driver cannot read.
        let text = "SELECT '{a}'::another_encoding[] AS \"中é\"";
        assert_eq!(doubt(look(&session, text).await), Doubt::Changed);
        still_works(&session).await;
    })
    .await;
}

#[tokio::test]
async fn no_setting_stays_changed() {
    on_each_version(async |db| {
        db.execute(DOMAINS).await;
        let plain = db.role("plain").await;
        let odd = role_with(&db, "odd", ODD_SETTINGS).await;
        for login in [db.login(), db.login_as(&plain), odd] {
            let session = session(&login).await;
            let before = settings(&session).await;
            for end in ["COMMIT", "ROLLBACK"] {
                for text in [
                    "SELECT 1 AS own",
                    "SELECT '{a}'::another_way[], '{a}'::another_encoding[]",
                    "SELECT '{a}'::no_notices[]",
                    "SELECT wrong",
                    "",
                ] {
                    ask(&session, "BEGIN").await;
                    let tree = fetch(&session, text, Whose::Agent).await;
                    if text.ends_with("own") {
                        let tree = tree.as_ref().unwrap();
                        assert!(has_column(tree, "own"), "{login:?}");
                        assert!(read(&tree.text).is_ok());
                    }
                    if !matches!(&tree, Err(NoTree::Refused(_))) {
                        // What comes next in the transaction has its settings back already.
                        let meanwhile = settings(&session).await;
                        for (name, (value, _)) in &before {
                            assert_eq!(&meanwhile[name].0, value, "{login:?} {name} {text}");
                        }
                    }
                    ask(&session, end).await;
                    is_as_before(&session, &before, &format!("{login:?} {text} {end}")).await;
                }
            }
        }
    })
    .await;
}

/// Only what the transaction itself has changed can be lost, and it is not.
#[tokio::test]
async fn a_setting_of_the_transaction_survives() {
    let db = Database::on(19).await;
    let session = session(&db.login()).await;
    // In 19 this one is a list.
    let set = "SET LOCAL client_min_messages = 'error'; SET LOCAL log_min_messages = 'warning, walwriter:debug1'";
    ask(&session, &format!("BEGIN; {set}")).await;
    fetch(&session, "SELECT 1", Whose::Agent).await.unwrap();
    let after = settings(&session).await;
    assert_eq!(after["client_min_messages"].0, "error");
    assert_eq!(after["log_min_messages"].0, "warning, walwriter:debug1");
    ask(&session, "ROLLBACK").await;
}

/// A login cannot turn this off any more, see `connect`, but every statement can.
#[tokio::test]
async fn a_text_is_read_as_we_read_it() {
    for version in [15, 18] {
        let db = Database::on(version).await;
        let session = session(&db.login()).await;
        ask(
            &session,
            "SET standard_conforming_strings = off; SET client_encoding = 'LATIN1'",
        )
        .await;
        let tree = look(&session, r"SELECT '\' AS one, 'é' AS é")
            .await
            .unwrap();
        let tree = read(&tree.text).unwrap();
        let Some(Value::List(targets)) = tree[0].get(Label::targetList) else {
            panic!()
        };
        assert_eq!(targets.len(), 2);
        let Value::Node(target) = &targets[1] else {
            panic!()
        };
        assert!(matches!(target.get(Label::resname), Some(Value::Word("é"))));
    }
}

#[tokio::test]
async fn what_was_looked_at_cannot_change_until_the_end() {
    on_each_version(async |db| {
        db.execute(
            "CREATE TABLE a (id int);
             CREATE VIEW v AS SELECT id FROM a",
        )
        .await;
        let (ours, other) = (session(&db.login()).await, session(&db.login()).await);
        let set = "SET lock_timeout = '200ms'; SET default_transaction_read_only = off";
        ask(&other, set).await;
        let changes = [
            "ALTER TABLE a ADD b int",
            "CREATE OR REPLACE VIEW v AS SELECT id + 1 AS id FROM a",
        ];
        ask(&ours, "BEGIN READ ONLY").await;
        fetch(&ours, "SELECT * FROM v", Whose::Agent).await.unwrap();
        for change in changes {
            let end = other.client.simple_query(change).await.unwrap_err();
            assert_eq!(end.code(), Some(&SqlState::LOCK_NOT_AVAILABLE), "{change}");
        }
        ask(&ours, "ROLLBACK").await;
        for change in changes {
            ask(&other, change).await;
        }
    })
    .await;
}

/// What the server of this version has written into its log since then.
struct ServerLog(File);

impl ServerLog {
    fn of(db: &Database) -> Self {
        let folder = std::env::var_os("TANDEM_DEV").map_or("/opt/tandem-dev".into(), PathBuf::from);
        let path = folder.join(format!("run/{}.log", db.version()));
        let mut file =
            File::open(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        file.seek(SeekFrom::End(0)).unwrap();
        Self(file)
    }

    fn has(&mut self, text: &str) -> bool {
        let mut new = Vec::new();
        self.0.read_to_end(&mut new).unwrap();
        String::from_utf8_lossy(&new).contains(text)
    }
}

#[tokio::test]
async fn whoever_may_prevent_it_leaves_no_tree_in_the_log_of_the_server() {
    on_each_version(async |db| {
        let role = db.role("agent").await;
        // Nobody else writes that.
        let marker = format!("marker_{}", db.name());
        let text = format!("SELECT 1 AS {marker}");

        let admin = session(&db.login()).await;
        let agent = session(&db.login_as(&role)).await;
        let mut log = ServerLog::of(&db);
        look(&admin, &text).await.unwrap();
        assert!(!log.has(&marker));

        // So the log is the right one, and would show it.
        look(&agent, &text).await.unwrap();
        assert!(log.has(&marker));

        // The right belongs to the whole server, and nobody can drop a role that has it.
        db.execute(&format!(
            "GRANT SET ON PARAMETER log_min_messages TO {role}"
        ))
        .await;
        let tree = look(&agent, &text).await;
        db.execute(&format!(
            "REVOKE SET ON PARAMETER log_min_messages FROM {role}"
        ))
        .await;
        tree.unwrap();
        assert!(!log.has(&marker));
    })
    .await;
}

/// Two ways to get a hundred million bytes out of a short text. The server has no limit for the tree.
const WIDE: &str = "
    CREATE FUNCTION wide() RETURNS text LANGUAGE sql AS
        'SELECT string_agg(format(''column_number_%s int'', n), '','') FROM generate_series(0, 1499) AS n';
    DO $$ BEGIN EXECUTE format('CREATE TABLE wide (%s)', wide()); END $$;
    CREATE VIEW wide_view AS SELECT * FROM wide";

fn huge() -> [String; 2] {
    let views: Vec<_> = (0..200).map(|n| format!("wide_view v{n}")).collect();
    [
        format!("SELECT 1 FROM {}", views.join(",")),
        format!("SELECT 1 IN ({}1)", "1,".repeat(500_000)),
    ]
}

#[tokio::test]
async fn a_tree_that_is_too_long_is_not_known_and_the_transaction_goes_on() {
    on_each_version(async |db| {
        db.execute(WIDE).await;
        let session = session(&db.login()).await;
        // Long, but still something that a person may have pasted.
        let text = format!("SELECT 1 IN ({}1)", "1,".repeat(100_000));
        let tree = look(&session, &text).await.unwrap();
        assert!(tree.text.len() > 15_000_000);
        assert_eq!(read(&tree.text).unwrap().len(), 1);

        let mark = "BEGIN; SELECT pg_advisory_xact_lock(1); SELECT txid_current()";
        let transaction = ask(&session, mark).await.pop();
        for text in huge() {
            assert!(text.len() < LONGEST);
            for whose in [Whose::Agent, Whose::Human] {
                let start = Instant::now();
                assert_eq!(doubt(fetch(&session, &text, whose).await), Doubt::TooLong);
                println!("PostgreSQL {}: {:?}", db.version(), start.elapsed());
            }
            let still = ask(&session, "SELECT txid_current()").await.pop();
            assert_eq!(still, transaction);
        }
        ask(&session, "ROLLBACK").await;
        still_works(&session).await;
    })
    .await;
}

/// A server that is far away. Everything from it comes at this pace.
async fn slowly(login: &Login, bytes: usize, every: Duration) -> Login {
    let mut login = login.clone();
    let SourceConfig::Postgres(config) = &mut login.config else {
        panic!("not PostgreSQL")
    };
    let server = (config.host.clone(), config.port);
    let gate = TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.port = gate.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((ours, _)) = gate.accept().await {
            let theirs = TcpStream::connect(&server).await.unwrap();
            let (mut from_us, mut to_us) = ours.into_split();
            let (mut from_server, mut to_server) = theirs.into_split();
            tokio::spawn(async move { tokio::io::copy(&mut from_us, &mut to_server).await });
            tokio::spawn(async move {
                let mut piece = vec![0; bytes];
                while let Ok(read @ 1..) = from_server.read(&mut piece).await {
                    if to_us.write_all(&piece[..read]).await.is_err() {
                        return;
                    }
                    if read > 1_000 {
                        sleep(every).await;
                    }
                }
            });
        }
    });
    login
}

#[tokio::test]
async fn an_agent_hangs_up_where_waiting_costs_more_and_a_human_never_does() {
    on_each_version(async |db| {
        db.execute(WIDE).await;
        // About 60 MB in a second at most.
        let login = slowly(&db.login(), 64 << 10, Duration::from_millis(1)).await;
        let [text, _] = huge();
        let (agent, human) = (session(&login).await, session(&login).await);
        let pid = ask(&agent, "SELECT pg_backend_pid()").await.remove(0);
        ask(&agent, "BEGIN READ ONLY").await;
        let start = Instant::now();
        let tree = fetch(&agent, &text, Whose::Agent).await;
        println!(
            "PostgreSQL {}: {:?} for the agent",
            db.version(),
            start.elapsed()
        );
        assert!(matches!(tree, Err(NoTree::HungUp)), "{tree:?}");
        assert!(agent.client.is_closed() && !agent.is_ready());
        // The server notices at once.
        let pids = format!("SELECT count(*) FROM pg_stat_activity WHERE pid = {pid}");
        let hung_up = Instant::now();
        while db.value(&pids).await != "0" {
            assert!(hung_up.elapsed() < Duration::from_secs(2));
        }

        let start = Instant::now();
        assert_eq!(
            doubt({
                ask(&human, "BEGIN READ ONLY").await;
                fetch(&human, &text, Whose::Human).await
            }),
            Doubt::TooLong
        );
        assert!(start.elapsed() > WORTH);
        println!(
            "PostgreSQL {}: {:?} for the human",
            db.version(),
            start.elapsed()
        );
        ask(&human, "ROLLBACK").await;
        still_works(&human).await;
    })
    .await;
}

#[tokio::test]
async fn a_cancel_ends_a_look_that_waits() {
    on_each_version(async |db| {
        db.execute("CREATE TABLE a (id int)").await;
        let (ours, other) = (session(&db.login()).await, session(&db.login()).await);
        let before = settings(&ours).await;
        ask(&other, "BEGIN; LOCK a").await;
        ask(&ours, "BEGIN READ ONLY").await;
        let turn = ours.turn().await;
        let (tree, ()) = tokio::join!(fetch(&ours, "SELECT * FROM a", Whose::Agent), async {
            sleep(Duration::from_millis(200)).await;
            ours.cancel().await;
        });
        drop(turn);
        assert_eq!(*refused(tree).code(), SqlState::QUERY_CANCELED);
        ask(&ours, "ROLLBACK").await;
        is_as_before(&ours, &before, "after a cancel").await;
        ask(&other, "ROLLBACK").await;
        still_works(&ours).await;
    })
    .await;
}

#[tokio::test]
async fn nobody_waits_for_a_session_that_is_gone() {
    let db = Database::on(18).await;
    db.execute("CREATE TABLE a (id int)").await;
    let (ours, other) = (session(&db.login()).await, session(&db.login()).await);
    let pid = ask(&ours, "SELECT pg_backend_pid()").await.remove(0);
    ask(&other, "BEGIN; LOCK a").await;
    ask(&ours, "BEGIN").await;
    let (tree, _) = tokio::join!(fetch(&ours, "SELECT * FROM a", Whose::Agent), async {
        sleep(Duration::from_millis(200)).await;
        ask(&other, &format!("SELECT pg_terminate_backend({pid})")).await
    });
    assert!(matches!(tree, Err(NoTree::Lost)), "{tree:?}");
}

/// What the server printed for a look that nobody waited for belongs to no other.
#[tokio::test]
async fn a_look_that_was_given_up_leaves_nothing_to_the_next() {
    let db = Database::on(18).await;
    db.execute("CREATE TABLE a (given_up int)").await;
    let (ours, other) = (session(&db.login()).await, session(&db.login()).await);
    let before = settings(&ours).await;
    ask(&other, "BEGIN; LOCK a").await;
    ask(&ours, "BEGIN").await;
    let look = fetch(&ours, "SELECT * FROM a", Whose::Agent);
    assert!(timeout(Duration::from_millis(200), look).await.is_err());
    ask(&other, "ROLLBACK").await;
    ask(&ours, "ROLLBACK").await;
    // The server has printed it by now.
    assert!(ours.notices.0.lock().unwrap().is_none());
    is_as_before(&ours, &before, "after it was given up").await;
    still_works(&ours).await;
}

#[tokio::test]
async fn the_types_of_the_columns_come_along() {
    let db = Database::on(18).await;
    db.execute("CREATE TYPE mood AS ENUM ('fine'); CREATE DOMAIN code AS varchar(3)")
        .await;
    let session = session(&db.login()).await;
    let mood = db
        .value("SELECT 'mood'::regtype::oid")
        .await
        .parse()
        .unwrap();
    let tree = look(&session, "SELECT 1, 'fine'::mood, 'a'::code").await;
    assert_eq!(tree.unwrap().types, [23, mood, 1043]);
    let tree = look(&session, "CREATE TABLE a (id int)").await;
    assert!(tree.unwrap().types.is_empty());
}
