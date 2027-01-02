//! The list of schemas, and what a role gets that may not look into one.

use tandem_connector_api::SourceConfig;

use super::*;

#[tokio::test]
async fn every_schema_says_what_it_is() {
    on_each_version(async |db| {
        let reader = db.role("reader").await;
        db.execute(&format!(
            r#"CREATE SCHEMA shop; COMMENT ON SCHEMA shop IS 'The shop';
               CREATE TABLE shop.a (); CREATE TABLE shop.p (a int) PARTITION BY LIST (a);
               CREATE TABLE shop.p1 PARTITION OF shop.p DEFAULT;
               CREATE VIEW shop.v AS SELECT 1; CREATE SEQUENCE shop.s;
               CREATE SCHEMA pgtools; CREATE SCHEMA "Kế toán"; CREATE SCHEMA "zero";
               GRANT USAGE ON SCHEMA shop TO {reader};
               ALTER ROLE {reader} SET search_path = nowhere, "$user", "Kế toán", shop, public"#
        ))
        .await;
        let session = session(&db.login_as(&reader)).await;
        let list = schemas(&session).await;

        let shop = info(&list, "shop").unwrap();
        // The partition is no table of its own here, and the view none at all.
        assert_eq!((shop.tables, shop.is_system), (Some(2), false));
        assert_eq!(shop.no_access, None);
        assert_eq!(
            shop.comment.as_deref().map(String::as_str),
            Some("The shop")
        );
        assert!(!info(&list, "pgtools").unwrap().is_system);
        for name in ["pg_catalog", "information_schema", "pg_toast"] {
            assert!(info(&list, name).unwrap().is_system, "{name}");
        }

        let closed = info(&list, "Kế toán").unwrap();
        let why = closed.no_access.as_ref().unwrap();
        assert_eq!(*why.role, reader);
        assert_eq!(*why.owner, "postgres");
        assert_eq!(
            *why.remedy,
            format!("GRANT USAGE ON SCHEMA \"Kế toán\" TO {reader};")
        );
        // What is closed or missing is no place where the server looks.
        assert_eq!(list.path, ["shop", "public"]);

        // The remedy is right.
        db.execute(&why.remedy).await;
        assert_eq!(
            info(&schemas(&session).await, "Kế toán").unwrap().no_access,
            None
        );
        still_works(&session, "a list").await;
    })
    .await;
}

#[tokio::test]
async fn a_schema_that_cannot_be_read_says_why() {
    on_each_version(async |db| {
        let reader = db.role("reader").await;
        db.execute("CREATE SCHEMA closed; CREATE TABLE closed.secret (a int)")
            .await;
        let session = session(&db.login_as(&reader)).await;
        let error = refused(&session, "closed").await;
        assert_eq!(error.code, "42501");
        assert_eq!(error.cause, Some(DatabaseCause::MissingPrivilege));
        let long = "x".repeat(63);
        db.execute(&format!(
            "CREATE SCHEMA {long}; GRANT USAGE ON SCHEMA {long} TO {reader}"
        ))
        .await;
        for missing in [
            "nowhere",
            "",
            "a'b",
            r"a\'b",
            "a\0b",
            "Closed",
            &format!("{long}y"),
        ] {
            let error = refused(&session, missing).await;
            assert_eq!(error.code, "3F000", "{missing:?}");
            assert_eq!(
                error.cause,
                Some(DatabaseCause::DoesNotExist),
                "{missing:?}"
            );
        }
        assert_eq!(read(&session, &long).await.names(), [""; 0]);
        still_works(&session, "a refusal").await;
    })
    .await;
}

/// Each of them is there for its own session only, and the app reads catalogs with a session that makes none.
#[tokio::test]
async fn temporary_tables_of_others_are_not_there() {
    on_each_version(async |db| {
        let other = session(&db.login()).await;
        other
            .client
            .simple_query("BEGIN READ WRITE; CREATE TEMP TABLE basket (a int); COMMIT")
            .await
            .unwrap();
        let session = session(&db.login()).await;
        let list = schemas(&session).await;
        assert!(
            list.schemas
                .iter()
                .all(|one| !one.name.starts_with("pg_temp"))
        );
        let own = schemas(&other).await;
        let own = own
            .schemas
            .iter()
            .find(|one| one.name.starts_with("pg_temp"));
        let own = own.expect("the session that made it sees it");
        assert_eq!((own.tables, own.is_system), (Some(1), false));
        assert_eq!(read(&other, &own.name).await.names(), ["basket"]);
        assert_eq!(refused(&session, &own.name).await.code, "3F000");
    })
    .await;
}

/// The server translates every name, and refuses one that the database cannot write.
#[tokio::test]
async fn a_database_in_another_encoding_is_read_like_others() {
    on_each_version(async |db| {
        let name = format!("{}_latin", db.name());
        let create = format!("CREATE DATABASE {name} ENCODING 'LATIN1' LOCALE 'C' TEMPLATE template0");
        db.execute(&create).await;
        let mut login = db.login();
        let SourceConfig::Postgres(config) = &mut login.config else { panic!("not PostgreSQL") };
        config.database.clone_from(&name);
        let session = session(&login).await;
        let text = "BEGIN READ WRITE; CREATE SCHEMA \"Été\"; CREATE TABLE \"Été\".\"ß\" (\"é\" int); COMMIT";
        let made = session.client.simple_query(text).await.map(drop);
        let (mut found, mut nothing) = (Pieces::default(), Pieces::default());
        let end = read_into(&session, "Été", &mut found).await;
        let missing = read_into(&session, "đơn", &mut nothing).await;
        let is_idle = session.heard.is_idle();
        // Before anything can fail, because nobody else knows of this database.
        db.execute(&format!("DROP DATABASE {name} WITH (FORCE)")).await;

        made.unwrap();
        assert_eq!(end, Ok(()));
        let whole = Whole::of(found);
        assert_eq!(whole.names(), ["ß"]);
        assert_eq!(whole.relations[0].known_columns()[0].name, "é");
        assert_eq!(said(missing).cause, Some(DatabaseCause::DoesNotExist));
        assert!(is_idle);
    })
    .await;
}
