use std::sync::Arc;
use std::time::Duration;

use crate::{
    Actor, Hidden, MaskPlan, Masks, Progress, Reason, Revision, RunError, RunId, SourceId,
    StatementFacts, TabId, TabText, TextRange, Timestamp,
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
    /// Whether we know what is in its rows, so that agents may see them.
    pub check: ResultCheck,
    pub created_at: Timestamp,
    /// When the statement went to the server.
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
}

impl Run {
    /// What agents get of its rows, or why they get none. That agents see the source at all is for somebody else to know.
    pub fn for_agents(&self) -> Result<&Arc<Checked>, Reason> {
        if self.evicted {
            return Err(Reason::RowsGone);
        }
        self.checked()
    }

    /// The same for what the server said when the run failed. A message can have a value in it, so it waits for the same
    /// check. Unlike the rows it stays.
    pub fn error_for_agents(&self) -> Result<Option<&RunError>, Reason> {
        match &self.state {
            RunState::Finished(RunEnd::Failed(error)) => self.checked().map(|_| Some(error)),
            _ => Ok(None),
        }
    }

    fn checked(&self) -> Result<&Arc<Checked>, Reason> {
        match &self.check {
            ResultCheck::Done(checked) => Ok(checked),
            ResultCheck::UnderWay(_) => Err(Reason::BeingChecked),
            ResultCheck::Failed => Err(Reason::CheckFailed),
            ResultCheck::NotWanted => Err(Reason::LoadedBefore),
        }
    }

    /// Takes in what the runtime reports. Reports can pass each other on their way, so nothing known is lost and
    /// nothing goes back.
    pub(crate) fn learn(&mut self, progress: Progress, at: Timestamp) {
        let (tally, state) = match progress {
            Progress::Found(statement) => {
                self.statement.get_or_insert(statement);
                return;
            }
            Progress::Started => (self.tally, RunState::Running),
            Progress::Rows(tally) => (tally, RunState::Streaming),
            Progress::Paused { tally, left } => (tally, RunState::Paused { until: at + left }),
        };
        // Rows prove it as well, if they come first.
        self.started_at.get_or_insert(at);
        self.tally = self.tally.or_more(tally);
        if state.stage() >= self.state.stage() {
            self.state = state;
        }
    }

    pub(crate) fn finish(&mut self, end: RunEnd, at: Timestamp) {
        self.state = RunState::Finished(end);
        self.finished_at = Some(at);
    }
}

/// What is known about the columns of a result. Agents get values only from one that is [`Self::Done`]. The human never
/// waits for any of this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResultCheck {
    /// Agents could not see the source when this ran, so nobody looked, and nobody will. To share it, run it again.
    NotWanted,
    /// To be answered with [`Command::ResultChecked`](crate::Command::ResultChecked).
    UnderWay(CheckOrder),
    Done(Arc<Checked>),
    /// Without an answer, for example because the connection was lost. Can be tried again.
    Failed,
}

/// The masks that something has to be judged with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckOrder {
    /// No two orders have the same. An answer to an old one is about masks that do not hold any more, and nobody wants it.
    pub number: u64,
    pub masks: Arc<Masks>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// Says why a column is masked.
    pub facts: StatementFacts,
    pub masks: MaskPlan,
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
    page: u64,
}

impl RunLimits {
    pub const MOST_ROWS: u64 = 1_000_000;

    /// Pauses after this many rows, at least 1 and at most [`Self::MOST_ROWS`]. "Load more" reads as many again.
    pub fn rows(rows: u64) -> Self {
        let rows = rows.clamp(1, Self::MOST_ROWS);
        Self { rows, page: rows }
    }

    /// For a run that starts again because somebody wants one page more than the `loaded` rows. Its pages stay as large
    /// as they were.
    pub fn with_another_page(self, loaded: u64) -> Self {
        let rows = loaded.saturating_add(self.page);
        Self {
            rows: rows.min(Self::MOST_ROWS),
            page: self.page,
        }
    }

    /// Where the run pauses for the first time.
    pub const fn max_rows(self) -> u64 {
        self.rows
    }

    /// How many more there are with every "Load more".
    pub const fn page(self) -> u64 {
        self.page
    }
}

/// What a human's run gets: as many as a page in DataGrip, by the user's wish.
impl Default for RunLimits {
    fn default() -> Self {
        Self::rows(500)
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

impl Tally {
    pub(crate) fn or_more(self, other: Self) -> Self {
        Self {
            rows: self.rows.max(other.rows),
            took: self.took.max(other.took),
        }
    }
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

impl RunState {
    /// No report moves a run to a lower one. Only "Load more" does, from a pause back to the rows.
    fn stage(&self) -> u8 {
        match self {
            Self::Queued => 0,
            Self::Running => 1,
            Self::Streaming => 2,
            Self::Paused { .. } => 3,
            Self::Cancelling(_) => 4,
            Self::Finished(_) => 5,
        }
    }
}

/// How a run ended. Rows that had arrived stay, whichever it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunEnd {
    Succeeded(Extent),
    Failed(RunError),
    /// The server has stopped it, or never got it.
    Cancelled(CancelReason),
    /// The server did not answer when it was asked to stop, and the connection was closed. The statement may still run
    /// there. Without a reason nobody cancelled it: the limit was reached, or the memory for results was full.
    Abandoned(Option<CancelReason>),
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
    /// The human was asked for the password of the source and did not want to connect.
    NoPassword,
}
