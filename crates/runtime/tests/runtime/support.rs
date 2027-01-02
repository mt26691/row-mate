use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use tandem_core::{
    Actor, AgentMode, AgentStore, AuditEntry, AuditLog, CallId, ClientId, Command, Conclusion,
    Effect, Envelope, Environment, FoundColumns, MaskList, PasswordAnswer, PasswordQuestion,
    PasswordState, PostgresConfig, Progress, Reply, RunEnd, RunId, RunLimits, RunState, RunTarget,
    Secret, Source, SourceChange, SourceConfig, SourceId, SourceStore, StoreError, Stored,
    StoredAgents, StoredSources, StoredWorkspace, TabId, TextRange, Timestamp, TlsMode, Workspace,
    WorkspaceId, WorkspaceStore,
};
use tandem_policy::Gate;
use tandem_runtime::{Answers, DataStore, Ids, Parts, Runtime};
use tandem_testkit::FakeConnector;
use tandem_testkit::connector_api::Connector;
use tokio::runtime::Handle;
use tokio::time::{Instant, timeout};

/// Something that must not be seen anywhere. Every stand-in here says it when it panics.
pub const MARKER: &str = "zq-marker";

/// Large enough that a run brings several batches before it pauses.
pub fn limits() -> RunLimits {
    RunLimits::rows(10_000)
}

pub fn let_see(source: SourceId) -> Command {
    Command::SetAgentMode {
        source,
        mode: AgentMode::Draft,
        for_production: false,
    }
}

/// What `app` does, without a window: it applies commands, hands on the effects, and listens.
pub struct App {
    pub workspace: Workspace,
    pub runtime: Option<Runtime>,
    pub answers: Answers,
    pub ids: Ids,
    /// Everything that the runtime told, and when.
    pub heard: Vec<(Instant, Command)>,
}

pub fn config() -> SourceConfig {
    SourceConfig::Postgres(PostgresConfig {
        host: "localhost".into(),
        port: 5432,
        database: "test".into(),
        role: "tester".into(),
        schema: None,
        tls: TlsMode::Off,
        authority: None,
        instance: None,
    })
}

/// One that was there at the start.
pub fn stored(number: u64, password: PasswordState) -> Source {
    Source {
        id: SourceId::new(number),
        name: "stored".into(),
        environment: Environment::Local,
        config: config(),
        password,
        group: None,
    }
}

impl App {
    /// With one source that needs no password.
    pub fn new(fake: &FakeConnector) -> Self {
        Self::with(Arc::new(fake.clone()), Arc::default())
    }

    pub fn with(connector: Arc<dyn Connector>, store: Arc<FakeStore>) -> Self {
        Self::on(&Handle::current(), connector, store)
    }

    pub fn on(handle: &Handle, connector: Arc<dyn Connector>, store: Arc<FakeStore>) -> Self {
        Self::over(handle, connector, store)
    }

    /// With a store that is more than the fake.
    pub fn over(handle: &Handle, connector: Arc<dyn Connector>, store: Arc<dyn DataStore>) -> Self {
        let mut sources = store.sources().unwrap().readable;
        if sources.is_empty() {
            sources.push(stored(1, PasswordState::NotGiven));
        }
        let ids = Ids::unsaved();
        let parts = Parts {
            postgres: connector,
            store,
            ids: ids.clone(),
        };
        let agents = parts.store.agents();
        let (runtime, answers) = Runtime::start(handle, parts);
        let workspace = Workspace::new(Stored {
            sources: sources.into(),
            agents,
            ..Stored::default()
        });
        runtime.publish(workspace.snapshot());
        Self {
            workspace,
            runtime: Some(runtime),
            answers,
            ids,
            heard: Vec::new(),
        }
    }

    pub fn runtime(&self) -> &Runtime {
        self.runtime.as_ref().unwrap()
    }

    pub fn press(&mut self, command: Command) -> Reply {
        let envelope = self.ids.envelope(Actor::Human, command);
        let applied = self.workspace.apply(envelope, &Gate).unwrap();
        let runtime = self.runtime.as_mut().unwrap();
        runtime.carry_out(applied.effects);
        runtime.publish(self.workspace.snapshot());
        applied.reply
    }

