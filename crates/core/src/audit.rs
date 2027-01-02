//! What agents asked for and what they got, one entry for each call. No entry has a place for a value.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    CallId, ClientId, Hidden, Reason, RunId, SourceId, StatementClass, StoreError, TabId, Timestamp,
};

/// One call of an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub at: Timestamp,
    pub client: ClientId,
    /// What it was called then. It may be revoked when somebody reads this.
    pub name: Hidden<String>,
    pub asked: Request,
    /// The one that it is about, also if the agent was told that there is none.
    pub source: Option<SourceId>,
    /// Without its values and comments. `None` if no statement was run.
    pub statement: Option<Hidden<String>>,
    pub class: Option<StatementClass>,
    pub decision: Decision,
    /// Zero while there is no answer.
    pub took: Duration,
}

/// What an agent asked for. The tools of the protocol have the same names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    WorkspaceContext,
    SourcesList,
    SchemaSearch {
        text: Hidden<String>,
    },
    SchemaDescribe {
        /// Names of tables and other objects, as the agent wrote them.
        names: Vec<Hidden<String>>,
    },
    TabRead {
        tab: TabId,
        /// The name of the tab, as the human reads it. `None` if there is no such tab for the agent, or it has no name.
        name: Option<Hidden<String>>,
    },
    ResultRead {
        run: RunId,
        /// Of the tab that it stands in.
        name: Option<Hidden<String>>,
    },
}

impl Request {
    pub const fn tool(&self) -> &'static str {
        match self {
            Self::WorkspaceContext => "workspace_context",
            Self::SourcesList => "sources_list",
            Self::SchemaSearch { .. } => "schema_search",
            Self::SchemaDescribe { .. } => "schema_describe",
            Self::TabRead { .. } => "tab_read",
            Self::ResultRead { .. } => "result_read",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decision {
    /// Nothing has left, and what it asked for may have been done. It is at work, or Tandem has ended before the answer, or
    /// the answer could not be recorded and was kept back.
    NotAnswered,
    Allowed {
        by: DecidedBy,
        sent: Sent,
    },
    Refused(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecidedBy {
    /// The mode of the source and the masks.
    Rules,
    /// For this one call.
    Human,
}

/// How a call has ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conclusion {
    /// Known only after the statement was looked at.
    pub class: Option<StatementClass>,
    pub decision: Decision,
    pub took: Duration,
}

/// What left, in numbers and names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// How many rows the result has in memory.
    pub rows_loaded: u64,
    pub rows: u64,
    /// Tabs, sources, hits of a search or columns.
    pub things: u64,
    /// The names of the columns that were masked.
    pub masked: Vec<Hidden<String>>,
}

/// Keeps every call. `store` implements it and `runtime` calls it. Every call may block.
///
/// What an agent asks for is recorded before anything is done for it, and what it gets before that leaves. So nothing that
/// was done is missing here, also if Tandem ends in between.
pub trait AuditLog: Send + Sync {
    /// Returns when the entry is on the disk. After an error nothing may be done for the agent.
    fn record(&self, entry: &AuditEntry) -> Result<CallId, StoreError>;
    /// What became of a call. Returns when it is on the disk, and after an error the agent gets nothing. What is said last
    /// about a call is what holds, and nothing that was said before is changed.
    fn conclude(&self, call: CallId, conclusion: &Conclusion) -> Result<(), StoreError>;
    /// The newest first, and no more than `most`.
    fn last_calls(&self, client: ClientId, most: usize) -> Result<Vec<AuditEntry>, StoreError>;
    fn calls_since(&self, client: ClientId, since: Timestamp) -> Result<u64, StoreError>;
}
