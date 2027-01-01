//! What is not a plain query. None of them may disturb the next one.

use tandem_connector_api::Refusal;
use tandem_testkit::AtLimit;

use super::*;

const NONE: [&str; 0] = [];

#[tokio::test]
async fn every_kind_of_statement_ends_and_lets_the_next_one_run() {
    on_each_version(async |db| {
        db.execute(
            "CREATE PROCEDURE quiet() LANGUAGE sql AS 'SELECT 1';
             CREATE PROCEDURE answers(INOUT a int) LANGUAGE plpgsql AS 'BEGIN a := a + 1; END'",
        )
        .await;
        let session = session(&db.login()).await;
        for (text, expected) in [
            ("SELECT 1, NULL, ''", &["1 - "][..]),
            ("SELECT 1 WHERE false", &NONE),
            ("SELECT FROM generate_series(1, 3)", &["", "", ""]),
            ("  /* before */ SELECT 2 -- after\n;\n", &["2"]),
            ("VALUES (1), (2)", &["1", "2"]),
            ("SHOW server_encoding", &["UTF8"]),
            ("EXPLAIN (COSTS off) SELECT 1", &["Result"]),
            ("DO 'BEGIN PERFORM 1; END'", &NONE),
            ("CALL quiet()", &NONE),
            ("CALL answers(1)", &["2"]),
            ("PREPARE later AS SELECT 5 AS a", &NONE),
            ("EXECUTE later", &["5"]),
            ("DEALLOCATE later", &NONE),
            ("DEALLOCATE ALL", &NONE),
            ("SET work_mem = '1MB'", &NONE),
            ("SHOW work_mem", &["1MB"]),
            ("SET LOCAL work_mem = '2MB'", &NONE),
            ("SHOW work_mem", &["1MB"]),
            ("DISCARD PLANS", &NONE),
            ("RESET ALL", &NONE),
            ("SHOW work_mem", &["4MB"]),
            (
                "COPY (VALUES (1, 'ế'), (2, NULL)) TO STDOUT",
                &["1\tế", "2\t\\N"],
            ),
            ("COPY (SELECT 1 WHERE false) TO STDOUT", &NONE),
            (
                "COPY (SELECT 1) TO STDOUT (FORMAT csv, HEADER)",
                &["?column?", "1"],
            ),
        ] {
            assert_eq!(rows(&session, text).await, expected, "{text}");
            still_works(&session, text).await;
        }
        for (text, code) in [
            ("FETCH 1 FROM nothing", "34000"),
            ("EXECUTE later", "26000"),
            ("DISCARD ALL", "25001"),
            ("SELECT $1::int", "42P02"),
            ("SELCT 1", "42601"),
            ("\\d", "42601"),
            ("COPY nowhere TO STDOUT", "42P01"),
            ("COPY (SELECT 1 / 0) TO STDOUT", "22012"),
        ] {
            assert_eq!(error(&session, text).await.code, code, "{text}");
            still_works(&session, text).await;
        }
        for (text, why) in [
            ("", Refusal::NoStatement),
            (" -- nothing\n;", Refusal::NoStatement),
            ("SELECT 1; SELECT 2", Refusal::SeveralStatements),
            ("LISTEN a", Refusal::OnlyReads),
            (
                "DECLARE a CURSOR WITH HOLD FOR SELECT 1",
                Refusal::OnlyReads,
            ),
        ] {
            let (end, rows) = run(&session, text).await;
            assert_eq!(end, Err(RunError::Refused(why)), "{text}");
            assert_eq!(rows.columns(), None);
            still_works(&session, text).await;
        }
    })
    .await;
}

#[tokio::test]
async fn a_copy_pauses_and_stops_like_a_query() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let text = "COPY (SELECT generate_series(1, 10000000), repeat('x', 1000)) TO STDOUT";
        let sink = Collector::new().at_limit([AtLimit::GoOn, AtLimit::Stop]);
        let (end, rows) = run_into(&session, text, 100, sink).await;
        assert_eq!((end, rows.rows()), (Ok(Extent::Limit), 200));
        assert!(rows.column(0)[199].as_deref().unwrap().starts_with("200\t"));
        assert_eq!(open_on_the_server(&db).await, "0");
        still_works(&session, text).await;

        let binary = self::rows(&session, "COPY (SELECT 1) TO STDOUT (FORMAT binary)").await;
        assert!(
            binary.iter().all(|line| line.starts_with("\\x")),
            "{binary:?}"
        );
        still_works(&session, "a binary copy").await;
    })
    .await;
}

/// Settings of the human that change how a text is read, or what a name means, do not change what we send ourselves.
#[tokio::test]
async fn settings_of_the_human_do_not_confuse_us() {
    on_each_version(async |db| {
        db.execute(
            "CREATE SCHEMA evil;
             CREATE FUNCTION evil.format_type(oid, int) RETURNS text LANGUAGE sql AS $$ SELECT 'evil' $$;
             CREATE FUNCTION evil.current_setting(text) RETURNS text LANGUAGE sql AS $$ SELECT 'evil' $$;
             CREATE FUNCTION evil.never(oid, oid) RETURNS boolean LANGUAGE sql AS 'SELECT false';
             CREATE OPERATOR evil.= (LEFTARG = oid, RIGHTARG = oid, FUNCTION = evil.never);
             CREATE TABLE evil.pg_attribute (a int);
             CREATE DOMAIN public.price AS numeric(14, 0);
             CREATE TABLE public.orders (price price)",
        )
        .await;
        let session = session(&db.login()).await;
        for setting in [
            "SET search_path = evil, pg_catalog, public",
            "SET client_encoding = 'LATIN1'",
            "SET bytea_output = 'escape'",
        ] {
            assert_eq!(rows(&session, setting).await, NONE);
        }
        // 19 does not know it any more.
        let _ = run(&session, "SET standard_conforming_strings = off").await;
        let (end, rows) = run(&session, "SELECT price, 'ế 🗓', 'a\\' FROM orders").await;
        assert_eq!(end, Ok(Extent::All));
        assert_eq!(rows.columns().unwrap()[0].type_name, "price");
        assert_eq!(self::rows(&session, "SELECT 'ế 🗓', length('ế 🗓'), 'a\\'").await, ["ế 🗓 3 a\\"]);
    })
    .await;
}
