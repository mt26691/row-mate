use std::time::{Duration, Instant};

use tandem_connector_api::{Answer, Language, QuickLook, StatementClass, TransactionStep};

use super::PostgresLanguage;
use crate::language::parser;

fn look(statement: &str) -> QuickLook {
    PostgresLanguage.quick_look(statement)
}

#[track_caller]
fn all_are(class: StatementClass, statements: &[&str]) {
    for statement in statements {
        assert_eq!(look(statement).class, class, "{statement}");
    }
}

#[track_caller]
fn missing_where(answer: Answer, statements: &[&str]) {
    for statement in statements {
        assert_eq!(look(statement).missing_where, answer, "{statement}");
    }
}

/// The list is the one that matters most: none of these may pass for a read.
#[test]
fn what_leaves_doubt_is_not_a_read() {
    all_are(
        StatementClass::Unknown,
        &[
            "SELECT my_function()",
            "SELECT count(*) FROM orders",
            "SELECT 1 WHERE EXISTS (SELECT FROM wipe())",
            "SELECT * FROM wipe()",
            "SELECT * FROM ROWS FROM (wipe())",
            "SELECT * FROM a JOIN b ON check_it(a.id)",
            "SELECT a FROM t ORDER BY wipe()",
            "SELECT a FROM t LIMIT wipe()",
            "SELECT a, rank() OVER (ORDER BY a) FROM t",
            "SELECT (ARRAY[wipe()])[1]",
            "SELECT CASE WHEN true THEN wipe() END",
            "VALUES (1), (wipe())",
            "SELECT 1 UNION SELECT wipe()",
            "WITH a AS (SELECT wipe()) SELECT 1",
            "SELECT * FROM t FOR UPDATE",
            "SELECT * FROM t FOR KEY SHARE",
            "SELECT * FROM (SELECT * FROM t FOR SHARE) s",
            "SELECT * FROM t TABLESAMPLE mine(1)",
            "SELECT 1 OPERATOR(app.+) 2",
            "SELECT 1 OPERATOR(app.=) ANY (SELECT 2)",
            "SELECT a FROM t ORDER BY a USING OPERATOR(app.<)",
            "SELECT (u).wipe FROM users u",
            "SELECT (u.address).wipe FROM users u",
            "EXPLAIN ANALYZE SELECT 1",
            "EXPLAIN (ANALYZE) SELECT 1",
            "EXPLAIN (ANALYZE false) SELECT 1",
            "EXPLAIN SELECT wipe()",
            "EXPLAIN DELETE FROM t WHERE a = 1",
            "EXPLAIN (ANALYZE false) DELETE FROM t WHERE a = 1",
            "COPY t TO STDOUT",
            "COPY t TO PROGRAM 'sh'",
            "COPY (SELECT 1) TO STDOUT",
            "DO $$ BEGIN END $$",
            "CALL p()",
            "EXECUTE prepared",
            "DECLARE c CURSOR FOR SELECT 1",
            "FETCH c",
            "VACUUM",
            "REINDEX TABLE t",
            "LOCK t",
            "NOTIFY a",
            "CHECKPOINT",
        ],
    );
}

#[test]
fn no_statement_or_several_are_unknown() {
    all_are(
        StatementClass::Unknown,
        &[
            "",
            " ",
            "-- a",
            ";",
            "SELECT 1; SELECT 2",
            "SELECT 1 \\; DELETE FROM t",
        ],
    );
    missing_where(Answer::No, &["", "-- a"]);
    missing_where(
        Answer::Yes,
        &["SELECT 1; DELETE FROM t", "DELETE FROM t; DO ''"],
    );
    missing_where(Answer::CannotTell, &["SELECT 1; DO ''"]);
}

