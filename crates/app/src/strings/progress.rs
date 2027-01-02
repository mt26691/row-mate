//! How far the newest run of a tab has come.

use super::{numbers, password};
use std::time::Duration;
use tandem_core::{CancelReason, Extent, Run, RunEnd, RunError, RunState};

/// What a screen reader calls the lower half of a tab.
pub const RESULTS: &str = "Results";

pub const NOTHING_YET: &str = "Nothing has run here yet";
pub const HOW_TO_RUN: &str =
    "Put the cursor in a statement. The bracket beside the line numbers shows what will run.";

pub const CONNECTING: &str = "Waiting for a connection";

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
            CONNECTING,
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
        _ if had_no_password(run) => {
            said(password::NOT_CONNECTED, password::needs_password(source))
        }
        // The server can know who wanted to log in, but not the statement. The time is how long it waited for a
        // connection.
        RunEnd::Cancelled(_) if run.started_at.is_none() => said(
            "Cancelled",
            format!("The statement was not sent to {source}."),
        ),
        RunEnd::Cancelled(_) => said(format!("Cancelled after {}", took(run)), arrived(run)),
        RunEnd::Abandoned(reason) => {
            let closed = format!(
                "{source} did not react for 5 s, so Tandem closed the connection. The statement may still run there."
            );
            match reason {
                Some(_) => said("Cancel got no answer", format!("{closed} {}", arrived(run))),
                None => said(format!("Stopped after {rows}"), closed),
            }
        }
        RunEnd::Failed(_) => said("The run failed", how_far(run, source)),
    }
}

/// Whether the human was asked for the password and did not want to connect.
pub fn had_no_password(run: &Run) -> bool {
    run.state == RunState::Finished(RunEnd::Cancelled(CancelReason::NoPassword))
}

/// How far a run came that failed, and nothing for another. Why it did is in [`super::errors`].
pub fn how_far(run: &Run, source: &str) -> String {
    let RunState::Finished(RunEnd::Failed(error)) = &run.state else {
        return String::new();
    };
    let lost = *error == RunError::ConnectionLost;
    match run.started_at {
        // The server may have been asked what it is.
        _ if matches!(error, RunError::Refused(_)) => "The statement was not run.".to_owned(),
        None => format!("The statement was not sent to {source}."),
        // What is said about a lost connection names the rows.
        Some(_) if lost => format!("Failed after {}.", took(run)),
        Some(_) => format!("Failed after {}. {}", took(run), arrived(run)),
    }
}

fn arrived(run: &Run) -> String {
    match run.tally.rows {
        0 => "No rows had arrived.".to_owned(),
        rows => format!("{} had arrived.", numbers::rows(rows)),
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
