use std::ops::Range;
use std::sync::Arc;

use tandem_connector_api::{Connector, Language, Statement, StatementSpan, statement_at};
use tandem_core::{Refusal, Rope, Run, RunError, RunTarget, TextRange};

use crate::guard::blocking;

/// The one statement that a run is about, and where it stands in the text of the run.
pub(crate) async fn find(
    connector: Arc<dyn Connector>,
    run: Arc<Run>,
) -> Result<(TextRange, Statement), RunError> {
    blocking(move || look_up(&*connector.language(), &run.text, run.target))
        .await
        .unwrap_or(Err(RunError::Broken))
}

fn look_up(
    language: &dyn Language,
    text: &Rope,
    target: RunTarget,
) -> Result<(TextRange, Statement), RunError> {
    let (piece, before) = match target {
        RunTarget::Selection(range) => (text.slice(range).to_string(), range.start()),
        RunTarget::AtCursor(_) | RunTarget::All => (text.to_string(), 0),
    };
    let found = language.split(&piece);
    let range = match (target, found.as_slice()) {
        (RunTarget::AtCursor(at), found) => statement_at(found, at).map(|span| span.range),
        (RunTarget::Selection(_) | RunTarget::All, [StatementSpan { range, .. }]) => Some(*range),
        (RunTarget::Selection(_) | RunTarget::All, []) => None,
        (RunTarget::Selection(_) | RunTarget::All, _) => {
            return Err(RunError::Refused(Refusal::SeveralStatements));
        }
    };
    let range = range.ok_or(RunError::Refused(Refusal::NoStatement))?;
    let statement = piece.get(Range::from(range)).ok_or(RunError::Broken)?;
    Ok((
        TextRange::new(before + range.start(), before + range.end()),
        Statement {
            text: statement.into(),
        },
    ))
}
