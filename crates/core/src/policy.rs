//! What agents may do with a source, and what became of the question whether a statement may run. Only `policy` decides,
//! behind [`PolicyGate`]. The types are here because the workspace, the store and the interface need them too.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    Actor, Environment, MaskedUse, Masks, NameRule, Origins, Source, SourceConfig, StatementClass,
    StatementFacts, Timestamp, UnknownPart,
};

/// What agents may do with a source. Holds for all of them alike. A later one allows everything that the ones before it
/// do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AgentMode {
    /// They do not learn that the source exists.
    Off,
    /// They see what the human sees, masked, and run nothing.
    Draft,
    /// Comes with S5.
    Read,
    /// Comes with S7.
    WriteWithApproval,
}

impl AgentMode {
    /// Those that the human can choose in this version. A mode that is not built yet would promise something.
    pub const OFFERED: [Self; 2] = [Self::Off, Self::Draft];
}

/// What the human has decided about one source and agents. There is no `Default`: one that nobody has touched is
/// [`Self::at_first`], and it is closed.
///
/// ```compile_fail,E0277
/// let open: tandem_core::SourcePolicy = Default::default();
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePolicy {
    /// The source that the human was looking at. `None` if nobody has decided anything yet.
    pub given_for: Option<GivenFor>,
    /// Ask [`Workspace::agent_mode`](crate::Workspace::agent_mode) for what holds: a source that is being removed is off.
    pub mode: AgentMode,
    /// The human was asked about this source while it was marked as production, and wanted the mode all the same. Without
    /// it, a production source is off, whatever `mode` says.
    pub for_production: bool,
    /// Whether agents see the tabs and results of the human. Without it they get the schema, and what the human sends
    /// them (S10).
    pub shares_work: bool,
    pub masks: Arc<Masks>,
    /// `None` until a list of the tables was read for the first time.
    pub tables: Option<KnownTables>,
}

/// What a [`SourcePolicy`] is about. It is kept with the policy, because the source is saved in a step of its own: if the
/// app ends between the two, the next start finds a policy for something else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GivenFor {
    pub environment: Environment,
    pub config: SourceConfig,
}

impl GivenFor {
    pub fn of(source: &Source) -> Self {
        Self {
            environment: source.environment,
            config: source.config.clone(),
        }
    }

    fn is_still(&self, source: &Source) -> bool {
        self.environment == source.environment && self.config.is_same_database(&source.config)
    }

    fn is_about_the_same_as(&self, other: &Self) -> bool {
        self.environment == other.environment && self.config.is_same_database(&other.config)
    }
}

/// So that a new table is not missed: its columns are only masked if their names say something.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownTables {
    /// By the number of the server. The human was asked about these, or they were there before.
    pub known: BTreeSet<u32>,
    /// Nobody has looked at their columns yet, and since when they are there.
    pub new: BTreeMap<u32, Timestamp>,
}

impl KnownTables {
    /// With those that are `there` now. The first time makes no table new: the human is asked about all of them when they
    /// let agents in.
    pub(crate) fn with(before: Option<&Self>, there: &BTreeSet<u32>, now: Timestamp) -> Self {
        let Some(before) = before else {
            return Self {
                known: there.clone(),
                new: BTreeMap::new(),
            };
        };
        let (known, others): (BTreeSet<_>, BTreeSet<_>) =
            there.iter().partition(|table| before.known.contains(table));
        let since = |table: u32| before.new.get(&table).copied().unwrap_or(now);
        Self {
            known,
            new: others
                .into_iter()
                .map(|table| (table, since(table)))
                .collect(),
        }
    }

    /// The human has looked at these. One that is gone meanwhile is not worth remembering.
    pub(crate) fn see(&mut self, seen: &[u32]) {
        let now_known = seen.iter().filter(|table| self.new.remove(table).is_some());
        self.known.extend(now_known);
    }
}

impl SourcePolicy {
    /// Where every source starts, whatever it is and wherever it comes from.
    pub fn at_first() -> Self {
        Self {
            given_for: None,
            mode: AgentMode::Off,
            for_production: false,
            shares_work: true,
            masks: Arc::new(Masks::new(NameRule::default(), None)),
            tables: None,
        }
    }

