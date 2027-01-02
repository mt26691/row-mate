mod color;
mod look;
mod names;
mod properties;
pub(crate) mod psql;
mod queue;
mod reach;
mod split;

use tandem_connector_api::{Language, RelationRef, StatementClass, StatementSpan, StatementWish};

use super::PostgresLanguage;

fn split(text: &str) -> Vec<StatementSpan> {
    PostgresLanguage.split(text)
}

/// What runs, one text for each statement.
fn statements(text: &str) -> Vec<&str> {
    split(text)
        .iter()
        .map(|statement| &text[statement.range.start()..statement.range.end()])
        .collect()
}

/// A name can hold anything, and a click on a table must never run more than one read.
#[test]
fn opening_a_table_is_one_read_whatever_its_name_is() {
    for name in [
        "orders",
        "Order Items",
        "user",
        "x\"; DROP TABLE y; --",
        "đơn hàng",
        "a.b",
        "'",
        "/*",
    ] {
        let wish = StatementWish::OpenTable(RelationRef {
            number: None,
            schema: Some(name.into()),
            name: name.into(),
        });
        let text = PostgresLanguage.build(&wish);
        let found = statements(&text);
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(format!("{};", found[0]), text);
        let class = PostgresLanguage.quick_look(found[0]).class;
        assert_eq!(class, StatementClass::Read, "{text}");
    }
}
