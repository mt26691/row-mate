//! What agents can see of the workspace at one moment.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::{
    AgentsState, Client, ClientId, Environment, Hidden, Look, MaskList, Reason, Run, RunId, Source,
    SourceId, SourcePolicy, Tab, TabId, TokenHash,
};

/// An agent is answered from here, on any thread, and never waits for the interface. After each command the interface
/// makes a new one with [`Workspace::snapshot`](crate::Workspace::snapshot). What has not changed is shared with the one
/// before, texts above all.
///
/// Whatever agents may not know at all is not in it, so nobody has to remember to leave it out: a source that is off, its
/// tabs, and while agents are paused or stopped everything. Somebody who asks for such a thing gets the answer of
/// something that never was.
///
/// The rows of a result are not in it either. [`Run::for_agents`] says what has to happen to them on their way out.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub(crate) state: AgentsState,
    pub(crate) clients: BTreeMap<ClientId, Arc<Client>>,
    pub(crate) sources: Vec<SharedSource>,
    pub(crate) tabs: Vec<SharedTab>,
    pub(crate) in_front: Vec<TabId>,
}

/// A source that is not off. Where its server is stays with us.
#[derive(Clone, Debug)]
pub struct SharedSource {
    pub(crate) source: Arc<Source>,
    pub policy: Arc<SourcePolicy>,
    /// `None` while the columns are not known. Then agents get nothing but the name of the source.
    pub masked: Option<Arc<MaskList>>,
}

impl SharedSource {
    pub fn id(&self) -> SourceId {
        self.source.id
    }

    pub fn name(&self) -> &Hidden<String> {
        &self.source.name
    }

    pub fn environment(&self) -> Environment {
        self.source.environment
    }
}

/// An open tab on a source that is not off.
#[derive(Clone, Debug)]
pub struct SharedTab {
    pub id: TabId,
    pub source: SourceId,
    /// The one whose rows it shows.
    pub run: Option<RunId>,
    /// Or why an agent gets nothing of the tab.
    pub work: Result<SharedWork, Reason>,
}

#[derive(Clone, Debug)]
pub struct SharedWork {
    pub tab: Arc<Tab>,
    pub look: Option<Arc<Look>>,
    pub run: Option<Arc<Run>>,
}

impl Snapshot {
    pub(crate) fn empty() -> Self {
        Self {
            state: AgentsState::Allowed,
            clients: BTreeMap::new(),
            sources: Vec::new(),
            tabs: Vec::new(),
            in_front: Vec::new(),
        }
    }

    pub fn state(&self) -> AgentsState {
        self.state
    }

    /// Also while they are paused, so that they hear that and nothing else.
    pub fn client(&self, id: ClientId) -> Option<&Arc<Client>> {
        self.clients.get(&id)
    }

    /// Compares the token of each client, whether it has found one or not, so that the time says nothing.
    pub fn client_with(&self, token: &TokenHash) -> Option<ClientId> {
        let mut found = None;
        for client in self.clients.values() {
            if client.token == *token {
                found = Some(client.id);
            }
        }
        found
    }

    /// In the order in which they were added.
    pub fn sources(&self) -> &[SharedSource] {
        &self.sources
    }

    pub fn source(&self, id: SourceId) -> Option<&SharedSource> {
        self.sources.iter().find(|source| source.id() == id)
    }

    /// In the order of the tab bar.
    pub fn tabs(&self) -> &[SharedTab] {
        &self.tabs
    }

    pub fn tab(&self, id: TabId) -> Option<&SharedTab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    /// The tab that shows the rows of this run. `None` for a run that is not the newest one of its tab any more.
    pub fn tab_of(&self, run: RunId) -> Option<&SharedTab> {
        self.tabs.iter().find(|tab| tab.run == Some(run))
    }

    /// What is on top of each side, the one with the focus first. Only tabs of this snapshot.
    pub fn in_front(&self) -> &[TabId] {
        &self.in_front
    }
}
