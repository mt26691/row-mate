//! The SQL editor and the row above it.

use tandem_core::{Rejection, RunTarget};

/// What a screen reader calls the text.
pub const SQL: &str = "SQL";
pub const WRITE_HERE: &str = "Write SQL here.";

pub const RUN: &str = "Run";
pub const CANCEL: &str = "Cancel";

/// What the bracket means, for a screen reader. Lines count from 1.
pub fn will_run(first: usize, last: usize) -> String {
    match first == last {
        true => format!("Run sends line {first}"),
        false => format!("Run sends lines {first} to {last}"),
    }
}

pub fn nothing_to_run(empty: bool, target: RunTarget) -> &'static str {
    match target {
        _ if empty => "There is nothing to run yet. Write a statement first.",
        RunTarget::AtCursor(_) | RunTarget::All => {
            "There is no statement at the cursor. Put it into the one you want to run."
        }
        RunTarget::Selection(_) => "There is no statement in the selection.",
    }
}

pub const SEVERAL_SELECTED: &str =
    "Several statements are selected. This version runs one at a time.";

pub const TEXT_JUST_CHANGED: &str = "The text just changed. Press again.";

pub fn run_refused(rejection: Rejection) -> &'static str {
    match rejection {
        Rejection::OldRevision { .. } | Rejection::OutsideText => TEXT_JUST_CHANGED,
        Rejection::AlreadyRunning(_) => "The last statement is not over yet. Cancel it first.",
        Rejection::UnknownSource => "The source of this tab is gone. Nothing was sent.",
        Rejection::TooLate => "The source of this tab is being removed. Nothing was sent.",
        Rejection::UnknownTab => "This tab is closed. Nothing was sent.",
        // None of them can come from here. If one does, the fault is ours and not in the statement.
        Rejection::NotAllowed
        | Rejection::UnknownRun
        | Rejection::UnknownGroup
        | Rejection::IdTaken
        | Rejection::UnknownClient
        | Rejection::AgentsNotKnown
        | Rejection::NotOffered
        | Rejection::OtherKind
        | Rejection::NeedsNoPassword
        | Rejection::OtherInstance
        | Rejection::AsksFirst
        | Rejection::Refused(_) => "Tandem could not start this. Nothing was sent.",
    }
}

pub const TOO_LATE_TO_CANCEL: &str = "It was over before you cancelled it.";