    /// Agents see this source from now on, and it has no masked columns. Nothing reads them before T314, so this says what
    /// the runtime would.
    pub fn show(&mut self, source: SourceId) {
        let effects = self.decide(let_see(source));
        self.runtime.as_mut().unwrap().carry_out(effects);
    }

    /// Agents know of it, and what the runtime should do about it is left to the test.
    pub fn decide(&mut self, command: Command) -> Vec<Effect> {
        let envelope = self.ids.envelope(Actor::Human, command);
        let applied = self.workspace.apply(envelope, &Gate).unwrap();
        let mut others = Vec::new();
        for effect in applied.effects {
            let Effect::FindMasked { source, order } = effect else {
                others.push(effect);
                continue;
            };
            let list = MaskList {
                at: Timestamp::from_micros(0),
                masked: Vec::new(),
                tables: [].into(),
            };
            let change = SourceChange::MaskedColumns {
                order: order.number,
                found: Ok(FoundColumns::new(&order, list)),
            };
            let source = source.id;
            let change = Command::SourceChanged { source, change };
            let envelope = self.ids.envelope(Actor::System, change);
            self.workspace.apply(envelope, &Gate).unwrap();
        }
        self.runtime().publish(self.workspace.snapshot());
        others
    }

    /// A tab of the first source.
    pub fn tab(&mut self, text: &str) -> TabId {
        let source = self.workspace.sources().next().unwrap().id;
        self.tab_of(source, text)
    }

    pub fn tab_of(&mut self, source: SourceId, text: &str) -> TabId {
        let open = Command::OpenTab {
            source,
            title: None,
            text: text.into(),
        };
        match self.press(open) {
            Reply::TabOpened { tab, .. } => tab,
            other => panic!("{other:?}"),
        }
    }

    pub fn run(&mut self, tab: TabId) -> RunId {
        self.run_this(tab, RunTarget::All, limits())
    }

    pub fn run_this(&mut self, tab: TabId, target: RunTarget, limits: RunLimits) -> RunId {
        let revision = self.workspace.tab(tab).unwrap().revision;
        let run = Command::RunTab {
            tab,
            revision,
            target,
            limits,
            reason: None,
        };
        match self.press(run) {
            Reply::RunStarted(run) => run,
            other => panic!("{other:?}"),
        }
    }

    pub fn cancel(&mut self, run: RunId) {
        self.press(Command::CancelRun { run });
    }

    /// The next thing that the runtime tells, already applied. `None` if nothing comes for an hour, or ever again.
    pub async fn hear(&mut self) -> Option<Command> {
        let hour = Duration::from_secs(3600);
        let envelope = timeout(hour, self.answers.next()).await.ok()??;
        Some(self.take(envelope))
    }

    fn take(&mut self, envelope: Envelope) -> Command {
        let command = envelope.command.clone();
        assert_eq!(envelope.actor, Actor::System);
        // One that passed a command of ours is refused, and that is no fault.
        if let Ok(applied) = self.workspace.apply(envelope, &Gate)
            && let Some(runtime) = &mut self.runtime
        {
            runtime.carry_out(applied.effects);
            runtime.publish(self.workspace.snapshot());
        }
        self.heard.push((Instant::now(), command.clone()));
        command
    }

    pub async fn until(&mut self, met: impl Fn(&Self) -> bool) {
        while !met(self) {
            let heard = self.hear().await;
            assert!(
                heard.is_some(),
                "nothing more came, after {:#?}",
                self.heard
            );
        }
    }

    pub async fn until_over(&mut self, run: RunId) -> RunEnd {
        self.until(|app| app.end(run).is_some()).await;
        self.end(run).unwrap()
    }

    /// Until the run waits at its limit with this many rows.
    pub async fn until_paused(&mut self, run: RunId, rows: u64) {
        self.until(|app| {
            let run = app.workspace.run(run).unwrap();
            matches!(run.state, RunState::Paused { .. }) && run.tally.rows == rows
        })
        .await;
    }

    pub async fn until_state(&mut self, run: RunId, state: RunState) {
        self.until(|app| app.workspace.run(run).unwrap().state == state)
            .await;
    }

