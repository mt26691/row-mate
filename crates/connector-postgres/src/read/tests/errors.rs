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
