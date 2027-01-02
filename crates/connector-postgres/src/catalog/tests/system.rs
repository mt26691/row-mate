//! What PostgreSQL itself has in every database. The tree offers it like everything else, and each version has more.

use tandem_connector_api::{Language, RelationRef, StatementWish};

use super::*;
use crate::language::PostgresLanguage;
use crate::read::tests::run;

const ALL: [&str; 2] = ["information_schema", "pg_catalog"];

#[tokio::test]
async fn every_table_and_view_of_postgresql_opens_with_the_columns_that_the_tree_shows() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        for schema in ALL {
            let whole = read(&session, schema).await;
            let all = whole.relations.iter();
            // The server refuses those about the memory of each processor on a machine where that is no question.
            for relation in all.filter(|one| !one.relation.name.ends_with("_numa")) {
                let wish = StatementWish::OpenTable(relation.relation.clone());
                let text = PostgresLanguage.build(&wish);
                let (end, rows) = run(&session, &text).await;
                assert!(end.is_ok(), "{text} {end:?}");
                let shown = rows.columns().unwrap().iter();
                let shown: Vec<_> = shown.map(|column| column.name.as_str()).collect();
                let known = relation.known_columns().iter();
                let known: Vec<_> = known.map(|column| column.name.as_str()).collect();
                assert_eq!(shown, known, "{text}");
            }
            if schema == "pg_catalog" {
                whole.relation("pg_stat_activity");
            }
        }
        still_works(&session, "all of them").await;
    })
    .await;
}

/// Names such as `position` and `char` have a meaning of their own in the grammar.
#[tokio::test]
async fn every_function_and_type_of_postgresql_is_found_by_the_name_that_we_write() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        for schema in ALL {
            let whole = read(&session, schema).await;
            let written = |name: &str| {
                PostgresLanguage.name(&RelationRef {
                    number: None,
                    schema: Some(schema.into()),
                    name: name.into(),
                })
            };
            let list = |names: &[String]| {
                let names = names
                    .iter()
                    .map(|name| format!("'{}'", name.replace('\'', "''")));
                format!("ARRAY[{}]::text[]", names.collect::<Vec<_>>().join(","))
            };

            let functions = whole.functions.unwrap();
            let names: Vec<_> = functions.iter().map(|one| one.name.clone()).collect();
            let ours: Vec<_> = names.iter().map(|name| written(name)).collect();
            // The server reads the whole text before it runs the first of these, and that one is enough then.
            let calls: Vec<_> = ours.iter().map(|name| format!("SELECT {name}()")).collect();
            let nothing = format!("SELECT {schema}.nothing(); {}", calls.join("; "));
            let refused = session.client.simple_query(&nothing).await.map(drop);
            let refused = refused.unwrap_err();
            assert_eq!(refused.code().unwrap().code(), "42883", "{refused:?}");
            let others = format!(
                "SELECT count(*) FROM unnest({}, {}) AS n (ours, name)
                 WHERE parse_ident(ours) <> ARRAY['{schema}', name]",
                list(&ours),
                list(&names),
            );
            assert_eq!(rows(&session, &others).await, ["0"]);

            let types = whole.types.unwrap();
            let names: Vec<_> = types.iter().map(|one| one.name.clone()).collect();
            let ours: Vec<_> = names.iter().map(|name| written(name)).collect();
            let others = format!(
                "SELECT ours FROM unnest({}, {}) AS n (ours, name)
                 WHERE to_regtype(ours) IS DISTINCT FROM (
                     SELECT oid FROM pg_type
                     WHERE typname = name AND typnamespace = '{schema}'::regnamespace)",
                list(&ours),
                list(&names),
            );
            assert_eq!(rows(&session, &others).await, [""; 0]);
            if schema == "pg_catalog" {
                assert!(functions.len() > 2_000 && types.len() > 50);
            }
        }
    })
    .await;
}
