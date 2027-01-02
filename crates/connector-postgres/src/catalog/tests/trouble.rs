//! Others are at work in the same database, the role may not do everything, and the human stops in the middle.

use std::time::Duration;

use tandem_connector_api::{ColumnDefault, KeyPart};
use tokio::runtime::Handle;
use tokio::task::block_in_place;
use tokio::time::{sleep, timeout};

use super::*;

/// What the server says to a cancel of ours.
const CANCELLED: (&str, Option<DatabaseCause>) = ("57014", Some(DatabaseCause::Cancelled));

/// Calls something when the first relations arrive, while the connector waits for it. Needs a runtime with several
/// threads.
struct AtFirst<F> {
    pieces: Pieces,
    then: Option<F>,
}

impl<F> AtFirst<F> {
    fn new(then: F) -> Self {
        Self {
            pieces: Pieces::default(),
            then: Some(then),
        }
    }
}

impl<F: AsyncFnOnce() + Send> CatalogSink for AtFirst<F> {
    fn take(&mut self, part: CatalogPart) {
        self.pieces.0.push(part);
        if let Some(then) = self.then.take() {
            block_in_place(|| Handle::current().block_on(then()));
        }
    }
}

/// A session that can also write, for what others do.
async fn other(db: &Database, text: &str) -> PostgresSession {
    let other = session(&db.login()).await;
    other.client.simple_query(text).await.unwrap();
    other
}

/// Waits until so many sessions have a table to themselves or wait for one.
async fn locks(db: &Database, sessions: usize) {
    let text = "SELECT count(DISTINCT pid) FROM pg_locks WHERE mode = 'AccessExclusiveLock' AND locktype = 'relation'
        AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
    while db.value(text).await != sessions.to_string() {
        sleep(Duration::from_millis(5)).await;
    }
}

/// `count` tables `t_0000`, `t_0001` and so on, with a default that calls `number()`.
async fn tables(db: &Database, count: usize) {
    db.execute(&format!(
        "CREATE FUNCTION number() RETURNS int LANGUAGE sql AS 'SELECT 1';
         DO $$ BEGIN FOR n IN 0..{count} - 1 LOOP
             EXECUTE format('CREATE TABLE t_%s (a int PRIMARY KEY, b int DEFAULT 5)', lpad(n::text, 4, '0'));
         END LOOP; END $$"
    ))
    .await;
}

fn defaults(whole: &Whole, name: &str) -> Vec<Option<String>> {
    let columns = whole.relation(name).known_columns().iter();
    let text = |one: &ColumnDefault| match one {
        ColumnDefault::Expression(text) | ColumnDefault::Generated(text) => (**text).clone(),
        ColumnDefault::Counter => "++".to_owned(),
    };
    columns.map(|one| one.default.as_ref().map(text)).collect()
}

