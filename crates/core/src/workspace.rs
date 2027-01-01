use std::collections::BTreeMap;
use std::sync::Arc;

use crate::{Applied, Envelope, Rejection, Run, RunId, Source, SourceId, Tab, TabId};

/// All state that matters, in one plain value on the UI thread.
///
/// T102 writes `apply`. Until then it rejects everything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workspace {
    sources: BTreeMap<SourceId, Arc<Source>>,
    /// In the order of the tab bar.
    tabs: Vec<Arc<Tab>>,
    runs: BTreeMap<RunId, Arc<Run>>,
}

impl Workspace {
    /// Starts with the sources that were stored.
    pub fn new(sources: Vec<Source>) -> Self {
        Self {
            sources: sources
                .into_iter()
                .map(|source| (source.id, source.into()))
                .collect(),
            ..Self::default()
        }
    }

    /// The only way to change anything. A rejection changes nothing.
    ///
    /// T301 adds the `PolicyGate` of the architecture, together with its types.
    pub fn apply(&mut self, _envelope: Envelope) -> Result<Applied, Rejection> {
        Err(Rejection::NotBuilt)
    }

    pub fn sources(&self) -> impl Iterator<Item = &Arc<Source>> {
        self.sources.values()
    }

    pub fn source(&self, id: SourceId) -> Option<&Arc<Source>> {
        self.sources.get(&id)
    }

    pub fn tabs(&self) -> &[Arc<Tab>] {
        &self.tabs
    }

    pub fn tab(&self, id: TabId) -> Option<&Arc<Tab>> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn run(&self, id: RunId) -> Option<&Arc<Run>> {
        self.runs.get(&id)
    }
}
