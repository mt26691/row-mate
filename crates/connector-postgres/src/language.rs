//! Reads and looks at SQL text. Needs no server.

mod color;
mod look;
mod name;
mod parser;
pub(crate) mod plan;
mod scan;
mod split;
#[cfg(test)]
pub(crate) mod tests;
mod words;

#[cfg(test)]
pub(crate) use parser::on_the_thread_of_the_parser;
pub(crate) use parser::{later, tokens};
use tandem_connector_api::{
    Language, LineState, QuickLook, RelationRef, StatementSpan, StatementWish, Syntax, TextRange,
};

pub(crate) use name::{is_reserved, quote_name};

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

    fn build(&self, wish: &StatementWish) -> String {
        match wish {
            StatementWish::OpenTable(table) => format!("SELECT * FROM {};", self.name(table)),
        }
    }

    fn name(&self, name: &RelationRef) -> String {
        let itself = quote_name(&name.name);
        match &name.schema {
            Some(schema) => format!("{}.{itself}", quote_name(schema)),
            None => itself.into_owned(),
        }
    }

    fn color(
        &self,
        line: &str,
        above: &LineState,
        found: &mut Vec<(TextRange, Syntax)>,
    ) -> LineState {
        color::color(line, above, found)
    }
}
