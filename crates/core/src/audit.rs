//! What agents asked for and what they got, one entry for each call. No entry has a place for a value.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    ClientId, Hidden, Reason, RunId, SourceId, StatementClass, StoreError, TabId, Timestamp,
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
    /// Can have literals in it, so an export warns about it. `None` if no statement was run.
    pub statement: Option<Hidden<String>>,
    pub class: Option<StatementClass>,
    pub decision: Decision,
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
    Allowed { by: DecidedBy, sent: Sent },
    Refused(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecidedBy {
    /// The mode of the source and the masks.
    Rules,
    /// For this one call.
    Human,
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
pub trait AuditLog: Send + Sync {
    /// Returns when the entry is on the disk. After an error the agent gets nothing, whatever it has asked for.
    fn record(&self, entry: &AuditEntry) -> Result<(), StoreError>;
    /// The newest first, and no more than `most`.
    fn last_calls(&self, client: ClientId, most: usize) -> Result<Vec<AuditEntry>, StoreError>;
    fn calls_since(&self, client: ClientId, since: Timestamp) -> Result<u64, StoreError>;
}
