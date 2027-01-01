use tandem_connector_api::ColumnKind;

use super::*;

async fn described(session: &PostgresSession, text: &str) -> Vec<(String, String, ColumnKind)> {
    let (end, rows) = run(session, text).await;
    assert_eq!(end, Ok(Extent::All), "{text}");
    let columns = rows.columns().unwrap().iter();
    columns
        .map(|column| {
            (
                column.name.clone().into_inner(),
                column.type_name.clone(),
                column.kind,
            )
        })
        .collect()
}

#[tokio::test]
async fn columns_have_the_types_of_the_server() {
    on_each_version(async |db| {
        db.execute(
            "CREATE EXTENSION citext;
             CREATE SCHEMA shop;
             CREATE TYPE shop.state AS ENUM ('paid', 'open');
             CREATE DOMAIN shop.price AS numeric(14, 0) CHECK (VALUE >= 0);
             CREATE TABLE shop.orders (
                 id bigint, price shop.price, \"mail 🗓\" citext, state shop.state, states shop.state[],
                 rate numeric(5, 2), code varchar(10), paid boolean, made timestamptz(3), at timestamp,
                 day date, body jsonb, raw bytea, took interval, oid_of oid, score real)",
        )
        .await;
        let session = session(&db.login()).await;
        // All of this must also hold when the human throws away what is prepared.
        for _ in 0..2 {
            let found = described(&session, "SELECT * FROM shop.orders").await;
            use ColumnKind as K;
            let expected = [
                ("id", "bigint", K::Integer),
                ("price", "shop.price", K::Number),
                ("mail 🗓", "citext", K::Other),
                ("state", "shop.state", K::Other),
                ("states", "shop.state[]", K::Other),
                ("rate", "numeric(5,2)", K::Number),
                ("code", "character varying(10)", K::Text),
                ("paid", "boolean", K::Boolean),
                ("made", "timestamp(3) with time zone", K::TimestampTz),
                ("at", "timestamp without time zone", K::Timestamp),
                ("day", "date", K::Date),
                ("body", "jsonb", K::Json),
                ("raw", "bytea", K::Binary),
                ("took", "interval", K::Other),
                ("oid_of", "oid", K::Integer),
                ("score", "real", K::Number),
            ]
            .map(|(name, type_name, kind)| (name.to_owned(), type_name.to_owned(), kind));
            assert_eq!(found, expected);
            rows(&session, "DEALLOCATE ALL").await;
        }

        // The server does not tell the domain of an expression.
        let found = described(&session, "SELECT price + 1 AS a, 1 AS a, NULL, ROW(1) FROM shop.orders").await;
        let types: Vec<_> = found.iter().map(|(name, of, _)| (name.as_str(), of.as_str())).collect();
        assert_eq!(
            types,
            [("a", "numeric"), ("a", "integer"), ("?column?", "text"), ("row", "record")]
        );
    })
    .await;
}

#[tokio::test]
async fn as_many_columns_as_the_server_can_send() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let list: Vec<String> = (0..1_664).map(|at| at.to_string()).collect();
    let (end, rows) = run(&session, &format!("SELECT {}", list.join(", "))).await;
    assert_eq!((end, rows.rows()), (Ok(Extent::All), 1));
    assert_eq!(rows.column(1_663), [Some("1663".to_owned())]);
}

#[tokio::test]
async fn values_are_the_text_of_the_server() {
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let found = rows(
            &session,
            "SELECT 1.50::numeric, 'infinity'::date, true, '{1,NULL}'::int[], repeat('ế', 3), '\\x00ff'::bytea",
        )
        .await;
        assert_eq!(found, ["1.50 infinity t {1,NULL} ếếế \\x00ff"]);
    })
    .await;
}