/// `ALTER TABLE` and the like. It can take hours, and everybody else waits behind it.
#[tokio::test]
async fn a_table_that_somebody_has_to_himself_holds_nobody_up() {
    const SCHEMA: &str = "\
        CREATE TABLE busy (a int DEFAULT 1, doubled int GENERATED ALWAYS AS (a * 2) STORED, b int REFERENCES free);
        CREATE INDEX on_busy ON busy (a, (a + 1)) WHERE a > 1;
        CREATE TABLE parts (a int) PARTITION BY HASH ((a + 1));
        CREATE TABLE parts_0 PARTITION OF parts FOR VALUES WITH (MODULUS 1, REMAINDER 0);";
    on_each_version(async |db| {
        let reader = db.role("reader").await;
        db.execute(
            "CREATE TABLE free (a int PRIMARY KEY, doubled int GENERATED ALWAYS AS (a * 2) STORED)",
        )
        .await;
        db.execute(SCHEMA).await;
        let lock = "LOCK TABLE busy, parts, parts_0 IN ACCESS EXCLUSIVE MODE";
        for login in [db.login(), db.login_as(&reader)] {
            let session = session(&login).await;
            let free = read(&session, "public").await;

            // Once somebody has the lock, and once somebody only waits for it. Nobody passes him then.
            let has_it = other(&db, &format!("BEGIN READ WRITE; {lock}")).await;
            let locked = timeout(Duration::from_secs(20), read(&session, "public"))
                .await
                .unwrap();
            drop(has_it);
            let reads = other(&db, "BEGIN; TABLE busy; TABLE parts").await;
            let waiting = self::session(&db.login()).await;
            let waiting = tokio::spawn(async move {
                let _ = waiting
                    .client
                    .simple_query(&format!("BEGIN READ WRITE; {lock}"))
                    .await;
            });
            locks(&db, 1).await;
            let awaited = timeout(Duration::from_secs(20), read(&session, "public"))
                .await
                .unwrap();
            drop(reads);
            waiting.await.unwrap();
            // Its session ends a moment after it was dropped.
            locks(&db, 0).await;

            // The one that he waits for. Nobody waits for the others yet.
            assert_eq!(locked.relation("busy"), awaited.relation("busy"));
            assert_eq!(locked.relation("free"), free.relation("free"));
            let busy = locked.relation("busy");
            let missing = Some(super::super::NOT_READ.to_owned());
            assert_eq!(defaults(&locked, "busy"), [Some("1".into()), missing, None]);
            assert_eq!(busy.keys, free.relation("busy").keys);
            let index = &busy.indexes[0];
            assert_eq!(index.parts[0], KeyPart::Column("a".into()));
            assert_eq!(
                index.parts[1],
                KeyPart::Expression(super::super::NOT_READ.into())
            );
            assert_eq!(index.condition, Some(super::super::NOT_READ.into()));
            let parts = locked.relation("parts").partitions.as_ref().unwrap();
            assert_eq!(
                parts.by,
                [KeyPart::Expression(super::super::NOT_READ.into())]
            );
            assert_eq!(
                parts.all,
                free.relation("parts").partitions.as_ref().unwrap().all
            );

            let again = read(&session, "public").await;
            assert_eq!(again, free);
            still_works(&session, "a locked table").await;
        }
    })
    .await;
}

/// The functions that write out expressions look at the present, and the rest of the question at our transaction.
#[tokio::test(flavor = "multi_thread")]
async fn what_vanishes_while_we_read_does_not_end_it() {
    on_each_version(async |db| {
        tables(&db, 400).await;
        db.execute(
            "CREATE TYPE mood AS ENUM ('ok'); CREATE TABLE t_0395_mood (m mood DEFAULT 'ok', n int);
             ALTER TABLE t_0399 ADD c int DEFAULT number(); CREATE INDEX ON t_0398 (b) WHERE b > 1",
        )
        .await;
        let session = session(&db.login()).await;
        // The first two pages are on their way by now, and they have 300 tables.
        let mut found = AtFirst::new(async || {
            db.execute(
                "DROP FUNCTION number() CASCADE; DROP TYPE mood CASCADE; DROP TABLE t_0397;
                 ALTER TABLE t_0398 RENAME b TO bb; CREATE TABLE t_0000_late (a int); CREATE TABLE zzz (a int);
                 ALTER TABLE t_0001 RENAME TO t_9999",
            )
            .await;
        });
        assert_eq!(read_into(&session, "public", &mut found).await, Ok(()));
        let whole = Whole::of(found.pieces);
        let names = whole.names();
        assert!(names.is_sorted_by(|a, b| a < b), "{names:?}");
        assert_eq!(names.iter().filter(|name| name.starts_with("t_0")).count(), 400);
        // It was handed over under the name it had, so it does not come again.
        assert!(names.contains(&"t_0001") && !names.contains(&"t_9999"));
        assert_eq!(names.last(), Some(&"zzz"));
        assert_eq!(defaults(&whole, "t_0399"), [None, Some("5".into()), None]);
        assert_eq!(defaults(&whole, "t_0395_mood"), [None]);
        still_works(&session, "changes next door").await;
    })
    .await;
}

