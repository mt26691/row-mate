//! Running the statement of a result once more.

use crate::desk::Desk;
use gpui_kit::{App, Entity};
use tandem_core::{
    Command, Rejection, Run, RunLimits, RunTarget, Tab, TabId, TabText, TextRange, Workspace,
};

/// What to send so that exactly the statement of this run runs again. `None` if it no longer stands in the text: a
/// person presses Run to see these rows again, and must not get those of another statement.
pub fn target(workspace: &Workspace, tab: TabId, run: &Run) -> Option<RunTarget> {
    let Tab { text, revision, .. } = &**workspace.tab(tab)?;
    if *revision == run.revision {
        return Some(run.target);
    }
    let statement = run.statement?;
    find(&run.text, statement, text).map(RunTarget::Selection)
}

/// Whether the person sees another text now than the one that ran.
pub fn has_changed(workspace: &Workspace, tab: TabId, run: &Run) -> bool {
    // Comparing takes longer the longer the text is, and most of the time nothing has changed.
    workspace
        .tab(tab)
        .is_some_and(|tab| tab.revision != run.revision && tab.text != run.text)
}

/// Looks where it was, and where it is when only the text before it has changed. Anything else would take a parser.
fn find(before: &TabText, statement: TextRange, now: &TabText) -> Option<TextRange> {
    if !statement.fits(before) {
        return None;
    }
    let sent = before.slice(statement.start()..statement.end());
    let behind = before.len() - statement.end();
    let end = now.len().checked_sub(behind);
    let moved = end.and_then(|end| Some((end.checked_sub(sent.len())?, end)));
    [Some((statement.start(), statement.end())), moved]
        .into_iter()
        .flatten()
        .map(|(start, end)| TextRange::new(start, end))
        .find(|range| range.fits(now) && now.slice(range.start()..range.end()) == sent)
}

pub fn run(
    desk: &Entity<Desk>,
    tab: TabId,
    target: RunTarget,
    limits: RunLimits,
    cx: &mut App,
) -> Result<(), Rejection> {
    let revision = desk.read(cx).workspace().tab(tab).map(|tab| tab.revision);
    let command = Command::RunTab {
        tab,
        revision: revision.ok_or(Rejection::UnknownTab)?,
        target,
        limits,
        reason: None,
    };
    desk.update(cx, |desk, cx| desk.send(command, cx))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(before: &str, statement: &str, now: &str) -> Option<String> {
        let start = before.find(statement).unwrap();
        let range = TextRange::new(start, start + statement.len());
        let found = find(&before.into(), range, &now.into())?;
        Some(now[found.start()..found.end()].to_owned())
    }

    #[test]
    fn a_statement_is_found_while_it_still_stands_in_the_text() {
        let before = "SELECT 1; SELECT 'Hằng'; SELECT 3";
        for now in [
            before,
            "SELECT 1; SELECT 'Hằng'; SELECT 3, 4",
            "-- các đơn hàng\nSELECT 1; SELECT 'Hằng'; SELECT 3",
            "SELECT 'Hằng'; SELECT 3",
        ] {
            let found = found(before, "SELECT 'Hằng'", now);
            assert_eq!(found.as_deref(), Some("SELECT 'Hằng'"), "{now}");
        }
    }

    #[test]
    fn another_statement_in_its_place_is_not_taken_for_it() {
        let before = "SELECT 1; SELECT 'Hằng'; SELECT 3";
        for now in [
            "",
            "SELECT 1",
            "SELECT 1; SELECT 'Hoàn'; SELECT 3",
            "SELECT 1; DELETE 'Hằng'; SELECT 3",
            "ằằằằằằằằằằằằằằằằằằằằằằằằ",
        ] {
            assert_eq!(found(before, "SELECT 'Hằng'", now), None, "{now}");
        }
    }
}
