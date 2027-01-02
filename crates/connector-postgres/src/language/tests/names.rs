//! Quotes only where a name needs them. The server decides what a name is, so it is asked.

use tandem_connector_api::{Extent, Language, RelationRef, StatementWish};
use tandem_testkit::{Database, on_each_version};

use crate::language::PostgresLanguage;
use crate::language::name::RESERVED;
use crate::language::{is_reserved, quote_name};
use crate::read::tests::{rows, run, session};

fn open(schema: &str, name: &str) -> String {
    PostgresLanguage.build(&StatementWish::OpenTable(RelationRef {
        number: None,
        schema: Some(schema.into()),
        name: name.into(),
    }))
}

#[test]
fn a_human_reads_what_is_written() {
    for (schema, name, expected) in [
        ("shop", "orders", "SELECT * FROM shop.orders;"),
        ("public", "đơn_hàng", "SELECT * FROM public.đơn_hàng;"),
        ("shop", "order_2$", "SELECT * FROM shop.order_2$;"),
        ("_x", "json", "SELECT * FROM _x.json;"),
        ("shop", "Orders", "SELECT * FROM shop.\"Orders\";"),
        ("shop", "user", "SELECT * FROM shop.\"user\";"),
        ("left", "a b", "SELECT * FROM \"left\".\"a b\";"),
        ("a.b", "a\"b", "SELECT * FROM \"a.b\".\"a\"\"b\";"),
        ("shop", "2026", "SELECT * FROM shop.\"2026\";"),
        ("shop", "Đơn", "SELECT * FROM shop.\"Đơn\";"),
    ] {
        assert_eq!(open(schema, name), expected);
    }
    let here = StatementWish::OpenTable(RelationRef {
        number: None,
        schema: None,
        name: "order".into(),
    });
    assert_eq!(PostgresLanguage.build(&here), "SELECT * FROM \"order\";");
}

#[test]
fn a_name_alone_is_written_as_in_a_statement() {
    let name = |schema: Option<&str>, name: &str| {
        PostgresLanguage.name(&RelationRef {
            number: None,
            schema: schema.map(Into::into),
            name: name.into(),
        })
    };
    assert_eq!(name(Some("public"), "orders"), "public.orders");
    assert_eq!(
        name(Some("Sales"), "Order \"Items\""),
        "\"Sales\".\"Order \"\"Items\"\"\""
    );
    assert_eq!(name(None, "user"), "\"user\"");
}

/// The list of words is a copy, and every version of the server has its own.
#[tokio::test]
async fn the_words_are_those_of_the_servers() {
    on_each_version(async |db| {
        let words = db
            .value("SELECT string_agg(word || ' ' || (catcode IN ('R', 'T')), ',') FROM pg_get_keywords()")
            .await;
        for word in words.split(',') {
            let (word, is_reserved_there) = word.split_once(' ').unwrap();
            // Came with 16.
            let expected = is_reserved_there == "true" || (db.version() == 15 && word == "system_user");
            assert_eq!(is_reserved(word), expected, "{word}");
        }
    })
    .await;
    let db = Database::on(19).await;
    let all = "SELECT count(*) FROM pg_get_keywords() WHERE catcode IN ('R', 'T')";
    let all: usize = db.value(all).await.parse().unwrap();
    assert_eq!(all, RESERVED.len());
}

/// Every keyword, and names of all kinds, as a schema, a table and a column. What we write has to lead there.
#[tokio::test]
async fn the_server_finds_what_we_write() {
    const DIFFICULT: &[&str] = &[
        "orders",
        "Orders",
        "ORDERS",
        "đơn_hàng",
        "Đơn hàng",
        "ĐƠN_HÀNG",
        "ế",
        "Ế",
        "e\u{301}",
        "ß",
        "ª",
        "İ",
        "ı",
        "ǆ",
        "ǅ",
        "注文",
        "طلب",
        "заказ",
        "Заказ",
        "a b",
        "a\u{a0}b",
        "a\u{200b}b",
        "a.b",
        "a\"b",
        "\"",
        "'",
        "a'b",
        "a;b",
        "--",
        "/*",
        "*/",
        "$$",
        "$1",
        "a$b",
        "a$$b",
        "$a$",
        "1",
        "1a",
        "a1",
        "_",
        "_1",
        "²",
        "a²",
        "٣",
        "a٣",
        "🧾",
        "a🧾",
        " ",
        " a",
        "a ",
        "\t",
        "a\nb",
        "a\\b",
        "\\",
        "E",
        "e",
        "U&",
        "b",
        "x",
        "n",
        "?",
        "a?",
        ":a",
        "@",
        "%s",
        "*",
        "\u{feff}",
        "a\u{feff}",
        "ﬁ",
        "ℵ",
        "\u{3a9}",
        "\u{2126}",
    ];
    on_each_version(async |db| {
        let keywords = db.value("SELECT string_agg(word, ' ') FROM pg_get_keywords()").await;
        let names: Vec<&str> = keywords.split(' ').chain(DIFFICULT.iter().copied()).collect();
        // Quoted here in the simplest way, so that it is there for certain.
        let quoted = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
        let make: Vec<String> = names
            .iter()
            .map(|name| {
                let name = quoted(name);
                format!("CREATE SCHEMA {name}; CREATE TABLE {name}.{name} ({name} int); CREATE TABLE public.{name} ()")
            })
            .collect();
        db.execute(&make.join(";")).await;
        let session = session(&db.login()).await;
        for name in names {
            let (end, found) = run(&session, &open(name, name)).await;
            assert_eq!(end, Ok(Extent::All), "{name:?}");
            assert_eq!(found.columns().unwrap()[0].name, name.into());
            // Without a schema, and as a column.
            let name = quote_name(name);
            let text = format!("SELECT t.{name}, {name} FROM {name}.{name} AS t WHERE {name} IS NULL");
            assert_eq!(rows(&session, &text).await, [""; 0], "{text}");
            assert_eq!(rows(&session, &format!("SELECT count(*) FROM {name}")).await, ["0"], "{name}");
        }
    })
    .await;
}
