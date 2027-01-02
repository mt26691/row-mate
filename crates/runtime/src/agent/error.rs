use std::time::Duration;

use serde::Serialize;
use tandem_core::{AgentMode, Code, Reason};

use super::{Count, Words};

/// What an agent is told if it does not get what it asked for. As JSON it has the form that `MCP.md` describes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AgentError {
    pub code: Code,
    /// Can name tables and columns, so it is for the agent and not for a log.
    pub message: Words,
    /// What to do now.
    pub hint: Words,
    pub retry: Retry,
}

/// Whether the same call can work later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Retry {
    No,
    Now,
    AfterChange,
}

impl AgentError {
    /// Every error with this code can be tried again in the same way.
    pub(super) fn new(code: Code, message: Words, hint: Words) -> Self {
        Self {
            code,
            message,
            hint,
            retry: match code {
                Code::NotAllowed
                | Code::NotFound
                | Code::NotShared
                | Code::PausedByHuman
                | Code::RejectedByHuman => Retry::No,
                Code::NotCheckedYet | Code::RateLimited => Retry::Now,
                Code::Conflict
                | Code::DatabaseError
                | Code::SourceUnavailable
                | Code::StaleResult
                | Code::SyntaxError
                | Code::Timeout => Retry::AfterChange,
            },
        }
    }
}

impl AgentError {
    /// `None` if it has to wait for its own calls, and not for a minute to pass.
    pub(super) fn too_many(wait: Option<Duration>) -> Self {
        let hint = match wait {
            Some(wait) => Words::from([
                "Try again in ".into(),
                Count::seconds(wait).into(),
                " seconds.".into(),
            ]),
            None => "Wait for an answer before you ask for more.".into(),
        };
        let message = "You have called too often, or too much at once.";
        Self::new(Code::RateLimited, message.into(), hint)
    }
}

impl From<Reason> for AgentError {
    fn from(reason: Reason) -> Self {
        let (message, hint) = match &reason {
            Reason::TooManyCalls { .. } => return Self::too_many(None),
            Reason::AsksTooMuch => (
                "There are too many names in this call, or they are too long.",
                "Ask for fewer things in one call.",
            ),
            Reason::TookTooLong => (
                "Tandem could not answer in time.",
                "Ask again, and for less if you can.",
            ),
            Reason::Broken => (
                "Tandem itself has a fault here.",
                "Tell the human. The log of Tandem says where it is.",
            ),
            Reason::UnknownClient => (
                "Tandem does not know this token. It may have been revoked.",
                "Ask the human to connect you again in Tandem.",
            ),
            Reason::Paused => (
                "The human has paused agents.",
                "Stop here and tell the human. They can resume agents in Tandem.",
            ),
            Reason::Stopped => (
                "Agents are stopped, because Tandem cannot tell what they may do or cannot record what they do.",
                "Tell the human. Tandem says what is wrong.",
            ),
            // A source that is off must not give itself away by another answer.
            Reason::NoSuchThing | Reason::Mode(AgentMode::Off) => (
                "There is nothing with this id or name.",
                "Call sources_list or workspace_context to see what there is.",
            ),
            Reason::Mode(AgentMode::Draft) => (
                "This source is in Draft, and agents run nothing there.",
                "Show the statement to the human, who can run it.",
            ),
            Reason::Mode(AgentMode::Read | AgentMode::WriteWithApproval) => (
                "The mode of this source does not allow that.",
                "Show the statement to the human, who can run it.",
            ),
            Reason::NotBuilt => (
                "This version of Tandem cannot do that yet.",
                "Tell the human what you wanted to do.",
            ),
            Reason::WorkIsHidden => (
                "The human does not share the tabs and results of this source.",
                "Ask the human for what you need.",
            ),
            Reason::LoadedBefore => (
                "This result is from before agents could see the source.",
                "Ask the human to run it again.",
            ),
            Reason::BeingChecked => (
                "Tandem is still checking what of this result may be shown.",
                "Ask again in a moment.",
            ),
            Reason::CheckFailed => (
                "Tandem could not check this result, so nothing of it is shown.",
                "Ask the human to run it again.",
            ),
            Reason::ColumnsNotKnown => (
                "Tandem has not read yet which columns of this source are masked, so nothing of it is shown.",
                "Ask again in a moment. If that does not help, tell the human.",
            ),
            Reason::RowsGone => (
                "The rows of this result are not in memory any more.",
                "Ask the human to run it again.",
            ),
            Reason::TabClosed => (
                "The human has closed this tab.",
                "Call workspace_context to see what is open.",
            ),
            Reason::OlderRun => (
                "There is a newer run in this tab.",
                "Call tab_read for the newest one.",
            ),
            Reason::NotKnown(_) => (
                "Tandem could not tell what this statement does.",
                "Show the statement to the human, who can run it.",
            ),
        };
        Self::new(reason.code(), message.into(), hint.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_that_is_off_answers_like_one_that_never_was() {
        let off = AgentError::from(Reason::Mode(AgentMode::Off));
        assert_eq!(off, Reason::NoSuchThing.into());
        assert_eq!(off.code, Code::NotFound);
    }

    #[test]
    fn a_log_does_not_get_the_words() {
        let error = AgentError::new(Code::SyntaxError, "zq-marker".into(), "zq-marker".into());
        assert!(!format!("{error:?}").contains("zq-marker"));
    }
}
