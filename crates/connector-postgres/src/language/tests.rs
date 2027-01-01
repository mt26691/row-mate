mod color;
mod look;
mod properties;
pub(crate) mod psql;
mod reach;
mod split;

use tandem_connector_api::{Language, StatementSpan};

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
