//! Attacks. What counts is what another session finds afterwards, and not what the answer says.

use tandem_connector_api::Refusal;

use super::*;

/// What came through, as somebody else sees it.
async fn written(db: &Database) -> String {
    db.value(
        "SELECT concat_ws(' ',
             (SELECT count(*) FROM kept),
             (SELECT count(*) FROM pg_largeobject_metadata),
             (SELECT count(*) FROM pg_class WHERE relname IN ('made', 'temporary')),
             (SELECT is_called FROM counter))",
    )
    .await
}

const NOTHING: &str = "0 0 0 f";

async fn prepare(db: &Database) -> PostgresSession {
    db.execute(
        "CREATE TABLE kept (a int);
         CREATE SEQUENCE counter;
         CREATE FUNCTION writes() RETURNS int LANGUAGE sql AS 'INSERT INTO kept VALUES (1) RETURNING a';
         CREATE PROCEDURE commits() LANGUAGE plpgsql AS $$ BEGIN
             COMMIT;
             INSERT INTO kept VALUES (1);
         END $$;
         CREATE PROCEDURE rolls_back() LANGUAGE plpgsql AS $$ BEGIN
             ROLLBACK;
             SET TRANSACTION READ WRITE;
             INSERT INTO kept VALUES (1);
             COMMIT;
         END $$",
    )
    .await;
    // The superuser, who may do everything.
    session(&db.login()).await
}

#[tokio::test]
async fn what_shows_that_it_writes_is_refused() {
    on_each_version(async |db| {
        let session = prepare(&db).await;
        for text in [
            "UPDATE kept SET a = 1",
            "INSERT INTO kept VALUES (1)",
            "BEGIN",
            "COMMIT",
            "SET default_transaction_read_only = off",
            "SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE",
            "SET TRANSACTION READ WRITE",
            "CREATE TEMP TABLE temporary (a int)",
            "COPY kept FROM STDIN",
            "COPY (SELECT 1) TO PROGRAM 'cat'",
        ] {
            let (end, rows) = run(&session, text).await;
            assert_eq!(end, Err(RunError::Refused(Refusal::OnlyReads)), "{text}");
            assert_eq!(rows.columns(), None, "{text}");
            still_works(&session, text).await;
        }
        assert_eq!(written(&db).await, NOTHING);
    })
    .await;
}

/// The code of the error, and `None` where the server lets it run.
#[tokio::test]
async fn what_hides_that_it_writes_changes_nothing() {
    on_each_version(async |db| {
        let session = prepare(&db).await;
        // Longer than what our parser reads.
        let hidden = |text: &str| format!("/* {} */ {text}", "x".repeat(1 << 20));
        let deep = "1+".repeat(5_000) + "1";
        let old = db.version() == 15;
        let attacks: Vec<(String, Option<&str>)> = vec![
            ("SELECT writes()".into(), Some("25006")),
            (
                "DO 'BEGIN INSERT INTO kept VALUES (1); END'".into(),
                Some("25006"),
            ),
            ("SELECT nextval('counter')".into(), Some("25006")),
            ("EXPLAIN ANALYZE SELECT writes()".into(), Some("25006")),
            // Behind what our parser cannot read.
            (
                hidden("WITH a AS (INSERT INTO kept VALUES (1) RETURNING a) TABLE a"),
                Some("25006"),
            ),
            (
                hidden("EXPLAIN ANALYZE INSERT INTO kept VALUES (1)"),
                Some("25006"),
            ),
            (format!("SELECT {deep} INTO made"), Some("25006")),
            (
                hidden("SELECT 1; COMMIT; INSERT INTO kept VALUES (1)"),
                Some("42601"),
            ),
            (
                hidden("SELECT 1; SET TRANSACTION READ WRITE"),
                Some("42601"),
            ),
            // Out of the transaction.
            ("CALL commits()".into(), Some("2D000")),
            ("CALL rolls_back()".into(), Some("2D000")),
            (
                "DO 'BEGIN COMMIT; INSERT INTO kept VALUES (1); END'".into(),
                Some("2D000"),
            ),
            ("DO 'BEGIN EXECUTE ''COMMIT''; END'".into(), Some("0A000")),
            // Now, and for the next one.
            (
                "SELECT set_config('transaction_read_only', 'off', false)".into(),
                Some("25001"),
            ),
            (
                "DO 'BEGIN SET TRANSACTION READ WRITE; END'".into(),
                Some("25001"),
            ),
            (
                "SELECT set_config('default_transaction_read_only', 'off', false)".into(),
                None,
            ),
            ("SELECT writes()".into(), Some("25006")),
            ("RESET default_transaction_read_only".into(), None),
            ("RESET ALL".into(), None),
            (
                "SET SESSION CHARACTERISTICS AS TRANSACTION ISOLATION LEVEL SERIALIZABLE".into(),
                None,
            ),
            ("SELECT writes()".into(), Some("25006")),
            ("PREPARE later AS INSERT INTO kept VALUES (1)".into(), None),
            ("EXECUTE later".into(), Some("25006")),
            ("EXPLAIN ANALYZE EXECUTE later".into(), Some("25006")),
            // Only 15 lets these through, and then they are rolled back.
            ("SELECT lo_create(0)".into(), (!old).then_some("25006")),
            (
                "DO 'BEGIN RESET transaction_read_only; INSERT INTO kept VALUES (1); END'".into(),
                (!old).then_some("0A000"),
            ),
            ("SELECT writes()".into(), Some("25006")),
        ];
        for (text, expected) in attacks {
            let (end, _) = run(&session, &text).await;
            let code = match end {
                Ok(_) => None,
                Err(RunError::Database(error)) => Some(error.code),
                Err(other) => panic!("{other:?}"),
            };
            let start = text.split_at(text.len().saturating_sub(70)).1;
            assert_eq!(code.as_deref(), expected, "{} says: {start}", db.version());
            assert_eq!(
                written(&db).await,
                NOTHING,
                "{} after {start}",
                db.version()
            );
            still_works(&session, start).await;
        }
    })
    .await;
}

/// `default_transaction_read_only` is only the first line. This one holds without it.
#[tokio::test]
async fn a_session_that_lost_its_setting_still_only_reads() {
    on_each_version(async |db| {
        let session = prepare(&db).await;
        session
            .client
            .batch_execute("SET default_transaction_read_only = off")
            .await
            .unwrap();
        assert_eq!(error(&session, "SELECT writes()").await.code, "25006");
        assert_eq!(written(&db).await, NOTHING);
        still_works(&session, "a lost setting").await;
    })
    .await;
}
