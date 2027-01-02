//! What an answer stands on: who asks, and what the human has decided about the sources that it is about. It is looked at
//! before anything is done, and again before the answer leaves.

use std::sync::Arc;

use tandem_core::{AgentsState, Client, Reason, SharedSource, Snapshot, SourceId, TabId};

use super::{Call, Visitor};

pub(super) struct Ground {
    pub snapshot: Arc<Snapshot>,
    sources: Vec<SharedSource>,
    /// Those that the answer tells of, if it is about all that there are. A call about one tab finds that one again or ends.
    tabs: Vec<(TabId, SourceId)>,
}

/// Why this is no client. If the clients could not be read, it may well be one.
pub(super) fn nobody(snapshot: &Snapshot) -> Reason {
    match snapshot.state() {
        AgentsState::Stopped(_) => Reason::Stopped,
        AgentsState::Allowed | AgentsState::Paused => Reason::UnknownClient,
    }
}

/// Whether the token that it came with still opens anything.
pub(super) fn known<'a>(
    snapshot: &'a Snapshot,
    visitor: &Visitor,
) -> Result<&'a Arc<Client>, Reason> {
    let client = snapshot.client(visitor.client);
    let client = client.filter(|client| client.token == visitor.token);
    client.ok_or_else(|| nobody(snapshot))
}

pub(super) fn not_paused(snapshot: &Snapshot) -> Result<(), Reason> {
    match snapshot.state() {
        AgentsState::Allowed => Ok(()),
        AgentsState::Paused => Err(Reason::Paused),
        AgentsState::Stopped(_) => Err(Reason::Stopped),
    }
}

impl Ground {
    /// What this call is about, or why the agent gets nothing of it. A source that is off is not in the snapshot, so nobody
    /// can tell it from one that never was.
    pub fn of(snapshot: Arc<Snapshot>, visitor: &Visitor, call: &Call) -> Result<Self, Reason> {
        let client = visitor.client;
        let source = |id| snapshot.source(id).ok_or(Reason::NoSuchThing);
        let about = match call {
            Call::WorkspaceContext | Call::SourcesList => None,
            Call::SchemaSearch { source: id, .. } | Call::SchemaDescribe { source: id, .. } => {
                let source = source(*id)?;
                source.masked.as_ref().ok_or(Reason::ColumnsNotKnown)?;
                Some(source)
            }
            Call::TabRead { tab, .. } => {
                let tab = snapshot.tab(client, *tab)?;
                tab.work.as_ref().map_err(Clone::clone)?;
                Some(source(tab.source)?)
            }
            Call::ResultRead { run, .. } => {
                let (_, run) = snapshot.run(client, *run)?;
                Some(source(run.source())?)
            }
        };
        let sources = match about {
            Some(source) => vec![source.clone()],
            None => snapshot.sources().to_vec(),
        };
        let tabs = match call {
            Call::WorkspaceContext => {
                let tabs = snapshot.tabs(client);
                tabs.map(|tab| (tab.id, tab.source)).collect()
            }
            Call::SourcesList
            | Call::SchemaSearch { .. }
            | Call::SchemaDescribe { .. }
            | Call::TabRead { .. }
            | Call::ResultRead { .. } => Vec::new(),
        };
        Ok(Self {
            snapshot,
            sources,
            tabs,
        })
    }

    /// Everything that is asked in front of a call, asked again. The new one if an answer has to be made anew for it.
    pub fn now(
        &self,
        snapshot: Arc<Snapshot>,
        visitor: &Visitor,
        call: &Call,
    ) -> Result<Option<Self>, Reason> {
        known(&snapshot, visitor)?;
        not_paused(&snapshot)?;
        let now = Self::of(snapshot, visitor, call)?;
        let mut both = self.sources.iter().zip(&now.sources);
        let is_the_same = self.sources.len() == now.sources.len()
            && both.all(|(before, now)| now.is_unchanged_in(before));
        // One that came meanwhile changes nothing about what the others said.
        let are_there = self.tabs.iter().all(|tab| now.tabs.contains(tab));
        Ok((!is_the_same || !are_there).then_some(now))
    }
}
