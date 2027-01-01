//! Reads and looks at SQL text. Needs no server.

mod look;
mod parser;
pub(crate) mod plan;
mod scan;
mod split;
#[cfg(test)]
pub(crate) mod tests;

use tandem_connector_api::{Language, QuickLook, StatementSpan};

/// SQL as PostgreSQL 15 to 19 reads it, in UTF-8 and with `standard_conforming_strings` on. A session can lose both, so
/// whoever sends a text sets them directly before it, see `read.rs`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PostgresLanguage;

impl Language for PostgresLanguage {
    fn split(&self, text: &str) -> Vec<StatementSpan> {
        split::split(text)
    }

    /// `:name` is no SQL, so a statement with such a parameter is `Unknown`. Pass the text that goes to the server, in
    /// which it is `$1`. More than 1 MB is not looked at and `Unknown` too.
    fn quick_look(&self, statement: &str) -> QuickLook {
        look::look(statement)
    }
}
