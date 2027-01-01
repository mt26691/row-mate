use tandem_connector_api::DatabaseCause;
use tokio::join;

use super::*;

#[tokio::test]
async fn run_1_an_error_points_into_the_text_of_the_human() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let text = "-- xếp theo ngày 🗓\n  SELECT 'Nguyễn 🧾' AS tên, nothing;";
        let found = error(&session, text).await;
        assert_eq!(found.code, "42703");
        assert_eq!(found.position, text.find("nothing"));
        assert!(!found.ran);

        // Where something is missing.
        let text = "SELECT 'ế' FROM";
        let found = error(&session, text).await;
        assert_eq!(
            (found.code.as_str(), found.position),
            ("42601", Some(text.len()))
        );

        // In the text of a function, which the human does not see.
        db.execute(
            "CREATE FUNCTION inside() RETURNS int LANGUAGE plpgsql
             AS $$ BEGIN EXECUTE 'SELECT nothing'; END $$",
        )
        .await;
        let found = error(&session, "SELECT inside()").await;
        assert_eq!(
            (found.code.as_str(), found.position, found.ran),
            ("42703", None, true)
        );
        still_works(&session, "errors").await;
    })
    .await;
}

#[tokio::test]
async fn run_1_an_error_carries_its_fields() {
    on_each_version(async |db| {
        db.execute(
            "CREATE FUNCTION complain() RETURNS int LANGUAGE plpgsql AS $$ BEGIN
                 RAISE EXCEPTION 'no' USING ERRCODE = '23514', DETAIL = 'a detail', HINT = 'a hint',
                     SCHEMA = 'a schema', TABLE = 'a table', COLUMN = 'a column', CONSTRAINT = 'a rule';
             END $$",
        )
        .await;
        let session = session(&db.login()).await;
        let found = error(&session, "SELECT complain()").await;
        let text = |text: &str| Some(text.to_owned());
        assert_eq!(
            found,
            DatabaseError {
                code: "23514".into(),
                message: "no".into(),
                detail: text("a detail"),
                hint: text("a hint"),
                position: None,
                schema: text("a schema"),
                table: text("a table"),
                column: text("a column"),
                constraint: text("a rule"),
                cause: None,
                ran: true,
            }
        );
    })
    .await;
}

/// The server already runs the check of a domain while it looks at the statement, and that can say anything.
#[tokio::test]
async fn code_that_ran_early_is_not_called_a_refusal() {
    let db = Database::on(18).await;
    db.execute(
        "CREATE FUNCTION tell(int) RETURNS boolean IMMUTABLE LANGUAGE plpgsql AS $$ BEGIN
             RAISE EXCEPTION 'a value of a row'; END $$;
         CREATE DOMAIN talkative AS int CHECK (tell(VALUE))",
    )
    .await;
    let session = session(&db.login()).await;
    assert!(error(&session, "SELECT '1'::talkative").await.ran);
    assert!(!error(&session, "SELECT 'x'::int").await.ran);
}

#[tokio::test]
async fn somebody_else_who_ends_it_is_told_from_the_human_and_from_a_limit() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let other = |function: &str| {
            format!(
                "SELECT bool_and({function}(pid)) FROM pg_stat_activity
                 WHERE application_name = 'Tandem' AND datname = current_database()"
            )
        };
        let slow = "SELECT pg_sleep(60)";
        let ((end, _), _) = join!(run(&session, slow), async {
            until_open_on_the_server(&db, "1").await;
            sleep(Duration::from_millis(100)).await;
            db.value(&other("pg_cancel_backend")).await
        });
        let found = database_error(end);
        assert!(!session.was_cancelled());
        assert_eq!((found.code.as_str(), found.cause), ("57014", None));
        still_works(&session, "a cancel by somebody else").await;

        let ((end, _), _) = join!(run(&session, slow), async {
            until_open_on_the_server(&db, "1").await;
            sleep(Duration::from_millis(100)).await;
            db.value(&other("pg_terminate_backend")).await
        });
        assert_eq!(end, Err(RunError::ConnectionLost));
        // Nothing hangs later either.
        assert_eq!(
            run(&session, "SELECT 1").await.0,
            Err(RunError::ConnectionLost)
        );
        session.cancel().await;
    })
    .await;
}

#[tokio::test]
async fn a_deadlock_is_an_error_like_any_other() {
    let db = Database::on(18).await;
    let (one, other) = (session(&db.login()).await, session(&db.login()).await);
    let locks = |first: u8, second: u8| {
        format!(
            "SELECT pg_advisory_xact_lock({first}), pg_sleep(0.3), pg_advisory_xact_lock({second})"
        )
    };
    let (a, b) = (locks(1, 2), locks(2, 1));
    let ((a, _), (b, _)) = join!(run(&one, &a), run(&other, &b));
    let (ended, error) = if a.is_ok() { (a, b) } else { (b, a) };
    assert_eq!(ended, Ok(Extent::All));
    let error = database_error(error);
    assert_eq!((error.code.as_str(), error.cause), ("40P01", None));
    // And the lock went with the transaction.
    assert_eq!(
        db.value(
            "SELECT count(*) FROM pg_locks JOIN pg_database AS d ON d.oid = database
             WHERE locktype = 'advisory' AND datname = current_database()"
        )
        .await,
        "0"
    );
}

#[tokio::test]
async fn a_missing_right_has_a_cause() {
    let db = Database::on(18).await;
    db.execute("CREATE TABLE secret (a int)").await;
    let role = db.role("reader").await;
    let session = session(&db.login_as(&role)).await;
    let found = error(&session, "SELECT * FROM secret").await;
    assert_eq!(
        (found.code.as_str(), found.cause, found.ran),
        ("42501", Some(DatabaseCause::MissingPrivilege), true)
    );
}

