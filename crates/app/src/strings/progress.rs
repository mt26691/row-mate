//! How far the newest run of a tab has come.

use super::numbers;
use std::time::Duration;
use tandem_core::{ConnectError, Extent, Refusal, Run, RunEnd, RunError, RunState};

/// What a screen reader calls the lower half of a tab.
pub const RESULTS: &str = "Results";

pub const NOTHING_YET: &str = "Nothing has run here yet";
pub const HOW_TO_RUN: &str =
    "Put the cursor in a statement. The bracket beside the line numbers shows what will run.";

/// In the place of its name, should it be gone.
pub const THE_SOURCE: &str = "The source";

/// A short line, and one below it that says more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub title: String,
    pub more: String,
}

fn said(title: impl Into<String>, more: impl Into<String>) -> Said {
    Said {
        title: title.into(),
        more: more.into(),
    }
}

/// `since` is how long the run has been in the state it is in, and while it works, how long it has worked.
pub fn of(run: &Run, source: &str, since: Duration) -> Said {
    let rows = numbers::rows(run.tally.rows);
    match &run.state {
        RunState::Queued => said(
            "Waiting for a connection",
            format!("{source} is opening a session for this tab."),
        ),
        RunState::Running => said(
            format!("Running for {}", numbers::so_far(since)),
            format!("Waiting for the first row from {source}."),
        ),
        RunState::Streaming => said(
            format!("{rows} so far"),
            format!("Running for {}", numbers::so_far(since)),
        ),
        RunState::Paused { .. } => said(format!("{rows}, more available"), took(run)),
        RunState::Cancelling(_) => said(
            "Cancelling…",
            format!(
                "{source} was asked to stop {} s ago. After 5 s Tandem closes the connection.",
                since.as_secs()
            ),
        ),
        RunState::Finished(end) => over(run, end, source, &rows),
    }
}

fn over(run: &Run, end: &RunEnd, source: &str, rows: &str) -> Said {
    match end {
        RunEnd::Succeeded(Extent::All) => said(format!("{rows}, all loaded"), took(run)),
        RunEnd::Succeeded(Extent::Limit) => said(format!("{rows}, more available"), took(run)),
        RunEnd::Succeeded(Extent::Memory) => said(
            format!("Stopped after {rows}"),
            "The memory for results is full. More rows are available.",
        ),
        // Nothing reached the server, and the time is how long it waited for a connection.
        RunEnd::Cancelled(_) if run.started_at.is_none() => {
            said("Cancelled", format!("Nothing was sent to {source}."))
        }
        RunEnd::Cancelled(_) => said(
            format!("Cancelled after {}", took(run)),
            match run.tally.rows {
                0 => "No rows had arrived.".to_owned(),
                _ => format!("{rows} had arrived."),
            },
        ),
        RunEnd::Failed(RunError::ConnectionLost) if run.tally.rows == 0 => said(
            "The run failed",
            format!("The connection to {source} was lost before the first row."),
        ),
        RunEnd::Failed(RunError::ConnectionLost) => {
            said(format!("Connection lost after {rows}"), "More rows exist.")
        }
        RunEnd::Failed(error) => said("The run failed", why(error, source)),
    }
}

/// T117 puts more in the place of these: what to do about it, and the mark in the text.
fn why(error: &RunError, source: &str) -> String {
    match error {
        RunError::Connect(ConnectError { message, .. }) => {
            format!("There is no connection to {source}: {message}")
        }
        RunError::ConnectionLost => format!("The connection to {source} was lost."),
        RunError::Database(error) => {
            format!("{source} answered {}: {}", error.code, error.message)
        }
        RunError::Refused(Refusal::NoStatement) => {
            "There is no statement at the cursor. Nothing was sent.".to_owned()
        }
        RunError::Refused(Refusal::SeveralStatements) => {
            "This is more than one statement, and one run is one. Nothing was sent.".to_owned()
        }
        RunError::Refused(Refusal::OnlyReads) => {
            "This version only reads, and the statement may change something. Nothing was sent."
                .to_owned()
        }
        RunError::Broken => "The fault is in Tandem and not in the statement.".to_owned(),
    }
}

pub fn took(run: &Run) -> String {
    let between = || Some(run.finished_at?.since(run.started_at?));
    let time = match run.tally.took {
        Duration::ZERO => between().unwrap_or_default(),
        took => took,
    };
    numbers::took(time)
}