    /// When the app starts. The mode itself goes down and not only what comes of it, or the next change of the label could
    /// bring it back.
    pub(crate) fn meet(&mut self, source: &Source) {
        let is_still = |given: &GivenFor| given.is_still(source);
        if !self.given_for.as_ref().is_some_and(is_still) {
            self.close();
            self.given_for = Some(GivenFor::of(source));
        }
        self.for_production &= source.environment == Environment::Production;
        if source.environment == Environment::Production && !self.for_production {
            self.mode = AgentMode::Off;
        }
    }

    /// Whether agents see less with it than with this one.
    pub(crate) fn is_closer_than(&self, other: &Self) -> bool {
        other.mode > AgentMode::Off
            && (self.mode < other.mode
                || other.shares_work && !self.shares_work
                || !Arc::ptr_eq(&self.masks, &other.masks)
                    && self.masks.hide_more_than(&other.masks))
    }

    /// Whether all that the human has decided here would hold after the next start, if that finds `stored` and the source of
    /// now. What Tandem has found out by itself, it finds out again.
    pub(crate) fn is_decided_in(&self, stored: &Self) -> bool {
        let given = (&self.given_for, &stored.given_for);
        let closes = matches!(given, (Some(now), Some(then)) if !now.is_about_the_same_as(then));
        let closed = closes.then(|| {
            let mut closed = stored.clone();
            closed.close();
            closed
        });
        let stored = closed.as_ref().unwrap_or(stored);
        self.mode == stored.mode
            && self.for_production == stored.for_production
            && self.shares_work == stored.shares_work
            && self.masks.are_decided_in(&stored.masks)
    }

    /// For another database, whose columns can have the numbers and names of the old ones. What hides something stays.
    pub(crate) fn close(&mut self) {
        self.mode = AgentMode::Off;
        self.for_production = false;
        self.tables = None;
        Arc::make_mut(&mut self.masks).close_all();
    }
}

/// Decides what may happen with a statement. `policy` implements it, and every thread can ask.
pub trait PolicyGate: Send + Sync {
    /// For a statement that `actor` wants to run, or has run.
    ///
    /// Nobody stops the human here. For a statement of theirs the answer is which columns of the result agents get.
    fn check(&self, actor: &Actor, source: &SourcePolicy, facts: &StatementFacts) -> Verdict;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// With what agents get of the result.
    Allow(MaskPlan),
    /// The human decides. `masks` holds if they say yes.
    Ask {
        concerns: Vec<Concern>,
        masks: MaskPlan,
    },
    Deny(Reason),
}

impl Verdict {
    /// What agents get of the result of a statement that did run.
    pub(crate) fn into_masks(self) -> MaskPlan {
        match self {
            Self::Allow(masks) | Self::Ask { masks, .. } => masks,
            Self::Deny(_) => MaskPlan::Everything,
        }
    }
}

/// What the human has to think about before they say yes. S5 adds more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Concern {
    Changes(StatementClass),
    Uses(MaskedUse),
}

/// What agents get of each column of one result. Ask with [`Self::column`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MaskPlan {
    /// Every column is masked, because nothing is known about the statement.
    Everything,
    /// In the order of the result.
    Columns(Vec<ColumnMask>),
}