    /// Until the human is asked for a password of this source, and can answer.
    pub async fn until_asked(&mut self, source: SourceId) -> PasswordQuestion {
        let asked = |app: &Self| {
            let question = app.workspace.password_question(source).cloned();
            question.filter(|question| !question.answered)
        };
        self.until(|app| asked(app).is_some()).await;
        asked(self).unwrap()
    }

    pub fn answer(&mut self, source: SourceId, answer: PasswordAnswer) {
        self.press(Command::AnswerPassword { source, answer });
    }

    /// Lets happen whatever happens by itself within this time.
    pub async fn listen_for(&mut self, time: Duration) {
        let _ = timeout(time, async { while self.hear().await.is_some() {} }).await;
    }

    /// The same while something holds a whole thread. Then the clock of a test stands still, and only real time passes.
    pub async fn listen_really(&mut self, time: Duration) {
        let start = std::time::Instant::now();
        while start.elapsed() < time {
            while let Some(envelope) = self.answers.try_next() {
                self.take(envelope);
            }
            tokio::task::yield_now().await;
        }
    }

    pub fn password(&self, source: SourceId) -> PasswordState {
        self.workspace.source(source).unwrap().password
    }

    pub fn end(&self, run: RunId) -> Option<RunEnd> {
        match &self.workspace.run(run).unwrap().state {
            RunState::Finished(end) => Some(end.clone()),
            _ => None,
        }
    }

    /// How often the runtime said that the run is over.
    pub fn times_finished(&self, run: RunId) -> usize {
        let finished = |heard: &&(Instant, Command)| matches!(heard.1, Command::RunFinished { run: this, .. } if this == run);
        self.heard.iter().filter(finished).count()
    }

    pub fn progress(&self, of: RunId) -> Vec<(Instant, Progress)> {
        let progress = self.heard.iter().filter_map(|(at, command)| match command {
            Command::RunProgress { run, progress } if *run == of => Some((*at, *progress)),
            _ => None,
        });
        progress.collect()
    }

    /// The rows that a grid would show now.
    pub fn rows(&self, run: RunId) -> usize {
        self.runtime().results().rows(run).unwrap().len()
    }
}

pub fn selection(from: usize, to: usize) -> RunTarget {
    RunTarget::Selection(TextRange::new(from, to))
}

/// Keeps everything in memory, and its keychain can refuse, wait for a human, or panic.
#[derive(Default)]
pub struct FakeStore {
    pub sources: Mutex<BTreeMap<SourceId, Source>>,
    /// Each with the login that it was given for, as in the real one.
    pub passwords: Mutex<BTreeMap<SourceId, (SourceConfig, Secret)>>,
    pub disk: Mutex<Mood>,
    pub keychain: Mutex<Mood>,
    /// How often the keychain was asked for a password.
    pub asked: Mutex<usize>,
    /// Every state that was saved, and when.
    pub saves: Mutex<Vec<(Instant, StoredWorkspace)>>,
    /// Every time that somebody tried to save tabs.
    pub tries: Mutex<Vec<Instant>>,
    /// Every time that somebody tried to save what holds for agents, and the states that were saved.
    pub agent_tries: Mutex<Vec<Instant>>,
    pub agents: Mutex<Vec<StoredAgents>>,
    /// What agents did, the oldest first.
    pub calls: Mutex<Vec<AuditEntry>>,
    /// Everything that was said about them, in its order.
    pub conclusions: Mutex<Vec<(CallId, Conclusion)>>,
    /// Whether calls, and what became of them, can be recorded.
    pub calls_log: Mutex<Mood>,
    pub answers_log: Mutex<Mood>,
    /// Whether what holds for agents, and what they did, can be read.
    pub agents_read: Mutex<Mood>,
    /// Which sources and which passwords there were after each change. If the app had ended there, the next start would
    /// have found this.
    pub history: Mutex<Vec<(BTreeSet<SourceId>, BTreeSet<SourceId>)>>,
    /// Somebody claimed to know what is stored here, and was wrong.
    pub misled: Mutex<bool>,
}

#[derive(Clone, Default)]
pub enum Mood {
    #[default]
    Works,
    Refuses,
    /// And then it works.
    RefusesOnce,
    IsFull,
    Panics,
    /// It has written everything when it says that it has not. Only for tabs and layout, and for agents.
    FailsAfterwards,
    /// Does not answer before somebody opens it, and then it works.
    WaitsFor(Arc<Lock>),
}

