//! What agents can see of the workspace at one moment.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::{
    Actor, AgentMode, AgentsState, CancelReason, Checked, Client, ClientId, Environment, Extent,
    Hidden, Look, MaskList, Masks, Reason, Revision, Run, RunEnd, RunError, RunId, RunState,
    Source, SourceConfig, SourceId, SourcePolicy, Tab, TabId, TabText, Tally, TextRange, Timestamp,
    TokenHash,
};

/// An agent is answered from here, on any thread, and never waits for the interface. After each command the interface
/// makes a new one with [`Workspace::snapshot`](crate::Workspace::snapshot). What has not changed is shared with the one
/// before, texts above all.
///
/// Whatever agents may not know at all is not in it, so nobody has to remember to leave it out: a source that is off, its
/// tabs, and while agents are paused or stopped everything. Somebody who asks for such a thing gets the answer of
/// something that never was. If the human shares no work on a source, its tabs are in here only for the agent that opened
/// them, and that is why every question about a tab or a run names who asks.
///
/// The rows of a result are not in it either. [`SharedRun::checked`] says what has to happen to them on their way out.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub(crate) state: AgentsState,
    pub(crate) clients: BTreeMap<ClientId, Arc<Client>>,
    pub(crate) sources: Vec<SharedSource>,
    pub(crate) tabs: Vec<SharedTab>,
    pub(crate) in_front: Vec<TabId>,
    pub(crate) closed: BTreeMap<TabId, SeenBy>,
    /// Runs whose rows no tab shows any more, and why.
    pub(crate) older: BTreeMap<RunId, (SeenBy, Reason)>,
}

/// Who may know that something is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SeenBy {
    All,
    Only(ClientId),
}

impl SeenBy {
    fn includes(self, client: ClientId) -> bool {
        match self {
            Self::All => true,
            Self::Only(one) => one == client,
        }
    }
}

/// A source that is not off. Where its server is stays with us.
#[derive(Clone, Debug)]
pub struct SharedSource {
    pub(crate) source: Arc<Source>,
    /// It names the server too, so it is not handed on.
    pub(crate) policy: Arc<SourcePolicy>,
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

    /// Whether it is the database behind this address, in the same role. Whoever asks knows the address already, and nobody
    /// else gets it from here: it must not get into an answer.
    pub fn leads_to(&self, config: &SourceConfig) -> bool {
        self.source.config.is_same_place(config)
    }

    /// Whether an answer that was made for the one can leave for the other: nobody has changed the source or what agents
    /// may see of it. Every change makes a new one, also one that changes nothing.
    pub fn is_unchanged_in(&self, other: &Self) -> bool {
        let same_list = match (&self.masked, &other.masked) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (one, other) => one.is_none() && other.is_none(),
        };
        let same_policy = Arc::ptr_eq(&self.policy, &other.policy);
        Arc::ptr_eq(&self.source, &other.source) && same_policy && same_list
    }

    /// What speaks at its address, in the words of the protocol.
    pub fn kind(&self) -> &'static str {
        match self.source.config {
            SourceConfig::Postgres(_) => "postgres",
            SourceConfig::BigQuery(_) => "bigquery",
        }
    }

    pub fn mode(&self) -> AgentMode {
        self.policy.mode
    }

    /// Whether agents see what the human does here. If not, an answer about this source says so, with
    /// [`Reason::WorkIsHidden`].
    pub fn shares_work(&self) -> bool {
        self.policy.shares_work
    }

    pub fn masks(&self) -> &Arc<Masks> {
        &self.policy.masks
    }
}

/// An open tab on a source that is not off.
#[derive(Clone, Debug)]
pub struct SharedTab {
    pub id: TabId,
    pub source: SourceId,
    /// Or why an agent gets nothing of the tab.
    pub work: Result<SharedWork, Reason>,
    /// The one whose rows it shows, if agents may know of it.
    pub(crate) run: Option<RunId>,
    pub(crate) seen_by: SeenBy,
}

#[derive(Clone, Debug)]
pub struct SharedWork {
    /// Names no run that is not in here.
    pub tab: Arc<Tab>,
    pub look: Option<Arc<Look>>,
    pub run: Option<SharedRun>,
}

/// A run as agents may know it. What the server said about it and what is in its rows wait for the same check, and
/// whoever asks too early hears why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedRun(pub(crate) Arc<Run>);