impl MaskPlan {
    /// What holds for the column at this place, counted from 0, of a result that has `of` columns. If that is another
    /// number than the one that was planned for, nobody knows which column is which, and each of them is masked.
    pub fn column(&self, at: usize, of: usize) -> &ColumnMask {
        let planned = match self {
            Self::Columns(columns) if columns.len() == of => columns.get(at),
            Self::Columns(_) | Self::Everything => None,
        };
        planned.unwrap_or(&ColumnMask::NotKnown)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnMask {
    /// Nothing masked is in it. A value that gives itself away, such as a token, is replaced all the same.
    Open,
    /// JSON. The values of masked keys are replaced, and a value that cannot be read is replaced as a whole.
    Json(Origins),
    /// A masked column as it is.
    Masked(Origins),
    /// Computed from masked columns.
    Made(Origins),
    /// Nobody can say what is in it.
    NotKnown,
}

impl ColumnMask {
    /// Whether no value of the column leaves as it is.
    pub fn hides_all(&self) -> bool {
        match self {
            Self::Open | Self::Json(_) => false,
            Self::Masked(_) | Self::Made(_) | Self::NotKnown => true,
        }
    }
}

/// What agents are told if they do not get what they asked for. The words are those of the protocol, see `MCP.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    Conflict,
    NotAllowed,
    PausedByHuman,
    RejectedByHuman,
    RateLimited,
    SourceUnavailable,
    SyntaxError,
    DatabaseError,
    NotFound,
    NotCheckedYet,
    NotShared,
    Timeout,
    StaleResult,
}

impl Code {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Conflict => "conflict",
            Self::NotAllowed => "not_allowed",
            Self::PausedByHuman => "paused_by_human",
            Self::RejectedByHuman => "rejected_by_human",
            Self::RateLimited => "rate_limited",
            Self::SourceUnavailable => "source_unavailable",
            Self::SyntaxError => "syntax_error",
            Self::DatabaseError => "database_error",
            Self::NotFound => "not_found",
            Self::NotCheckedYet => "not_checked_yet",
            Self::NotShared => "not_shared",
            Self::Timeout => "timeout",
            Self::StaleResult => "stale_result",
        }
    }
}

/// Why an agent got nothing. The human reads the same reason in the list of its last calls. Each has one [`Code`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    /// Revoked, or never known. Like a stranger, it learns nothing else.
    UnknownClient,
    Paused,
    /// What agents do cannot be recorded, or what they may do could not be read.
    Stopped,
    /// There is no such source, tab, run or object, or there is one on a source that is off. Nobody tells an agent
    /// which.
    NoSuchThing,
    /// The mode of the source does not allow it.
    Mode(AgentMode),
    /// This version cannot do it yet.
    NotBuilt,
    /// The human hides their tabs and results on this source. Only for an answer about the source: whoever asks for a
    /// hidden tab hears that there is none.
    WorkIsHidden,
    /// The result is from before agents could see the source.
    LoadedBefore,
    BeingChecked,
    CheckFailed,
    /// The list of the columns of the source was not read, so a masked one could be missing.
    ColumnsNotKnown,
    /// The rows are no longer in memory.
    RowsGone,
    /// The tab was closed, so it and its runs are gone.
    TabClosed,
    /// Its tab has run something else since, or has another source.
    OlderRun,
    /// What we could not vouch for.
    NotKnown(BTreeSet<UnknownPart>),
    /// A name or a text in the call is longer than any that could help, or there are too many of them.
    AsksTooMuch,
    TooManyCalls {
        /// How many were refused for it, until a minute after the first one. They have one entry together. Until then, and
        /// if Tandem ends before, it says 1.
        times: u32,
    },
    TookTooLong,
    /// A fault of Tandem.
    Broken,
}

impl Reason {
    pub fn code(&self) -> Code {
        match self {
            // Whoever says that the mode is the reason says that there is a source.
            Self::NoSuchThing | Self::Mode(AgentMode::Off) => Code::NotFound,
            Self::UnknownClient
            | Self::Mode(_)
            | Self::NotBuilt
            | Self::NotKnown(_)
            | Self::AsksTooMuch => Code::NotAllowed,
            Self::Paused => Code::PausedByHuman,
            Self::TooManyCalls { .. } => Code::RateLimited,
            Self::TookTooLong => Code::Timeout,
            Self::Stopped | Self::ColumnsNotKnown | Self::Broken => Code::SourceUnavailable,
            Self::WorkIsHidden | Self::LoadedBefore | Self::CheckFailed => Code::NotShared,
            Self::BeingChecked => Code::NotCheckedYet,
            Self::RowsGone | Self::TabClosed | Self::OlderRun => Code::StaleResult,
        }
    }
}
