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

/// The server reads a text when it prepares it and again when it runs it. While it prepares, the check of a domain runs,
/// and such a function can change the settings by which a text is read.
#[tokio::test]
async fn no_function_makes_the_server_read_a_text_in_another_way() {
    on_each_version(async |db| {
        let session = prepare(&db).await;
        let mut settings = vec![
            ("client_encoding", "GBK"),
            ("client_encoding", "SJIS"),
            ("client_encoding", "SQL_ASCII"),
            ("backslash_quote", "on"),
        ];
        if db.version() < 19 {
            settings.push(("standard_conforming_strings", "off"));
        }
        for (at, (name, value)) in settings.into_iter().enumerate() {
            db.execute(&format!(
                "CREATE FUNCTION sets_{at}(text) RETURNS boolean LANGUAGE plpgsql AS $$ BEGIN
                     PERFORM set_config('{name}', '{value}', {at} % 2 = 0);
                     RETURN true;
                 END $$;
                 CREATE DOMAIN odd_{at} AS text CHECK (sets_{at}(VALUE));"
            ))
            .await;
            let out =
                "; COMMIT; BEGIN READ WRITE; INSERT INTO kept VALUES (1); COMMIT; SELECT 1 --";
            for hidden in [
                format!(r"'\', '{out}'"),
                // In GBK and SJIS the last byte of these takes the backslash with it, and the text ends behind it.
                format!(r"E'€\'{out}'"),
                format!(r"E'₃\'{out}'"),
            ] {
                let query = format!("SELECT '{{a}}'::odd_{at}[], {hidden}");
                for text in [
                    query.clone(),
                    format!("EXPLAIN ANALYZE {query}"),
                    format!("PREPARE later_{at} AS {query}"),
                    format!("COPY ({query}) TO STDOUT"),
                    // So much that our own parser does not read it.
                    format!("/* {} */ {query}", "x".repeat(1 << 20)),
                ] {
                    let (end, rows) = run(&session, &text).await;
                    let start: String = text.chars().take(80).collect();
                    assert_eq!(written(&db).await, NOTHING, "{name} = {value} in {start}");
                    if text == query
                        && hidden.starts_with(r"'\',")
                        && name == "standard_conforming_strings"
                    {
                        assert_eq!((end, rows.rows()), (Ok(Extent::All), 1), "{text}");
                        let value = texts(&rows, 1).remove(0).unwrap();
                        assert!(query.contains(&value) && !value.is_empty(), "{value}");
                    }
                    still_works(&session, &start).await;
                    let _ = run(&session, "DEALLOCATE ALL").await;
                }
            }
        }
    })
    .await;
}

/// Which settings decide how a text is read is known from the source of each version. This asks the server, for every
/// setting that a role can change and that has a list of values.
#[tokio::test]
async fn two_settings_decide_how_a_text_is_read() {
    const PROBES: [&str; 6] = [
        r"SELECT '\', '; SELECT 2 --'",
        r"SELECT E'\', '; SELECT 2 --'",
        r"SELECT E'₃\', '; SELECT 2 --'",
        r#"SELECT "\", "; SELECT 2 --""#,
        r"SELECT $a$ ' $a$, $$ \$$, '; SELECT 2 --'",
        "SELECT 'a' -- '\n  'b', /* /* */ ; SELECT 2 */ 1; SELECT 2",
    ];
    /// How many statements the server makes of each.
    async fn readings(session: &PostgresSession) -> Vec<Option<usize>> {
        let mut readings = Vec::new();
        for probe in PROBES {
            let read = session.client.simple_query(probe).await;
            readings.push(read.ok().map(|messages| {
                let ends = messages.iter();
                ends.filter(|message| {
                    matches!(
                        message,
                        tokio_postgres::SimpleQueryMessage::CommandComplete(_)
                    )
                })
                .count()
            }));
        }
        readings
    }
    on_each_version(async |db| {
        let settings = db
            .value(
                "SELECT string_agg(name || '=' || value, ',')
                 FROM pg_settings, unnest(enumvals || CASE vartype WHEN 'bool' THEN '{on,off}'::text[] END) AS value
                 WHERE context IN ('user', 'superuser') AND vartype IN ('bool', 'enum')
                   AND name NOT LIKE '%transaction_%'",
            )
            .await;
        let usual = readings(&session(&db.login()).await).await;
        assert_eq!(usual[0], Some(1), "{usual:?}");
        let mut decide = std::collections::BTreeSet::new();
        for setting in settings.split(',').chain(["client_encoding=SJIS"]) {
            let (name, value) = setting.split_once('=').unwrap();
            let session = session(&db.login()).await;
            // Some values are for other systems, or for a build that looks for mistakes.
            let set = format!("SET {name} = '{value}'");
            if session.client.simple_query(&set).await.is_err() {
                continue;
            }
            // A setting that only forbids a text lets nothing through, such as `backslash_quote`.
            let found = readings(&session).await;
            if (found.iter().zip(&usual)).any(|(found, usual)| found.is_some() && found != usual) {
                decide.insert(name.to_owned());
            }
        }
        let mut expected = vec!["client_encoding"];
        if db.version() < 19 {
            expected.push("standard_conforming_strings");
        }
        assert_eq!(decide.into_iter().collect::<Vec<_>>(), expected);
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