#[test]
fn clear_reads() {
    all_are(
        StatementClass::Read,
        &[
            "SELECT 1",
            "SELECT",
            "TABLE t",
            "VALUES (1, 'a'), (2, NULL)",
            "-- a\nSELECT 1;",
            "SELECT DISTINCT ON (a) t.*, a + 1, -b, a || 'x', $1, a::int, CAST(a AS numeric(10, 2)) FROM app.t",
            "SELECT * FROM a JOIN b USING (id) LEFT JOIN LATERAL (SELECT 1) c ON true, d NATURAL JOIN e",
            "SELECT a FROM t WHERE a IN (1, 2) AND b BETWEEN 1 AND 2 AND c ILIKE 'x%' OR d IS NOT NULL",
            "SELECT a FROM t WHERE a = ANY (ARRAY[1, 2]) AND EXISTS (SELECT 1) AND b IS NOT TRUE",
            "SELECT CASE a WHEN 1 THEN 2 ELSE 3 END, COALESCE(a, b), GREATEST(a, b), NULLIF(a, b), (1, 2)",
            "SELECT a[1], b[1:2], (c).*, a COLLATE \"C\", B'1', current_date, now FROM t",
            "SELECT a, GROUPING(a) FROM t GROUP BY ROLLUP (a) HAVING a > 1 ORDER BY a DESC NULLS LAST LIMIT 5 OFFSET 1",
            "WITH RECURSIVE a AS (SELECT 1 UNION ALL SELECT * FROM a) SEARCH DEPTH FIRST BY x SET y SELECT * FROM a",
            "SELECT 1 EXCEPT (SELECT 2 INTERSECT SELECT 3) ORDER BY 1",
            "SHOW work_mem",
            "EXPLAIN SELECT * FROM t",
            "EXPLAIN (VERBOSE, COSTS off, FORMAT json) SELECT * FROM t",
        ],
    );
}

#[test]
fn writes() {
    all_are(
        StatementClass::Write,
        &[
            "INSERT INTO t VALUES (1)",
            "UPDATE t SET a = 1 WHERE b",
            "DELETE FROM t",
            "MERGE INTO t USING s ON t.a = s.a WHEN MATCHED THEN DELETE",
            "TRUNCATE t",
            "COPY t FROM STDIN",
            "COPY (DELETE FROM t RETURNING *) TO STDOUT",
            "WITH gone AS (DELETE FROM t RETURNING *) SELECT * FROM gone",
            "WITH a AS (WITH b AS (INSERT INTO t VALUES (1) RETURNING *) SELECT * FROM b) SELECT 1",
            "EXPLAIN ANALYZE DELETE FROM t",
            "EXPLAIN (ANALYZE, BUFFERS) UPDATE t SET a = 1",
        ],
    );
}

#[test]
fn changes_of_the_schema() {
    all_are(
        StatementClass::Ddl,
        &[
            "CREATE TABLE t (a int)",
            "CREATE TEMP TABLE t AS SELECT 1",
            "SELECT * INTO copy FROM t",
            "SELECT 1 INTO TEMP copy UNION SELECT 2",
            "CREATE INDEX CONCURRENTLY i ON t (a)",
            "CREATE OR REPLACE FUNCTION f() RETURNS int RETURN 1",
            "CREATE TYPE mood AS ENUM ('a')",
            "CREATE DATABASE d",
            "ALTER TABLE t ADD COLUMN b int, DROP COLUMN c",
            "ALTER TABLE t RENAME TO u",
            "ALTER SYSTEM SET work_mem = '1MB'",
            "DROP TABLE IF EXISTS t CASCADE",
            "DROP ROLE r",
            "REFRESH MATERIALIZED VIEW v",
            "GRANT SELECT ON t TO r",
            "COMMENT ON TABLE t IS 'x'",
        ],
    );
}

#[test]
fn what_changes_the_session() {
    all_are(
        StatementClass::Session,
        &[
            "SET search_path = app",
            "SET LOCAL statement_timeout = 0",
            "SET TRANSACTION READ WRITE",
            "SET CONSTRAINTS ALL DEFERRED",
            "RESET ALL",
            "DISCARD ALL",
            "LISTEN a",
            "UNLISTEN *",
            "PREPARE p AS SELECT 1",
            "DEALLOCATE p",
            "LOAD 'x'",
        ],
    );
}

