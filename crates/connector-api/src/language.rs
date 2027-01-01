use std::fmt;
use std::sync::Arc;

use crate::{Answer, StatementClass, TextRange};

/// Reads query text. Pure functions without network, but not free: for a long text call them off the UI thread.
pub trait Language: Send + Sync {
    /// Every statement, in the order of the text. What cannot be parsed is a statement too, so that the server can
    /// explain what is wrong with it.
    fn split(&self, text: &str) -> Vec<StatementSpan>;

    /// What the grammar alone says about one statement.
    fn quick_look(&self, statement: &str) -> QuickLook;

    /// The colors of one line, for an editor that draws only the lines it shows and reads on from the line that
    /// changed. The only method for the UI thread: it takes as long as the line is.
    ///
    /// `line` includes its line break. `above` is what this method returned for the line above, and the default for the
    /// first line. What is found goes into `found` in the order of the line, without overlap. Everything else, such as
    /// names, has no color.
    fn color(
        &self,
        line: &str,
        above: &LineState,
        found: &mut Vec<(TextRange, Syntax)>,
    ) -> LineState;
}

/// What a piece of query text is, if it has a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    Keyword,
    String,
    /// Parameters too.
    Number,
    Comment,
}

/// What the lines above say about a line, such as that it stands in a comment. Only the [`Language`] that made it can
/// read it. Two that are equal color the same text in the same way, so an editor can stop there.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct LineState {
    pub code: u64,
    /// What ends the open string, if that is not always the same.
    pub until: Option<Arc<str>>,
}

/// `until` is from the text of the person, which never goes into a log.
impl fmt::Debug for LineState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LineState")
            .field("code", &self.code)
            .field("until", &self.until.as_ref().map(|until| until.len()))
            .finish()
    }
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
