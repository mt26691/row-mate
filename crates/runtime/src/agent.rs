//! The door that agents go through.

mod error;
mod token;

use std::fmt;
use std::sync::Arc;

use tandem_core::{
    AgentsState, ClientId, Hidden, Reason, RunId, Secret, Snapshot, SourceId, TabId,
};
use tokio::sync::watch;

pub use error::{AgentError, Retry};
pub use token::new_token;

/// What agents can see of the workspace now. `None` while there is no interface.
pub(crate) type Shared = Option<Arc<Snapshot>>;

/// Everything that whoever answers agents has of Tandem, and the only way to it. Clones are the same door.
///
/// It reads the newest [`Snapshot`], so no call waits for the interface.
///
/// T304 builds the way through. Until then every call is refused, also the one of a client that is known.
#[derive(Clone)]
pub struct AgentView(watch::Receiver<Shared>);

impl AgentView {
    pub(crate) fn new(snapshots: &watch::Sender<Shared>) -> Self {
        Self(snapshots.subscribe())
    }

    /// Whose token this is. Ask for every request, because a token can be revoked between two of them.
    ///
    /// The error is the same for every token that nobody has. While nobody can say whose tokens there are, it is
    /// [`Code::SourceUnavailable`](tandem_core::Code::SourceUnavailable) and no reason to doubt the token.
    pub fn identify(&self, token: &Secret) -> Result<ClientId, AgentError> {
        let snapshot = self.snapshot()?;
        let client = snapshot.client_with(&token::hash(token));
        client.ok_or_else(|| nobody(&snapshot).into())
    }

    /// Checks, masks, limits and records the call, and answers it. Dropping it does not take back what was recorded.
    pub async fn call(&self, client: ClientId, call: Call) -> Result<Answer, AgentError> {
        let snapshot = self.snapshot()?;
        admit(&snapshot, client)?;
        // Nothing masks an answer yet, and nothing records it.
        drop(call);
        Err(Reason::NotBuilt.into())
    }

    fn snapshot(&self) -> Result<Arc<Snapshot>, Reason> {
        self.0.borrow().clone().ok_or(Reason::Stopped)
    }
}

/// The first two things that `SECURITY.md` asks of a call.
fn admit(snapshot: &Snapshot, client: ClientId) -> Result<(), Reason> {
    if snapshot.client(client).is_none() {
        return Err(nobody(snapshot));
    }
    match snapshot.state() {
        AgentsState::Allowed => Ok(()),
        AgentsState::Paused => Err(Reason::Paused),
        AgentsState::Stopped(_) => Err(Reason::Stopped),
    }
}

/// Why this is no client. If the clients could not be read, it may well be one.
fn nobody(snapshot: &Snapshot) -> Reason {
    match snapshot.state() {
        AgentsState::Stopped(_) => Reason::Stopped,
        AgentsState::Allowed | AgentsState::Paused => Reason::UnknownClient,
    }
}

/// What an agent can ask for, each with the name of its tool. `mcp` reads it from the request and checks nothing.
///
/// Whatever does not exist, and whatever is on a source that is off, gets the same answer:
/// [`Code::NotFound`](tandem_core::Code::NotFound).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    WorkspaceContext,
    SourcesList,
    SchemaSearch {
        source: SourceId,
        text: Hidden<String>,
    },
    SchemaDescribe {
        source: SourceId,
        /// As the agent wrote them, with or without a schema.
        names: Vec<Hidden<String>>,
    },
    TabRead {
        tab: TabId,
    },
    ResultRead {
        run: RunId,
        /// From 0.
        offset: usize,
        /// `None` for as many as fit.
        rows: Option<usize>,
        /// By name. All of them if this is empty.
        columns: Vec<Hidden<String>>,
    },
}

/// What may leave for the agent: one JSON object, masked and short enough. Send it as it is. Nothing may be added, because
/// its size was measured and its content was recorded.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer(String);

impl Answer {
    pub fn as_json(&self) -> &str {
        &self.0
    }
}

/// Masked values are rows all the same, and a log gets none.
impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{} bytes]", self.0.len())
    }
}
