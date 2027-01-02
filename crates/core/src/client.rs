//! The agents that are connected, and everything about them that outlives the program.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{ClientId, Hidden, SourceId, SourcePolicy, StoreError, Timestamp};

/// A connected agent, which is whoever calls with its token. Two programs that share a token are one agent here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub id: ClientId,
    /// The human's name for it.
    pub name: Hidden<String>,
    pub token: TokenHash,
    /// A call from before is no answer to the question whether the command with this token was run.
    pub token_since: Timestamp,
}

/// All that is kept of a token. `runtime` makes tokens and hashes them.
///
/// Comparing two takes the same time whatever is in them, so nobody can find one byte by byte.
#[derive(Clone, Copy, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TokenHash([u8; 32]);

impl TokenHash {
    pub const fn new(hash: [u8; 32]) -> Self {
        Self(hash)
    }

    /// For the disk only.
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl PartialEq for TokenHash {
    fn eq(&self, other: &Self) -> bool {
        let pairs = self.0.iter().zip(&other.0);
        let differs = pairs.fold(0, |differs, (one, other)| {
            std::hint::black_box(differs | (one ^ other))
        });
        differs == 0
    }
}

impl fmt::Debug for TokenHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[hidden]")
    }
}

/// Who called at the port for agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    Client(ClientId),
    /// With a token that nobody has: a wrong one, an old one, or one that was revoked. Nobody can tell which. Report
    /// them together, once a second at most, because a program that guesses would fill the way for everything else.
    Stranger {
        times: u32,
    },
}

/// The last calls with wrong tokens, as long as there is no minute without one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strangers {
    pub since: Timestamp,
    pub last: Timestamp,
    pub times: u32,
}

impl Strangers {
    const APART: Duration = Duration::from_secs(60);

    pub(crate) fn with(before: Option<Self>, times: u32, at: Timestamp) -> Self {
        match before {
            Some(before) if at.since(before.last) < Self::APART => Self {
                since: before.since,
                last: at,
                times: before.times.saturating_add(times),
            },
            _ => Self {
                since: at,
                last: at,
                times,
            },
        }
    }
}

/// Whether agents get any answer at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentsState {
    Allowed,
    /// By the human, until they resume.
    Paused,
    /// What agents do cannot be recorded, or what they may do could not be read or cannot be saved. The work of the human
    /// goes on.
    Stopped(StoreError),
}

/// What the human has decided about agents. `Default` is what there is before the first one: nobody is connected and
/// every source is off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredAgents {
    pub paused: bool,
    pub clients: BTreeMap<ClientId, Arc<Client>>,
    /// Only for sources that somebody has touched. One that is missing is [at the start](SourcePolicy::at_first).
    pub policies: BTreeMap<SourceId, Arc<SourcePolicy>>,
}

/// Where [`StoredAgents`] are kept. `store` implements it and `runtime` calls it. Every call may block.
pub trait AgentStore: Send + Sync {
    /// Everything, or an error. If a single rule cannot be understood, this is an error too: nobody may take a mask that
    /// is missing for a column that is free.
    fn agents(&self) -> Result<StoredAgents, StoreError>;

    /// Brings what is stored from `before` to `now`, all or nothing, as
    /// [`WorkspaceStore::save_workspace`](crate::WorkspaceStore::save_workspace) does. What has not changed is the same
    /// `Arc` in both. The hash of a token that is gone from `now` is gone from the file afterwards.
    fn save_agents(
        &self,
        now: &StoredAgents,
        before: Option<&StoredAgents>,
    ) -> Result<(), StoreError>;
}