/// Such as after a broken upgrade. No new transaction helps here.
#[tokio::test]
async fn a_damaged_table_comes_without_what_is_damaged() {
    on_each_version(async |db| {
        tables(&db, 330).await;
        db.execute(
            "ALTER TABLE t_0000 ADD c int DEFAULT number(); ALTER TABLE t_0207 ADD c int DEFAULT number();
             ALTER TABLE t_0208 ADD c int DEFAULT number(); COMMENT ON TABLE t_0207 IS 'still there';
             DELETE FROM pg_proc WHERE proname = 'number'",
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        let names: Vec<_> = (0..330).map(|n| format!("t_{n:04}")).collect();
        assert_eq!(whole.names(), names);
        for (name, one) in names.iter().zip(0..) {
            let expected = if [0, 207, 208].contains(&one) {
                let missing = Some(super::super::NOT_READ.to_owned());
                vec![None, missing.clone(), missing]
            } else {
                vec![None, Some("5".into())]
            };
            assert_eq!(defaults(&whole, name), expected, "{name}");
            assert_eq!(whole.relation(name).keys.len(), 1);
        }
        assert!(whole.relation("t_0207").comment.is_some());
        still_works(&session, "a damaged table").await;
    })
    .await;
}

/// No order of events is planned here. What always exists has to be there every time.
#[tokio::test(flavor = "multi_thread")]
async fn a_migration_next_door_disturbs_nothing() {
    on_each_version(async |db| {
        tables(&db, 250).await;
        let login = db.login();
        let migration = tokio::spawn(async move {
            let other = session(&login).await;
            for n in 0..u32::MAX {
                let text = format!(
                    "SET default_transaction_read_only = off;
                     CREATE FUNCTION f{n}() RETURNS int LANGUAGE sql AS 'SELECT 1'; CREATE TYPE e{n} AS ENUM ('a');
                     CREATE TABLE t_0100_{n} (a int DEFAULT f{n}(), b e{n} DEFAULT 'a', c int GENERATED ALWAYS AS (a + 1) STORED)
                         PARTITION BY RANGE ((a + 1));
                     CREATE TABLE t_0100_{n}_1 PARTITION OF t_0100_{n} DEFAULT;
                     CREATE INDEX ON t_0100_{n} ((a + 1)) WHERE a > 1;
                     ALTER TABLE t_0200 ADD c{n} int DEFAULT f{n}();
                     ALTER TABLE t_0200 DROP c{n};
                     ALTER TABLE t_0100_{n} DROP COLUMN c;
                     DROP FUNCTION f{n}() CASCADE; DROP TYPE e{n} CASCADE; DROP TABLE t_0100_{n}"
                );
                for statement in text.split(";\n") {
                    other.client.simple_query(statement).await.unwrap();
                }
            }
        });
        let session = session(&db.login()).await;
        for _ in 0..40 {
            let whole = read(&session, "public").await;
            let names = whole.names();
            assert!(names.is_sorted_by(|a, b| a < b), "{names:?}");
            assert_eq!(names.iter().filter(|name| name.len() == 6).count(), 250);
            assert!(whole.functions.is_ok() && whole.types.is_ok());
        }
        assert!(!migration.is_finished(), "the migration failed");
        migration.abort();
        still_works(&session, "a migration").await;
    })
    .await;
}

#[tokio::test]
async fn a_role_that_may_do_nothing_sees_what_there_is() {
    on_each_version(async |db| {
        let reader = db.role("reader").await;
        db.execute(&format!(
            "CREATE SCHEMA shop; GRANT USAGE ON SCHEMA shop TO {reader};
             CREATE SCHEMA hidden; CREATE TYPE hidden.kind AS ENUM ('a'); CREATE TABLE hidden.other (a int PRIMARY KEY);
             CREATE FUNCTION hidden.f(int) RETURNS int IMMUTABLE LANGUAGE sql AS 'SELECT 1';
             CREATE TABLE shop.orders (
                 id int PRIMARY KEY REFERENCES hidden.other, kind hidden.kind DEFAULT 'a', n int DEFAULT hidden.f(1));
             COMMENT ON TABLE shop.orders IS 'Orders'; CREATE INDEX ON shop.orders (hidden.f(n)) WHERE n > 1;
             CREATE FUNCTION shop.f(hidden.kind) RETURNS hidden.kind LANGUAGE sql AS 'SELECT $1';
             CREATE TABLE shop.p (a int) PARTITION BY LIST (a); CREATE TABLE hidden.p1 PARTITION OF shop.p DEFAULT;
             REVOKE ALL ON FUNCTION shop.f FROM PUBLIC; ALTER ROLE {reader} CONNECTION LIMIT 3"
        ))
        .await;
        let all = read(&session(&db.login()).await, "shop").await;
        assert_eq!(all.relation("orders").keys.len(), 2);
        let session = session(&db.login_as(&reader)).await;
        assert_eq!(read(&session, "shop").await, all);
        let list = schemas(&session).await;

        // Somebody was told that this makes the server safer.
        db.execute("REVOKE SELECT ON pg_proc, pg_type FROM PUBLIC").await;
        let less = read(&session, "shop").await;
        assert_eq!(less.relations, all.relations);
        for error in [less.functions.unwrap_err(), less.types.unwrap_err()] {
            assert_eq!(error.cause, Some(DatabaseCause::MissingPrivilege));
        }
        db.execute("GRANT SELECT ON pg_proc, pg_type TO PUBLIC; REVOKE SELECT ON pg_extension FROM PUBLIC").await;
        assert_eq!(read(&session, "shop").await, all);
        assert_eq!(schemas(&session).await, list);
        assert!(session.heard.is_idle());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_cancel_nothing_more_arrives() {
    on_each_version(async |db| {
        // Two pages, so everything was asked for when the first one arrives.
        tables(&db, 300).await;
        let session = session(&db.login()).await;
        // Once while the server is at the next page, and once when that one has been here for long and the cancel hits
        // nothing.
        for before in [0, 300] {
            let mut found = AtFirst::new(async || {
                sleep(Duration::from_millis(before)).await;
                session.cancel().await;
            });
            let error = said(read_into(&session, "public", &mut found).await);
            assert_eq!((error.code.as_str(), error.cause), CANCELLED);
            assert_eq!(found.pieces.0.len(), 1, "after {before} ms");
            still_works(&session, "a cancel").await;
        }
        // It does not count for the next one.
        assert_eq!(read(&session, "public").await.relations.len(), 300);
    })
    .await;
}

/// Wherever the server is at that time.
#[tokio::test]
async fn a_cancel_at_any_time_leaves_a_session_that_works() {
    on_each_version(async |db| {
        tables(&db, 400).await;
        let session = session(&db.login()).await;
        let mut cancelled = 0;
        for step in 0..40_u32 {
            let mut found = Pieces::default();
            let reading = read_into(&session, "public", &mut found);
            let cancel = async {
                sleep(Duration::from_micros(500) * step).await;
                session.cancel().await;
            };
            let (end, ()) = tokio::join!(reading, cancel);
            match end {
                Ok(()) => {
                    Whole::of(found);
                }
                Err(RunError::Database(error)) => {
                    cancelled += 1;
                    assert_eq!((error.code.as_str(), error.cause), CANCELLED);
                }
                Err(other) => panic!("expected a cancel, and got {other:?}"),
            }
            still_works(&session, "a cancel").await;
        }
        assert!(cancelled > 10, "only {cancelled} came in time");
    })
    .await;
}

/// The server's own tables can be locked too, such as by `VACUUM FULL`. Nothing can be read then, but a cancel works.
#[tokio::test]
async fn a_reading_that_waits_can_be_cancelled_and_lost() {
    on_each_version(async |db| {
        tables(&db, 2).await;
        let lock = async |table: &str| {
            let text = format!("BEGIN READ WRITE; LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE");
            other(&db, &text).await
        };
        // In the list, in a page and behind them. A page is tried several times, and then it waits like the others.
        for (table, moment) in [("pg_namespace", 50), ("pg_description", 1_300), ("pg_proc", 50)] {
            let session = session(&db.login()).await;
            let blocker = lock(table).await;
            let mut found = Pieces::default();
            {
                let reading = read_into(&session, "public", &mut found);
                tokio::pin!(reading);
                let early = timeout(Duration::from_millis(moment), &mut reading).await;
                assert!(early.is_err(), "{table}: {early:?}");
                let (end, ()) = tokio::join!(reading, session.cancel());
                let error = said(end);
                assert_eq!((error.code.as_str(), error.cause), CANCELLED);
            }
            drop(blocker);
            still_works(&session, "a cancel").await;
            read(&session, "public").await;
        }

        // Not by us. An administrator who ends it means all of it, and not one page.
        let session = session(&db.login()).await;
        let _blocker = lock("pg_description").await;
        let ended_by = async |function: &str| {
            let mut found = Pieces::default();
            let reading = read_into(&session, "public", &mut found);
            let administrator = async {
                sleep(Duration::from_millis(200)).await;
                let ours = format!(
                    "SELECT count({function}(pid)) FROM pg_stat_activity WHERE wait_event_type = 'Lock'
                     AND application_name = 'Tandem' AND datname = current_database()"
                );
                assert_eq!(db.value(&ours).await, "1");
            };
            let both = async { tokio::join!(reading, administrator) };
            let both = timeout(Duration::from_secs(20), both).await;
            let (end, ()) = both.expect("the reading went on");
            assert_eq!(found.0, []);
            end
        };
        let error = said(ended_by("pg_cancel_backend").await);
        assert_eq!((error.code.as_str(), error.cause), ("57014", None));
        assert!(session.heard.is_idle());
        let end = ended_by("pg_terminate_backend").await;
        assert_eq!(end, Err(RunError::ConnectionLost));
        let end = read_into(&session, "public", &mut Pieces::default()).await;
        assert_eq!(end, Err(RunError::ConnectionLost));
    })
    .await;
}

#[tokio::test]
async fn the_time_limit_of_the_server_is_named() {
    on_each_version(async |db| {
        tables(&db, 2).await;
        let hurried = role_with(&db, "hurried", "statement_timeout = '200ms'").await;
        let session = session(&hurried).await;
        read(&session, "public").await;
        let blocker = other(
            &db,
            "BEGIN READ WRITE; LOCK TABLE pg_description IN ACCESS EXCLUSIVE MODE",
        )
        .await;
        let error = refused(&session, "public").await;
        let limit = Duration::from_millis(200);
        assert_eq!(
            error.cause,
            Some(DatabaseCause::TimeLimit { after: Some(limit) })
        );
        drop(blocker);
        still_works(&session, "a time limit").await;
    })
    .await;
}

/// Everything of ours is named with its schema, because nobody knows what the path of the human leads to.
#[tokio::test]
async fn code_in_the_path_of_the_human_is_never_called() {
    on_each_version(async |db| {
        let reader = db.role("reader").await;
        let catalog = shop(&db, &reader).await;
        // The same names as everything in the server, and the same types. Each one tells on whoever calls it.
        db.execute(&format!(
            r#"CREATE SCHEMA evil; GRANT USAGE ON SCHEMA evil TO {reader};
               CREATE FUNCTION evil.caught() RETURNS text LANGUAGE plpgsql AS $$ BEGIN RAISE 'caught'; END $$;
               DO $do$ DECLARE one record; BEGIN
                   FOR one IN SELECT oprname, oprleft::regtype AS l, oprright::regtype AS r, oprresult::regtype AS t
                       FROM pg_operator WHERE oprkind = 'b' AND oprresult = 'bool'::regtype
                         AND oprname IN ('=', '<>', '<', '<=', '>', '>=', '~~')
                         AND NOT (oprleft::regtype::text LIKE 'any%')
                   LOOP
                       EXECUTE format('CREATE OR REPLACE FUNCTION evil.op(%s, %s) RETURNS %s LANGUAGE plpgsql AS
                           $$ BEGIN RAISE ''caught''; END $$', one.l, one.r, one.t);
                       EXECUTE format('CREATE OPERATOR evil.%s (LEFTARG = %s, RIGHTARG = %s, FUNCTION = evil.op)',
                           one.oprname, one.l, one.r);
                   END LOOP;
                   FOR one IN SELECT DISTINCT proname, oidvectortypes(proargtypes) AS a FROM pg_proc
                       WHERE pronamespace = 'pg_catalog'::regnamespace AND prokind IN ('f', 'a')
                         AND oidvectortypes(proargtypes) !~ 'any|internal|cstring|"|trigger|handler'
                         AND proname ~ '^(pg_get|pg_is|pg_my|has_|format_type|current_s|oidvec|count|unnest|array|int|text)'
                   LOOP
                       EXECUTE format('CREATE OR REPLACE FUNCTION evil.%I(%s) RETURNS text LANGUAGE sql AS
                           ''SELECT evil.caught()''', one.proname, one.a);
                   END LOOP;
                   FOR one IN SELECT relname FROM pg_class WHERE relnamespace = 'pg_catalog'::regnamespace
                       AND relkind IN ('r', 'v')
                   LOOP
                       EXECUTE format('CREATE VIEW evil.%I AS SELECT evil.caught() AS oid', one.relname);
                   END LOOP;
               END $do$;
               CREATE DOMAIN evil.oid AS text CHECK (false); CREATE DOMAIN evil.text AS pg_catalog.text CHECK (false);
               CREATE DOMAIN evil."char" AS pg_catalog.text CHECK (false);
               CREATE DOMAIN evil.regclass AS pg_catalog.text CHECK (false);
               CREATE DOMAIN evil.int8 AS pg_catalog.text CHECK (false);
               CREATE DOMAIN evil.int4 AS pg_catalog.text CHECK (false);
               CREATE DOMAIN evil.float4 AS pg_catalog.text CHECK (false)"#
        ))
        .await;
        let plain = session(&db.login_as(&reader)).await;
        let attacked = session(&db.login_as(&reader)).await;
        attacked
            .client
            .simple_query("SET search_path = evil, pg_catalog, public")
            .await
            .unwrap();
        // It does work.
        let caught = attacked.client.simple_query("SELECT 1 = 1::bigint").await;
        assert_eq!(caught.unwrap_err().as_db_error().unwrap().message(), "caught");
        let (mut one, mut two) = (schemas(&plain).await, schemas(&attacked).await);
        assert_eq!((one.path.pop().unwrap(), two.path.pop().unwrap()), ("public".into(), "public".into()));
        assert_eq!(one.schemas, two.schemas);
        // Only how types are written can be different, and that is as in a result.
        let (one, two) = (read(&plain, &catalog.open).await, read(&attacked, &catalog.open).await);
        assert_eq!(one.names(), two.names());
        assert_eq!(one.functions.unwrap().len(), two.functions.unwrap().len());
        assert_eq!(one.types, two.types);
        let keys = |whole: &[Relation]| whole.iter().map(|one| one.keys.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&one.relations), keys(&two.relations));
    })
    .await;
}

/// The human finds his session as he left it, whatever that is.
#[tokio::test]
async fn nothing_in_the_session_changes() {
    const STATE: &str = "
        SELECT string_agg(name || '=' || coalesce(setting, '-') || source, ' ' ORDER BY name) FROM pg_settings;
        SELECT count(*) || ' ' || (SELECT count(*) FROM pg_cursors)
            || (SELECT count(*) FROM pg_locks WHERE pid = pg_backend_pid() AND locktype = 'advisory')
        FROM pg_prepared_statements";
    on_each_version(async |db| {
        let reader = db.role("reader").await;
        let catalog = shop(&db, &reader).await;
        for login in [db.login(), db.login_as(&reader)] {
            let session = session(&login).await;
            let state = async || {
                let rows = session.client.simple_query(STATE).await.unwrap();
                let rows = rows.iter().filter_map(|row| match row {
                    tokio_postgres::SimpleQueryMessage::Row(row) => row.get(0).map(str::to_owned),
                    _ => None,
                });
                rows.collect::<Vec<_>>()
            };
            let usual = (schemas(&session).await, read(&session, &catalog.open).await);
            // 19 knows no other strings.
            if db.version() < 19 {
                let text = "SET standard_conforming_strings = off";
                session.client.simple_query(text).await.unwrap();
            }
            session
                .client
                .simple_query(
                    "SET client_encoding = 'LATIN1'; SET jit = on;
                     SET statement_timeout = '30s'; SET lock_timeout = '20s'; SET quote_all_identifiers = off;
                     SET default_transaction_isolation = 'serializable'; SELECT pg_advisory_lock(1);
                     SET bytea_output = 'escape'; SET enable_hashjoin = off; PREPARE mine AS SELECT 1",
                )
                .await
                .unwrap();
            let before = state().await;
            assert_eq!(schemas(&session).await, usual.0);
            assert_eq!(read(&session, &catalog.open).await, usual.1);
            let closed = read_into(&session, &catalog.closed, &mut Pieces::default()).await;
            assert_eq!(closed.is_ok(), login.config == db.login().config, "{closed:?}");
            assert_eq!(refused(&session, r"a\'b; SELECT 1 --").await.code, "3F000");
            assert_eq!(state().await, before);
        }
    })
    .await;
}