impl Mood {
    fn act(mood: &Mutex<Self>, error: StoreError) -> Result<(), StoreError> {
        let now = mood.lock().unwrap().clone();
        match now {
            Self::Works | Self::FailsAfterwards => Ok(()),
            Self::Refuses => Err(error),
            Self::RefusesOnce => {
                *mood.lock().unwrap() = Self::Works;
                Err(error)
            }
            Self::IsFull => Err(StoreError::DiskFull),
            Self::Panics => panic!("the store panics, as the test asked, and says {MARKER}"),
            Self::WaitsFor(lock) => {
                lock.pass();
                Ok(())
            }
        }
    }
}

/// Holds a whole thread, as the real keychain does while it asks the human.
#[derive(Default)]
pub struct Lock {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}

impl Lock {
    pub fn pass(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.changed.notify_all();
        drop(self.changed.wait_while(state, |state| !state.1).unwrap());
    }

    pub fn open(&self) {
        self.state.lock().unwrap().1 = true;
        self.changed.notify_all();
    }

    /// Returns when a thread stands here. For a test whose tasks all share its own thread.
    pub async fn reached(&self) {
        while !self.state.lock().unwrap().0 {
            tokio::task::yield_now().await;
        }
    }

    /// The same for a test that has nothing else to do on its thread.
    pub fn wait_until_reached(&self) {
        let state = self.state.lock().unwrap();
        drop(self.changed.wait_while(state, |state| !state.0).unwrap());
    }
}

impl FakeStore {
    pub fn holding(source: Source) -> Self {
        let store = Self::default();
        store.sources.lock().unwrap().insert(source.id, source);
        store
    }

    pub fn set_keychain(&self, mood: Mood) {
        *self.keychain.lock().unwrap() = mood;
    }

    pub fn set_disk(&self, mood: Mood) {
        *self.disk.lock().unwrap() = mood;
    }

    pub fn stored(&self, source: SourceId) -> Option<Source> {
        self.sources.lock().unwrap().get(&source).cloned()
    }

    fn remember(&self) {
        let sources = self.sources.lock().unwrap().keys().copied().collect();
        let passwords = self.passwords.lock().unwrap().keys().copied().collect();
        self.history.lock().unwrap().push((sources, passwords));
    }

    /// Whoever it was given for.
    pub fn stored_password(&self, source: SourceId) -> Option<Secret> {
        let passwords = self.passwords.lock().unwrap();
        passwords.get(&source).map(|(_, password)| password.clone())
    }

    /// For where the stored source leads, and without a word to anybody.
    pub fn put_password(&self, source: SourceId, password: &str) {
        let login = self.stored(source).unwrap().config;
        let entry = (login, Secret::new(password));
        self.passwords.lock().unwrap().insert(source, entry);
    }
}

impl SourceStore for FakeStore {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        let sources: Vec<_> = self.sources.lock().unwrap().values().cloned().collect();
        Ok(sources.into())
    }

    fn save_source(&self, source: &Source) -> Result<(), StoreError> {
        Mood::act(&self.disk, StoreError::NotWritable)?;
        self.sources
            .lock()
            .unwrap()
            .insert(source.id, source.clone());
        self.remember();
        Ok(())
    }

    fn save_sources(&self, sources: &StoredSources) -> Result<(), StoreError> {
        Mood::act(&self.disk, StoreError::NotWritable)?;
        let mut kept = self.sources.lock().unwrap();
        kept.extend(sources.readable.iter().map(|one| (one.id, one.clone())));
        Ok(())
    }

    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError> {
        Mood::act(&self.keychain, StoreError::KeychainRefused)?;
        let entry = (login.clone(), password.clone());
        self.passwords.lock().unwrap().insert(source, entry);
        self.remember();
        Ok(())
    }

    fn password(
        &self,
        source: SourceId,
        login: &SourceConfig,
    ) -> Result<Option<Secret>, StoreError> {
        *self.asked.lock().unwrap() += 1;
        Mood::act(&self.keychain, StoreError::KeychainRefused)?;
        let found = self.passwords.lock().unwrap().get(&source).cloned();
        let found =
            found.filter(|(given_for, _)| given_for.password_login() == login.password_login());
        Ok(found.map(|(_, password)| password))
    }

    fn remove_password(&self, source: SourceId) -> Result<(), StoreError> {
        Mood::act(&self.keychain, StoreError::KeychainRefused)?;
        self.passwords.lock().unwrap().remove(&source);
        self.remember();
        Ok(())
    }

    fn remove_source(&self, source: SourceId) -> Result<(), StoreError> {
        Mood::act(&self.disk, StoreError::NotWritable)?;
        self.sources.lock().unwrap().remove(&source);
        self.remember();
        Ok(())
    }
}

