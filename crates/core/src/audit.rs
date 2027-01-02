//! What agents asked for and what they got, one entry for each call. What somebody has written stands in it as an agent
//! may see it, and nobody takes an entry away again. So a text has a place only as [`Noted`], and that takes only what
//! `policy` has masked.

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
        text: Noted,
    },
    SchemaDescribe {
        /// Of tables and other objects.
        names: Noted,
    },
    TabRead {
        tab: TabId,
        /// The name of the tab, as agents see it. `None` if there is no such tab for this one, or it has no name.
        name: Option<Noted>,
    },
    ResultRead {
        run: RunId,
        /// Of the tab that it stands in.
        name: Option<Noted>,
    },
}

/// What `policy` has gone over, so that it may leave. Only `policy` may say so of a type of its own.
pub trait Masked {
    fn masked(&self) -> &str;
}

/// What stands in the log of texts that somebody has written: how they begin, how many there were, and how long all of them
/// were together.
///
/// A text that nobody has masked does not fit:
///
/// ```compile_fail,E0277
/// # use tandem_core::{Hidden, Noted};
/// let title = Hidden::from("-- where email = 'anna@example.com'");
/// let noted = Noted::of(&[title]);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noted {
    texts: Vec<Hidden<String>>,
    all: usize,
    characters: usize,
}

impl Noted {
    /// Bytes of all texts together, as they stand in the file.† An agent can call 120 times a minute, all day long.
    const MOST: usize = 200;

    pub fn of(texts: &[impl Masked]) -> Self {
        let mut noted = Self::lengths(texts.iter().map(Masked::masked));
        let mut room = Self::MOST;
        for text in texts.iter().map(Masked::masked) {
            let Some(left) = room.checked_sub(AROUND) else {
                break;
            };
            room = left;
            let fits = text.chars().take_while(|sign| {
                let rest = room.checked_sub(in_file(*sign));
                room = rest.unwrap_or(0);
                rest.is_some()
            });
            let beginning: String = fits.collect();
            let is_whole = beginning.len() == text.len();
            noted.texts.push(beginning.into());
            if !is_whole {
                break;
            }
        }
        noted
    }

    /// For texts that were too long to be looked into. What they were stands nowhere then.
    pub fn lengths<'a>(texts: impl Iterator<Item = &'a str>) -> Self {
        texts.fold(Self::default(), |noted, text| Self {
            all: noted.all + 1,
            characters: noted.characters + text.chars().count(),
            ..noted
        })
    }

    /// The first ones. Only the last of them can be cut, and the others may be missing.
    pub fn texts(&self) -> &[Hidden<String>] {
        &self.texts
    }

    /// How many there were.
    pub fn all(&self) -> usize {
        self.all
    }

    /// Of all of them.
    pub fn characters(&self) -> usize {
        self.characters
    }

    pub fn is_whole(&self) -> bool {
        let shown = self.texts.iter().map(|text| text.chars().count());
        self.texts.len() == self.all && shown.sum::<usize>() == self.characters
    }

    fn is_empty(&self) -> bool {
        self.all == 0
    }
}

const AROUND: usize = "\"\",".len();

/// How many bytes a character takes in JSON.
fn in_file(sign: char) -> usize {
    match sign {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        '\0'..='\u{1f}' => 6,
        other => other.len_utf8(),
    }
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
    #[serde(default, skip_serializing_if = "Noted::is_empty")]
    pub masked: Noted,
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
