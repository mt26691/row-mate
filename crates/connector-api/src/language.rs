use crate::{Answer, RelationRef, StatementClass, TextRange};

/// Reads and writes query text. Pure functions without network, but not free: for a long text call them off the UI thread.
pub trait Language: Send + Sync {
    /// Every statement, in the order of the text. What cannot be parsed is a statement too, so that the server can
    /// explain what is wrong with it.
    fn split(&self, text: &str) -> Vec<StatementSpan>;

    /// What the grammar alone says about one statement.
    fn quick_look(&self, statement: &str) -> QuickLook;

    /// Writes the statement that somebody wishes for, with its semicolon. Names are quoted where they need it, and only
    /// there, because the human reads and edits it.
    ///
    /// The same wish always gives the same text. So a tab that still has exactly this text was not changed since.
    fn build(&self, wish: &StatementWish) -> String;
}

/// What a statement is to do, without knowing how the server wants it written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatementWish {
    /// All columns and rows, such as `SELECT * FROM public.orders;`. The limit of the run ends it, not the text.
    OpenTable(RelationRef),
}

/// Where a statement stands in the text it was found in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatementSpan {
    /// The statement itself, without its semicolon and the space around it. This is what runs and what the bracket
    /// marks.
    pub range: TextRange,
    /// Where a cursor means this statement: `range` and what is near enough, such as the semicolon and the line below.
    pub reach: TextRange,
}

/// The statement that a cursor means. Where two touch, it is the one above.
///
/// The bracket in the editor and the run both ask here. If each had its own rule, another statement than the marked one
/// could run.
pub fn statement_at(statements: &[StatementSpan], cursor: usize) -> Option<&StatementSpan> {
    statements
        .iter()
        .find(|statement| statement.reach.touches(cursor))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuickLook {
    /// `Read` only if the grammar leaves no doubt. A function call does, and so does text that does not parse: both are
    /// `Unknown`.
    pub class: StatementClass,
    /// An `UPDATE` or `DELETE` without a condition, also inside a CTE.
    pub missing_where: Answer,
}
