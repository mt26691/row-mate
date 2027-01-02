//! The door that agents go through.

mod answer;
mod door;
mod error;
mod ground;
mod journal;
mod limits;
mod seen;
mod token;
mod work;

use std::fmt;
use std::sync::Arc;

use tandem_core::{ClientId, Hidden, Reason, RunId, Secret, Snapshot, SourceId, TabId, TokenHash};
use tokio::runtime::Handle;
use tokio::sync::watch;

pub use answer::{Answer, Content, Count, Flag, Words};
pub use error::{AgentError, Retry};
pub(crate) use journal::Journal;
pub(crate) use seen::Seen;
pub use token::new_token;

use self::door::Door;
use crate::Catalogs;
use crate::guard::{Broke, guard};

/// What agents can see of the workspace now. `None` while there is no interface.
pub(crate) type Shared = Option<Arc<Snapshot>>;

/// Everything that whoever answers agents has of Tandem, and the only way to it. Clones are the same door.
///
/// It reads the newest [`Snapshot`], so no call waits for the interface.
#[derive(Clone)]
pub struct AgentView(Arc<Door>);

/// Somebody with a token that we know. Only [`AgentView::identify`] makes one, and it opens nothing any more when the token
/// is revoked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Visitor {
    client: ClientId,
    token: TokenHash,
}

impl Visitor {
    pub fn client(&self) -> ClientId {
        self.client
    }
}

impl fmt::Debug for Visitor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Visitor({})", self.client)
    }
}

impl AgentView {
    pub(crate) fn new(
        on: &Handle,
        shared: watch::Receiver<Shared>,
        catalogs: Catalogs,
        journal: Journal,
        seen: Seen,
    ) -> Self {
        let work = move |ground: &_, visitor: &_, call: &_, until| {
            work::answer(&catalogs, ground, visitor, call, until)
        };
        let door = Door::new(on.clone(), shared, journal, seen, Box::new(work));
        Self(Arc::new(door))
    }

    /// Whose token this is. Ask for every request, because a token can be revoked between two of them.
    ///
    /// The error is the same for every token that nobody has. While nobody can say whose tokens there are, it is
    /// [`Code::SourceUnavailable`](tandem_core::Code::SourceUnavailable) and no reason to doubt the token.
    pub fn identify(&self, token: &Secret) -> Result<Visitor, AgentError> {
        Ok(self.0.identify(token)?)
    }

    /// Checks, records, works, masks and measures, in this order, and what comes back may leave. Needs no executor of a
    /// certain kind.
    ///
    /// Dropping it does not stop what has begun, and nothing of it is taken back from the log. So nobody can have more done
    /// at once by hanging up.
    pub async fn call(&self, visitor: &Visitor, call: Call) -> Result<Answer, AgentError> {
        let pass = guard(self.0.clone().pass(*visitor, call));
        match self.0.on.spawn(pass).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(Broke)) => Err(Reason::Broken.into()),
            // The end of tokio.
            Err(_) => Err(Reason::Stopped.into()),
        }
    }
}

/// What an agent can ask for, each with the name of its tool. `mcp` reads it from the request and checks nothing.
///
/// Whatever does not exist, and whatever is on a source that is off, gets the same answer:
/// [`Code::NotFound`](tandem_core::Code::NotFound).
///
/// `SchemaDescribe` and `ResultRead` go through the whole door and get [`Reason::NotBuilt`] until T317.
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
        /// The first character that it wants, from 0. A long text comes in parts, and each says where the next one begins.
        from: usize,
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