/// As [`RunState`], without the words of the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedState {
    Queued,
    Running,
    Streaming,
    Paused { until: Timestamp },
    Cancelling(CancelReason),
    Succeeded(Extent),
    Failed,
    Cancelled(CancelReason),
    Abandoned(Option<CancelReason>),
}

impl SharedRun {
    pub fn id(&self) -> RunId {
        self.0.id
    }

    pub fn source(&self) -> SourceId {
        self.0.source
    }

    /// Who has started it.
    pub fn actor(&self) -> &Actor {
        &self.0.actor
    }

    /// Of the text that it has run.
    pub fn revision(&self) -> Revision {
        self.0.revision
    }

    /// The whole text of its tab, as it was at [`Self::revision`].
    pub fn text(&self) -> &TabText {
        &self.0.text
    }

    /// Where in that text its statement stands, once that is known.
    pub fn statement(&self) -> Option<TextRange> {
        self.0.statement
    }

    pub fn state(&self) -> SharedState {
        match &self.0.state {
            RunState::Queued => SharedState::Queued,
            RunState::Running => SharedState::Running,
            RunState::Streaming => SharedState::Streaming,
            RunState::Paused { until } => SharedState::Paused { until: *until },
            RunState::Cancelling(reason) => SharedState::Cancelling(*reason),
            RunState::Finished(RunEnd::Succeeded(extent)) => SharedState::Succeeded(*extent),
            RunState::Finished(RunEnd::Failed(_)) => SharedState::Failed,
            RunState::Finished(RunEnd::Cancelled(reason)) => SharedState::Cancelled(*reason),
            RunState::Finished(RunEnd::Abandoned(reason)) => SharedState::Abandoned(*reason),
        }
    }

    pub fn tally(&self) -> Tally {
        self.0.tally
    }

    pub fn created_at(&self) -> Timestamp {
        self.0.created_at
    }

    pub fn finished_at(&self) -> Option<Timestamp> {
        self.0.finished_at
    }

    /// What agents get of its rows, or why they get none.
    pub fn checked(&self) -> Result<&Arc<Checked>, Reason> {
        self.0.for_agents()
    }

    /// What the server said when it failed, or why nobody hears that. `None` if it did not fail. Not ready to be sent: the
    /// message can still have a value in it.
    pub fn error(&self) -> Result<Option<&RunError>, Reason> {
        self.0.error_for_agents()
    }
}

impl Snapshot {
    pub(crate) fn empty() -> Self {
        Self {
            state: AgentsState::Allowed,
            clients: BTreeMap::new(),
            sources: Vec::new(),
            tabs: Vec::new(),
            in_front: Vec::new(),
            closed: BTreeMap::new(),
            older: BTreeMap::new(),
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

    /// Those that this agent may know of, in the order of the tab bar.
    pub fn tabs(&self, client: ClientId) -> impl Iterator<Item = &SharedTab> {
        let tabs = self.tabs.iter();
        tabs.filter(move |tab| tab.seen_by.includes(client))
    }

    /// Or [`Reason::TabClosed`], or [`Reason::NoSuchThing`] for everything that this agent may not know of.
    pub fn tab(&self, client: ClientId, id: TabId) -> Result<&SharedTab, Reason> {
        if let Some(tab) = self.tabs(client).find(|tab| tab.id == id) {
            return Ok(tab);
        }
        let closed = self.closed.get(&id);
        Err(match closed.is_some_and(|by| by.includes(client)) {
            true => Reason::TabClosed,
            false => Reason::NoSuchThing,
        })
    }

    /// A run that is still the one of its tab, with that tab. Or why nobody gets it: among others
    /// [`Reason::OlderRun`], [`Reason::TabClosed`], and [`Reason::NoSuchThing`] for everything that this agent may not
    /// know of.
    pub fn run(&self, client: ClientId, id: RunId) -> Result<(&SharedTab, &SharedRun), Reason> {
        if let Some(tab) = self.tabs(client).find(|tab| tab.run == Some(id)) {
            let work = tab.work.as_ref().map_err(Clone::clone)?;
            let run = work.run.as_ref().ok_or(Reason::NoSuchThing)?;
            return Ok((tab, run));
        }
        match self.older.get(&id) {
            Some((by, why)) if by.includes(client) => Err(why.clone()),
            _ => Err(Reason::NoSuchThing),
        }
    }

    /// What is on top of each side, the one with the focus first. Only tabs that the human shares with everybody.
    pub fn in_front(&self) -> &[TabId] {
        &self.in_front
    }
}
