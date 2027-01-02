//! What `store` holds if it does what the workspace tells it, at once or step by step.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use tandem_core::*;

use super::agents::Said;

#[derive(Clone)]
pub struct Disk {
    readable: BTreeMap<SourceId, Source>,
    unreadable: BTreeMap<SourceId, UnreadableSource>,
    /// Those that are just being removed.
    going: BTreeSet<SourceId>,
    workspace: StoredWorkspace,
    agents: Result<StoredAgents, StoreError>,
    /// What the human had said and written when that was saved.
    said: BTreeMap<SourceId, Said>,
    texts: BTreeMap<TabId, String>,
}

/// What the human has said and written until now, for whatever is saved of it.
#[derive(Clone, Default)]
pub struct Meant {
    pub said: BTreeMap<SourceId, Said>,
    pub texts: BTreeMap<TabId, String>,
}

impl Disk {
    pub fn new(stored: Stored, meant: Meant) -> Self {
        let StoredSources {
            readable,
            unreadable,
        } = stored.sources;
        Self {
            readable: readable.into_iter().map(|one| (one.id, one)).collect(),
            unreadable: unreadable.into_iter().map(|one| (one.id, one)).collect(),
            going: BTreeSet::new(),
            workspace: stored.workspace,
            agents: stored.agents,
            said: meant.said,
            texts: meant.texts,
        }
    }

    pub fn stored(&self) -> Stored {
        Stored {
            sources: StoredSources {
                readable: self.readable.values().cloned().collect(),
                unreadable: self.unreadable.values().cloned().collect(),
            },
            workspace: self.workspace.clone(),
            agents: self.agents.clone(),
            ..Stored::default()
        }
    }

    pub fn source(&self, id: SourceId) -> Option<&Source> {
        self.readable.get(&id)
    }

    pub fn is_going(&self, source: SourceId) -> bool {
        self.going.contains(&source)
    }

    pub fn has(&self, source: SourceId) -> bool {
        self.readable.contains_key(&source) || self.unreadable.contains_key(&source)
    }

    pub fn agents(&self) -> Option<&StoredAgents> {
        self.agents.as_ref().ok()
    }

    /// What the human had said about the sources that are there, when it was written down.
    pub fn meant(&self) -> Meant {
        let said = self.said.iter().filter(|(id, _)| self.has(**id));
        Meant {
            said: said.map(|(id, said)| (*id, said.clone())).collect(),
            texts: self.texts.clone(),
        }
    }

    /// Does everything at once.
    pub fn take(&mut self, envelope: &Envelope, applied: &Applied, meant: &Meant) {
        self.hears(envelope);
        for effect in &applied.effects {
            match effect {
                Effect::SaveSource(source) => {
                    self.save(&StoredSources::from(vec![Source::clone(source)]));
                }
                Effect::SaveSources(changed) => self.save(changed),
                Effect::RemoveSource { source, .. } => drop(self.going.insert(*source)),
                Effect::SaveWorkspace(workspace) => self.save_tabs(workspace, &meant.texts),
                Effect::SaveAgents(agents) => {
                    self.agents = Ok(StoredAgents::clone(agents));
                    self.said = meant.said.clone();
                }
                _ => {}
            }
        }
    }

    /// A source is removed before the workspace hears of it.
    fn hears(&mut self, envelope: &Envelope) {
        if let Command::SourceChanged {
            source,
            change: SourceChange::Removed(removed),
        } = &envelope.command
        {
            self.going.remove(source);
            if removed.is_ok() {
                self.readable.remove(source);
                self.unreadable.remove(source);
            }
        }
    }

    fn save(&mut self, changed: &StoredSources) {
        for source in &changed.readable {
            self.stays(source.id);
            self.readable.insert(source.id, source.clone());
        }
        for source in &changed.unreadable {
            self.stays(source.id);
            self.unreadable.insert(source.id, source.clone());
        }
    }

    fn stays(&self, source: SourceId) {
        let going = self.going.contains(&source);
        assert!(!going, "{source} would be back after it was removed");
    }

    fn save_tabs(&mut self, workspace: &StoredWorkspace, texts: &BTreeMap<TabId, String>) {
        self.workspace = workspace.clone();
        self.texts = texts.clone();
    }

    /// Who is connected, and whether agents are paused.
    fn save_clients(&mut self, from: &StoredAgents) {
        if self.agents.is_err() {
            self.said.clear();
        }
        let policies = self.agents.as_ref().ok();
        let policies = policies.map(|agents| agents.policies.clone());
        self.agents = Ok(StoredAgents {
            policies: policies.unwrap_or_default(),
            ..from.clone()
        });
    }

    fn save_policy(&mut self, id: SourceId, from: &StoredAgents, said: &BTreeMap<SourceId, Said>) {
        let is_there = self.has(id);
        let Ok(agents) = &mut self.agents else {
            return;
        };
        agents.policies.remove(&id);
        self.said.remove(&id);
        if let Some(policy) = from.policies.get(&id).filter(|_| is_there) {
            agents.policies.insert(id, policy.clone());
            self.said
                .extend(said.get(&id).map(|said| (id, said.clone())));
        }
    }
}

