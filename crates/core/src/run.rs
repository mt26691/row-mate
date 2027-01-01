use std::time::Duration;

use crate::{
    Actor, Hidden, Revision, RunError, RunId, SourceId, TabId, TabText, TextRange, Timestamp,
};

/// One statement that was, is or will be run. Later changes to the tab do not reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: RunId,
    pub tab: TabId,
    pub source: SourceId,
    pub actor: Actor,
    pub revision: Revision,
    /// The whole text of the tab at `revision`.
    pub text: TabText,
    pub target: RunTarget,
    /// Where in `text` the statement stands. `None` until the runtime has found it, because that takes a parser.
    pub statement: Option<TextRange>,
    pub limits: RunLimits,
    /// What an agent gave as its reason.
    pub reason: Option<Hidden<String>>,
    pub state: RunState,
    pub tally: Tally,
    /// Its rows are no longer in memory.
    pub evicted: bool,
    pub created_at: Timestamp,
    /// When the statement went to the server.
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
}

/// What the sender wants to run, in the text it saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunTarget {
    /// The statement that the cursor at this byte belongs to.
    AtCursor(usize),
    Selection(TextRange),
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunLimits {
    rows: u64,
}

impl RunLimits {
    pub const MOST_ROWS: u64 = 1_000_000;

    /// Pauses after this many rows, at least 1 and at most [`Self::MOST_ROWS`]. "Load more" reads as many again.
    pub fn rows(rows: u64) -> Self {
        Self {
            rows: rows.clamp(1, Self::MOST_ROWS),
        }
    }

    pub const fn max_rows(self) -> u64 {
        self.rows
    }
}

/// What a human's run gets.
impl Default for RunLimits {
    fn default() -> Self {
        Self { rows: 10_000 }
    }
}

/// How far a run has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Loaded so far, all together.
    pub rows: u64,
    /// Time spent working. Pauses at the limit do not count, or a run of 20 ms would seem to take a minute.
    pub took: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunState {
    /// Waits for a connection.
    Queued,
    Running,
    /// Rows are arriving.
    Streaming,
    /// The limit is reached and more rows exist. Until then "Load more" goes on, afterwards the run is over.
    Paused {
        until: Timestamp,
    },
    /// The server was asked to stop and has not answered yet.
    Cancelling(CancelReason),
    /// Nothing leaves this state.
    Finished(RunEnd),
}

/// How a run ended. Rows that had arrived stay, whichever it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunEnd {
    Succeeded(Extent),
    Failed(RunError),
    Cancelled(CancelReason),
}

/// How much of a result was loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    All,
    /// Stopped at the limit. More rows exist.
    Limit,
    /// Stopped because the memory for results is full. More rows exist.
    Memory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelReason {
    ByHuman,
    ByAgent,
    AgentsPaused,
    TextChanged,
    ValuesChanged,
    SourceChanged,
    /// The statement does something else than what was approved.
    FactsChanged,
    /// The human ran the statement, or something else in the same tab.
    RunByHuman,
    /// Nobody decided within 30 minutes.
    Expired,
    ModeLowered,
    ClientRevoked,
    TabClosed,
}