/// The app then reads the catalog again, so it must not be told for anything else.
#[tokio::test]
async fn a_name_that_does_not_exist_has_a_cause() {
    on_each_version(async |db| {
        db.execute(
            "CREATE TABLE t (id int, name text);
             CREATE FUNCTION misses() RETURNS int LANGUAGE plpgsql AS $$ BEGIN RETURN (SELECT a FROM gone); END $$",
        )
        .await;
        let session = session(&db.login()).await;
        for text in [
            "SELECT * FROM gone",
            "SELECT * FROM nowhere.t",
            "SELECT gone FROM t",
            "SELECT u.id FROM t",
            "SELECT gone(1)",
            "SELECT \"Gone\"(1)",
            "SELECT nowhere.gone(1)",
            "SELECT id::gone FROM t",
            "SELECT 'ế', gone(id) FROM t",
            "EXPLAIN SELECT * FROM gone",
        ] {
            let cause = error(&session, text).await.cause;
            assert_eq!(cause, Some(DatabaseCause::DoesNotExist), "{text}");
        }
        for text in [
            "SELECT misses()",
            "SELECT * FROM t WHERE id = name",
            "SELECT * FROM t WHERE id IN (name)",
            "SELECT * FROM t WHERE id BETWEEN name AND name",
            "SELECT nullif(id, name) FROM t",
            "SELECT * FROM t WHERE id LIKE 1",
            "SELECT * FROM t JOIN (SELECT ''::text AS id) AS u USING (id)",
            "SELECT CASE id WHEN name THEN 1 END FROM t",
            "SHOW gone",
            "SELEC 1",
        ] {
            assert_eq!(error(&session, text).await.cause, None, "{text}");
        }
        still_works(&session, "errors").await;
    })
    .await;
}

#[tokio::test]
async fn a_zero_byte_is_found_before_it_cuts_the_text_off() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let found = error(&session, "SELECT 'ế\0'").await;
    assert_eq!(
        (found.code.as_str(), found.position, found.ran),
        ("22021", Some(11), false)
    );
    still_works(&session, "a zero byte").await;
}

/// We read every text as UTF-8. In another encoding a value is unreadable, or it looks like another one: `Ã©` in LATIN1
/// has the bytes of `é`.
#[tokio::test]
async fn rows_in_another_encoding_are_an_error() {
    on_each_version(async |db| {
        db.execute(
            "CREATE FUNCTION speaks(text) RETURNS text LANGUAGE sql AS
                 $$ SELECT set_config('client_encoding', $1, false) $$;
             CREATE FUNCTION only_inside() RETURNS text LANGUAGE sql SET client_encoding = 'LATIN1' AS
                 $$ SELECT current_setting('client_encoding') $$;
             CREATE FUNCTION is_latin(text) RETURNS boolean LANGUAGE sql AS
                 $$ SELECT speaks('LATIN1') IS NOT NULL $$;
             CREATE DOMAIN latin AS text CHECK (is_latin(VALUE))",
        )
        .await;
        let session = session(&db.login()).await;
        for text in [
            "SELECT speaks('LATIN1'), 'Ã©'",
            "SELECT speaks('LATIN1'), 1, 'é', 2",
            "SELECT 1, CASE n WHEN 5000 THEN speaks('LATIN1') END, 'é', 2 FROM generate_series(1, 9000) AS n",
            "SELECT speaks('LATIN1'), 'é', generate_series(1, 1000000000)",
            "SELECT '{a}'::latin[] AS \"é\"",
            "SELECT speaks('SQL_ASCII'), 'é'",
            "COPY (SELECT speaks('LATIN1'), 'Ã©') TO STDOUT",
            "EXPLAIN ANALYZE SELECT speaks('LATIN1')",
            "DO $$ BEGIN PERFORM speaks('LATIN1'); END $$",
        ] {
            let error = error(&session, text).await;
            assert_eq!((error.code.as_str(), error.ran), ("22021", true), "{text}");
            assert_eq!(error.hint, None, "the server gave none");
            still_works(&session, text).await;
        }
        for (text, expected) in [
            ("SELECT only_inside(), 'Ã©'", &["LATIN1 Ã©"][..]),
            ("SELECT speaks('UTF8'), 'é'", &["UTF8 é"]),
            ("SET client_encoding = 'LATIN1'", &[]),
            ("SHOW client_encoding", &["UTF8"]),
            ("SELECT 'é', 'Ã©'", &["é Ã©"]),
            ("SET NAMES 'SJIS'", &[]),
            ("SELECT 'é', 'Ã©'", &["é Ã©"]),
            ("RESET ALL", &[]),
            ("SELECT 'é', 'Ã©'", &["é Ã©"]),
        ] {
            assert_eq!(rows(&session, text).await, expected, "{text}");
        }

        // No column is announced with a wrong name.
        for text in [
            "SELECT '{a}'::latin[] AS \"Ã©\"",
            "SELECT '{a}'::latin[] AS \"é\"",
        ] {
            let (end, rows) = run(&session, text).await;
            assert_eq!(database_error(end).code, "22021", "{text}");
            assert!(rows.columns().is_none(), "{text}");
        }

        // What came before arrives.
        let text = "SELECT n, CASE n WHEN 5000 THEN speaks('LATIN1') END, 'é' FROM generate_series(1, 9000) AS n";
        let (end, rows) = run(&session, text).await;
        assert_eq!(database_error(end).code, "22021");
        assert_eq!((rows.rows(), texts(&rows, 2).pop()), (4_999, Some(Some("é".into()))));
    })
    .await;
}