#[test]
fn steps_of_a_transaction() {
    use TransactionStep::{Begin, Commit, Other, RollBack};
    for (step, statements) in [
        (
            Begin,
            &[
                "BEGIN",
                "begin isolation level serializable",
                "START TRANSACTION READ ONLY",
            ][..],
        ),
        (
            Commit,
            &["COMMIT", "END", "COMMIT WORK", "COMMIT AND NO CHAIN"],
        ),
        (
            RollBack,
            &["ROLLBACK", "ABORT", "-- a\nROLLBACK TRANSACTION;"],
        ),
        (
            Other,
            &[
                "SAVEPOINT a",
                "RELEASE a",
                "ROLLBACK TO a",
                "PREPARE TRANSACTION 'a'",
                "COMMIT PREPARED 'a'",
                "ROLLBACK PREPARED 'a'",
                "COMMIT AND CHAIN",
                "ROLLBACK AND CHAIN",
            ],
        ),
    ] {
        all_are(StatementClass::Transaction(step), statements);
    }
}

#[test]
fn a_missing_condition_is_found_at_any_depth() {
    missing_where(
        Answer::Yes,
        &[
            "DELETE FROM t",
            "UPDATE t SET a = (SELECT 1 WHERE true)",
            "UPDATE t SET a = 1 FROM u RETURNING *",
            "DELETE FROM t USING u",
            "WITH a AS (SELECT 1 WHERE true) DELETE FROM t",
            "WITH a AS (WITH b AS (UPDATE t SET a = 1 RETURNING *) SELECT * FROM b) SELECT * FROM a WHERE true",
            "WITH a AS (DELETE FROM t) UPDATE t SET a = 1 WHERE b",
            "EXPLAIN ANALYZE DELETE FROM t",
            "PREPARE p AS DELETE FROM t",
            "COPY (DELETE FROM t RETURNING *) TO STDOUT",
            "CREATE RULE r AS ON INSERT TO t DO ALSO (SELECT 1; DELETE FROM t)",
            "CREATE FUNCTION f() RETURNS void BEGIN ATOMIC SELECT 1; DELETE FROM t; END",
        ],
    );
}

#[test]
fn a_condition_is_there() {
    missing_where(
        Answer::No,
        &[
            "SELECT 1",
            "DELETE FROM t WHERE a = 1",
            "UPDATE t SET a = 1 WHERE CURRENT OF c",
            "WITH a AS (DELETE FROM t WHERE a = 1) SELECT 1",
            "INSERT INTO t VALUES (1) ON CONFLICT (a) DO UPDATE SET b = 1",
            "MERGE INTO t USING s ON t.a = s.a WHEN MATCHED THEN DELETE",
            "TRUNCATE t",
            "CREATE FUNCTION f() RETURNS void BEGIN ATOMIC DELETE FROM t WHERE a = 1; END",
            "SELECT 'DELETE FROM t'",
        ],
    );
}

#[test]
fn code_out_of_sight_cannot_be_judged() {
    missing_where(
        Answer::CannotTell,
        &[
            "DO $$ BEGIN DELETE FROM t; END $$",
            "EXECUTE p",
            "EXPLAIN ANALYZE EXECUTE p",
            "CREATE TABLE a AS EXECUTE p",
            "CREATE FUNCTION f() RETURNS void LANGUAGE sql AS 'DELETE FROM t'",
        ],
    );
}

#[test]
fn broken_text_says_nothing() {
    for text in [
        "DELETE FROM",
        "DELETE FROM t WHERE",
        "SELEC 1",
        "SELECT 'a",
        "SELECT /* a",
        "\\d users",
        "SELECT :name",
        "SELECT 1\0",
        "\0",
    ] {
        let expected = QuickLook {
            class: StatementClass::Unknown,
            missing_where: Answer::CannotTell,
        };
        assert_eq!(look(text), expected, "{text:?}");
    }
}