impl WorkspaceStore for FakeStore {
    fn workspace(&self, id: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError> {
        let saves = self.saves.lock().unwrap();
        let last = saves.iter().rfind(|(_, saved)| saved.id == id);
        Ok(last.map(|(_, saved)| saved.clone()))
    }

    fn save_workspace(
        &self,
        now: &StoredWorkspace,
        before: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError> {
        self.tries.lock().unwrap().push(Instant::now());
        Mood::act(&self.disk, StoreError::NotWritable)?;
        let stored = self.workspace(now.id)?;
        let Some(before) = before else {
            self.saves
                .lock()
                .unwrap()
                .push((Instant::now(), now.clone()));
            return Ok(());
        };
        // The real one would write a difference to something else, and a tab would be gone.
        if stored.unwrap_or_default() != *before {
            *self.misled.lock().unwrap() = true;
            return Err(StoreError::NotWritable);
        }
        if before != now {
            self.saves
                .lock()
                .unwrap()
                .push((Instant::now(), now.clone()));
        }
        match *self.disk.lock().unwrap() {
            Mood::FailsAfterwards => Err(StoreError::NotWritable),
            _ => Ok(()),
        }
    }
}

impl AgentStore for FakeStore {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        Mood::act(&self.agents_read, StoreError::NotReadable)?;
        let saved = self.agents.lock().unwrap().last().cloned();
        Ok(saved.unwrap_or_default())
    }

    fn save_agents(
        &self,
        now: &StoredAgents,
        before: Option<&StoredAgents>,
    ) -> Result<(), StoreError> {
        self.agent_tries.lock().unwrap().push(Instant::now());
        Mood::act(&self.disk, StoreError::NotWritable)?;
        if before.is_some_and(|before| self.agents().as_ref() != Ok(before)) {
            *self.misled.lock().unwrap() = true;
            return Err(StoreError::NotWritable);
        }
        self.agents.lock().unwrap().push(now.clone());
        match *self.disk.lock().unwrap() {
            Mood::FailsAfterwards => Err(StoreError::NotWritable),
            _ => Ok(()),
        }
    }
}

impl AuditLog for FakeStore {
    fn record(&self, entry: &AuditEntry) -> Result<CallId, StoreError> {
        Mood::act(&self.disk, StoreError::NotWritable)?;
        Mood::act(&self.calls_log, StoreError::NotWritable)?;
        let mut calls = self.calls.lock().unwrap();
        calls.push(entry.clone());
        Ok(CallId::new(calls.len() as u64 - 1))
    }

    fn conclude(&self, call: CallId, conclusion: &Conclusion) -> Result<(), StoreError> {
        Mood::act(&self.disk, StoreError::NotWritable)?;
        Mood::act(&self.answers_log, StoreError::NotWritable)?;
        let said = (call, conclusion.clone());
        self.conclusions.lock().unwrap().push(said);
        let entry = &mut self.calls.lock().unwrap()[call.number() as usize];
        entry.class = conclusion.class;
        entry.decision = conclusion.decision.clone();
        entry.took = conclusion.took;
        Ok(())
    }

    fn last_calls(&self, client: ClientId, most: usize) -> Result<Vec<AuditEntry>, StoreError> {
        Mood::act(&self.agents_read, StoreError::NotReadable)?;
        let calls = self.calls.lock().unwrap();
        let by_this = calls.iter().rev().filter(|call| call.client == client);
        Ok(by_this.take(most).cloned().collect())
    }

    fn calls_since(&self, client: ClientId, since: Timestamp) -> Result<u64, StoreError> {
        let calls = self.last_calls(client, usize::MAX)?;
        let count = calls.iter().filter(|call| call.at >= since).count();
        Ok(count.try_into().unwrap())
    }
}