/// Three things are saved without waiting for each other.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    Sources,
    Tabs,
    Agents,
}

/// The same disk, if it takes its time, refuses something, and the app can end before it is ready.
pub struct Slow {
    pub disk: Disk,
    sources: VecDeque<StoredSources>,
    tabs: Option<(Arc<StoredWorkspace>, BTreeMap<TabId, String>)>,
    agents: Option<Job>,
    /// What the workspace has not heard yet.
    pub answers: VecDeque<(SourceId, bool)>,
    /// The last one of which everything was saved.
    pub saved: Arc<StoredAgents>,
    /// Since the start.
    pub has_saved_agents: bool,
    /// What could not be saved the last time, and what was there afterwards.
    pub refused: Option<(Arc<StoredAgents>, Arc<StoredAgents>)>,
    /// The workspace has heard of that, and nothing has happened since.
    has_heard: bool,
}

/// First who is connected, and then one policy after the other.
struct Job {
    agents: Arc<StoredAgents>,
    said: BTreeMap<SourceId, Said>,
    steps: Vec<Option<SourceId>>,
    next: usize,
    refused: bool,
}

impl Slow {
    pub fn new(disk: Disk) -> Self {
        Self {
            saved: Arc::new(disk.agents().cloned().unwrap_or_default()),
            disk,
            sources: VecDeque::new(),
            tabs: None,
            agents: None,
            answers: VecDeque::new(),
            has_saved_agents: false,
            refused: None,
            has_heard: false,
        }
    }

    /// Whether the workspace can know exactly what is there.
    pub fn is_known(&self) -> bool {
        self.has_heard && self.sources.is_empty() && self.answers.is_empty()
    }

    pub fn take(&mut self, envelope: &Envelope, applied: &Applied, meant: &Meant) {
        self.disk.hears(envelope);
        if let Command::SourceChanged {
            source,
            change: SourceChange::Removed(Ok(())),
        } = &envelope.command
        {
            for waiting in &mut self.sources {
                waiting.readable.retain(|one| one.id != *source);
                waiting.unreadable.retain(|one| one.id != *source);
            }
        }
        match &envelope.command {
            Command::AgentsNotSaved { tried, .. } => {
                let mut job = self.agents.iter();
                self.has_heard = job.any(|job| job.next == 0 && Arc::ptr_eq(&job.agents, tried));
            }
            // In these tests that can also be something that was there long ago.
            Command::AgentsSaved(_) => self.has_heard = false,
            _ => {}
        }
        for effect in &applied.effects {
            match effect {
                Effect::SaveSource(source) => {
                    let one = vec![Source::clone(source)];
                    self.sources.push_back(one.into());
                }
                Effect::SaveSources(changed) => self.sources.push_back(changed.clone()),
                Effect::SaveWorkspace(workspace) => {
                    self.tabs = Some((workspace.clone(), meant.texts.clone()));
                }
                Effect::SaveAgents(agents) => {
                    self.agents = Some(self.job(agents, meant));
                    self.has_heard = false;
                }
                _ => {}
            }
        }
    }

    fn job(&self, agents: &Arc<StoredAgents>, meant: &Meant) -> Job {
        for source in agents.policies.keys() {
            assert!(
                self.disk.has(*source),
                "nobody has stored {source}, and its policy is saved"
            );
        }
        let before = self.disk.agents().into_iter();
        let before = before.flat_map(|agents| agents.policies.keys());
        let all: BTreeSet<_> = before.chain(agents.policies.keys()).copied().collect();
        Job {
            agents: agents.clone(),
            said: meant.said.clone(),
            steps: [None]
                .into_iter()
                .chain(all.into_iter().map(Some))
                .collect(),
            next: 0,
            refused: false,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.sources.is_empty() && self.tabs.is_none() && self.agents.is_none()
    }

    /// One step, which can fail. What was refused is tried again, except for a source: that one is named to the human.
    pub fn works(&mut self, part: Part, does: bool) {
        match part {
            Part::Sources => {
                let Some(changed) = self.sources.pop_front() else {
                    return;
                };
                if does {
                    self.disk.save(&changed);
                }
                let readable = changed.readable.iter().map(|one| one.id);
                let all = readable.chain(changed.unreadable.iter().map(|one| one.id));
                self.answers.extend(all.map(|id| (id, does)));
            }
            Part::Tabs => {
                if does && let Some((workspace, texts)) = self.tabs.take() {
                    self.disk.save_tabs(&workspace, &texts);
                }
            }
            Part::Agents => {
                let Some(job) = &mut self.agents else { return };
                self.has_heard = false;
                match job.steps[job.next] {
                    _ if !does => job.refused = true,
                    None => self.disk.save_clients(&job.agents),
                    Some(source) => self.disk.save_policy(source, &job.agents, &job.said),
                }
                job.next += 1;
                if job.next < job.steps.len() {
                    return;
                }
                if job.refused {
                    (job.next, job.refused) = (0, false);
                    let there = self.disk.agents().cloned();
                    self.refused = there.map(|there| (job.agents.clone(), there.into()));
                } else {
                    self.saved = job.agents.clone();
                    self.has_saved_agents = true;
                    self.agents = None;
                    self.refused = None;
                }
            }
        }
    }
}