/// Each look waits for the one before, so none may take long.
#[test]
fn a_huge_statement_is_not_looked_at() {
    let insert = |rows| format!("INSERT INTO t VALUES (1){}", ", (1)".repeat(rows));
    assert_eq!(look(&insert(100_000)).class, StatementClass::Write);
    let huge = look(&insert(300_000));
    assert_eq!(huge.class, StatementClass::Unknown);
    assert_eq!(huge.missing_where, Answer::CannotTell);
}

/// `pg_query` is C code. If it ran out of stack, or never came back, the whole app would be gone.
#[test]
fn hostile_text_gets_an_answer() {
    let deep = |open: &str, middle: &str, close: &str| {
        let count = 50_000;
        format!(
            "SELECT {}{middle}{}",
            open.repeat(count),
            close.repeat(count)
        )
    };
    for text in [
        deep("(", "1", ")"),
        deep("(SELECT ", "1", ")"),
        deep("- ", "1", ""),
        deep("1 + ", "1", ""),
        deep("CASE WHEN true THEN ", "1", " END"),
        deep("/* ", "1", " */"),
        deep("/*", "1", "*/"),
        deep("+", "1", ""),
        deep("[", "1", "]"),
        format!("SELECT '{}'", "a".repeat(10 << 20)),
        "\0".repeat(1000),
        "\u{feff}SELECT 1".into(),
    ] {
        let (start, started) = (&text[..20.min(text.len())], Instant::now());
        let class = look(&text).class;
        let time = started.elapsed();
        assert!(time < Duration::from_secs(5), "{start} takes {time:?}");
        assert!(
            matches!(class, StatementClass::Unknown | StatementClass::Read),
            "{start} is {class:?}"
        );
    }
    // And the next one is answered as if nothing had happened.
    all_are(StatementClass::Read, &["SELECT 1"]);
}

/// Worker threads come and go, and each that calls `pg_query` itself would use up one of 1,024 keys for good.
///
/// Counting takes every key there is for a moment, so it happens in a process of its own.
#[cfg(unix)]
#[test]
fn many_threads_use_one_key() {
    const ALONE: &str = "TANDEM_TEST_COUNTS_KEYS";
    if std::env::var_os(ALONE).is_none() {
        let this = std::env::current_exe().unwrap();
        let mut alone = std::process::Command::new(this);
        alone.args(["--exact", "--nocapture"]);
        alone.args(["language::tests::look::many_threads_use_one_key"]);
        let output = alone.env(ALONE, "1").output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        // Otherwise a test that was renamed would run nothing and succeed.
        assert!(
            output.status.success() && said.contains("1 passed"),
            "{said}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let at_first = keys::free();
    for _ in 0..30 {
        std::thread::scope(|scope| {
            for at in 0..100 {
                scope.spawn(move || {
                    if at % 2 == 0 {
                        all_are(StatementClass::Read, &["SELECT 1"]);
                    } else {
                        assert_eq!(parser::tokens("SELECT 1").unwrap().len(), 2);
                    }
                });
            }
        });
    }
    assert_eq!(at_first - keys::free(), 1);
}

/// The keys for data per thread, of which a process has 1,024 on Linux and 512 on macOS.
#[cfg(unix)]
mod keys {
    use std::ffi::{c_int, c_void};

    #[cfg(target_vendor = "apple")]
    type Key = std::ffi::c_ulong;
    #[cfg(not(target_vendor = "apple"))]
    type Key = std::ffi::c_uint;

    type Destructor = unsafe extern "C" fn(*mut c_void);

    unsafe extern "C" {
        fn pthread_key_create(key: *mut Key, destructor: Option<Destructor>) -> c_int;
        fn pthread_key_delete(key: Key) -> c_int;
    }

    /// How many the process can still get.
    pub fn free() -> usize {
        let mut taken = Vec::new();
        let mut key = 0;
        // SAFETY: `key` is a place for one key, and the system fills it if it says 0.
        while unsafe { pthread_key_create(&raw mut key, None) } == 0 {
            taken.push(key);
        }
        for key in &taken {
            // SAFETY: we just got this key and nobody has used it.
            assert_eq!(unsafe { pthread_key_delete(*key) }, 0);
        }
        taken.len()
    }
}
