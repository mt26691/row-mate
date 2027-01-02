use std::sync::{Arc, Weak};
use std::time::Duration;

use tandem_connector_api::{
    AddressError, Capabilities, Connector, FoundSources, Language, SourceDraft, SourceReport,
    StatementSpan,
};
use tandem_core::{
    Actor, AgentStore, AuditEntry, AuditLog, ClientId, ConnectCause, ConnectError, Effect, Secret,
    Snapshot, Source, SourceConfig, SourceId, SourceStore, StorageState, StoreError,
    StoredWorkspace, TabText, Timestamp, WorkspaceStore,
};
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, mpsc, oneshot, watch};
use tokio::time::timeout;

use crate::agent::{AgentView, Journal, Seen, Shared};
use crate::catalog::Catalogs;
use crate::connectors::{Connectors, Kind, NotBuilt};
use crate::effects::{Effects, Work};
use crate::guard::{Broke, blocking, guard};
use crate::results::{MEMORY_CAP, Memory, sweep};
use crate::saving::OnDisk;
use crate::{Answers, HumanResults, Ids, Pending, answers};

/// A form waits this long for a connector that does not know when to stop. Connectors have limits of their own, which
/// are shorter and say more.
const FORM_PATIENCE: Duration = Duration::from_secs(60);

/// Keeps all that outlives the program. Whoever keeps every part of it is one.
pub trait DataStore: SourceStore + WorkspaceStore + AgentStore + AuditLog {}

impl<T: SourceStore + WorkspaceStore + AgentStore + AuditLog> DataStore for T {}

/// What the runtime works with. `desktop` puts it together, and a test does with stand-ins.
pub struct Parts {
    /// For every [`SourceConfig::Postgres`].
    pub postgres: Arc<dyn Connector>,
    pub store: Arc<dyn DataStore>,
    /// The same that the interface uses.
    pub ids: Ids,
}

/// Does everything that takes time, so that the interface never does. `app` holds it beside the workspace.
///
/// No method waits. Dropping it ends all runs and closes all connections, as [`Closer::close`] does.
pub struct Runtime {
    on: Handle,
    connectors: Arc<Connectors>,
    work: mpsc::UnboundedSender<Work>,
    results: HumanResults,
    catalogs: Catalogs,
    shared: watch::Sender<Shared>,
    agents: AgentView,
    journal: Journal,
    /// For what somebody wants to read once. Everything that is written goes through the effects, and they hold the store
    /// until the end. If this did too, it would stay locked after that.
    store: Weak<dyn DataStore>,
    on_disk: watch::Receiver<OnDisk<StoredWorkspace>>,
    /// One text at a time is searched for statements. Of those that wait, only the newest is still wanted.
    splitting: Arc<Semaphore>,
    closer: Closer,
}

impl Runtime {
    /// `on` comes from [`Workers`](crate::Workers), or from the tokio of a test.
    ///
    /// The answers belong to the interface thread, which applies each of them to the workspace.
    pub fn start(on: &Handle, parts: Parts) -> (Self, Answers) {
        let (reply, answers) = answers::channel(parts.ids);
        // Without a bound, because the interface must not wait. What arrives here was pressed by a human.
        let (work, waiting) = mpsc::unbounded_channel();
        let closer = Closer {
            on: on.clone(),
            closing: Arc::new(watch::Sender::new(false)),
            closed: Arc::new(watch::Sender::new(false)),
        };
        let connectors = Arc::new(Connectors {
            postgres: Kind::of(parts.postgres),
            big_query: Kind::of(Arc::new(NotBuilt)),
        });
        let (memory, garbage) = Memory::new(MEMORY_CAP);
        on.spawn(sweep(garbage));
        let (all, store, end) = (connectors.clone(), parts.store, closer.clone());
        let to_read = Arc::downgrade(&store);
        let results = HumanResults::new(memory.clone());
        let catalogs = Catalogs::new(on, work.clone());
        let for_effects = catalogs.clone();
        let (saved, on_disk) = watch::channel(None);
        let log: Weak<dyn DataStore> = to_read.clone();
        let (journal, seen) = (Journal::new(log), Seen::default());
        let closing = || closer.closing.subscribe();
        on.spawn(journal.clone().keep_trying(closing()));
        on.spawn(seen.clone().report(reply.clone(), closing()));
        let (shared, for_agents) = watch::channel(None);
        let agents = AgentView::new(on, for_agents, catalogs.clone(), journal.clone(), seen);
        let recorded = journal.clone();
        on.spawn(async move {
            let effects = Effects::new(reply, all, store, memory, for_effects, saved, recorded);
            effects.carry_out(waiting, end.closing.subscribe()).await;
            end.closed.send_replace(true);
        });
        let runtime = Self {
            on: on.clone(),
            connectors,
            work,
            results,
            catalogs,
            shared,
            agents,
            journal,
            store: to_read,
            on_disk,
            splitting: Arc::new(Semaphore::new(1)),
            closer,
        };
        (runtime, answers)
    }

    /// Takes the effects of one [`Applied`](tandem_core::Applied), and returns before anything was done. What comes of
    /// them arrives in [`Answers`]: exactly one [`RunFinished`](tandem_core::Command::RunFinished) for each
    /// [`Effect::StartRun`], whatever happens.
    pub fn carry_out(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            let rows = match &effect {
                Effect::StartRun { run, .. } => {
                    let rows = self.results.expect(run.id);
                    // Where the human starts a run, there they look.
                    if run.actor == Actor::Human {
                        self.results.viewed(run.id);
                    }
                    Some(rows)
                }
                Effect::DropResult { run } => {
                    self.results.forget(*run);
                    None
                }
                Effect::SaveSource(source) => {
                    self.catalogs.source_is(source);
                    None
                }
                Effect::SaveSources(sources) => {
                    for source in &sources.readable {
                        self.catalogs.source_is(&Arc::new(source.clone()));
                    }
                    None
                }
                _ => None,
            };
            // Nobody listens only after the end of tokio, and then the program ends too.
            let _ = self.work.send(Work::Effect(effect, rows));
        }
    }

    /// For a human who has made room on the disk and does not want to wait for the next try, which comes by itself a few
    /// seconds after each error. Says what came of it, which also arrives as
    /// [`StorageChanged`](tandem_core::Command::StorageChanged) if it is news. Dropping the answer stops nothing.
    pub fn save_again(&self) -> Pending<StorageState> {
        self.ask_disk(Work::SaveAgain)
    }

    /// The same for what the human has decided about agents and for what agents do, which arrives as
    /// [`AgentStorageChanged`](tandem_core::Command::AgentStorageChanged).
    pub fn save_agents_again(&self) -> Pending<StorageState> {
        let (decided, journal) = (self.ask_disk(Work::SaveAgentsAgain), self.journal.clone());
        let broken = || StorageState::NotSaved(StoreError::NotWritable);
        Pending::start(&self.on, broken, async move {
            match tokio::join!(decided, journal.try_again()) {
                (StorageState::Works, journal) => journal,
                (trouble, _) => trouble,
            }
        })
    }

    fn ask_disk(&self, work: fn(oneshot::Sender<StorageState>) -> Work) -> Pending<StorageState> {
        let broken = || StorageState::NotSaved(StoreError::NotWritable);
        let (answer, answered) = oneshot::channel();
        let _ = self.work.send(work(answer));
        Pending::start(&self.on, broken, async move {
            answered.await.unwrap_or_else(|_| broken())
        })
    }

    /// For when the disk has taken a source at last. A password that came while the disk refused the source never got to
    /// the keychain, and the human would have to type it again after the next start.
    ///
    /// It means that password only, and only if the human has said nothing else about it since. Unlike
    /// [`Command::StorePassword`](tandem_core::Command::StorePassword), with which they say so now. Answers whether there
    /// was one. Then [`PasswordState::Saving`](tandem_core::PasswordState::Saving) has been told before. Dropping the
    /// answer stops nothing.
    pub fn store_refused_password(&self, source: SourceId) -> Pending<bool> {
        let (answer, answered) = oneshot::channel();
        let _ = self.work.send(Work::StoreRefusedPassword(source, answer));
        Pending::start(&self.on, || false, async move {
            answered.await.unwrap_or(false)
        })
    }

    /// The last state of the tabs that the disk took. What the human has done since then is lost if the program ends and
    /// cannot save it. `None` if nothing was saved since the start: then the disk has what was read from it.
    pub fn saved_tabs(&self) -> Option<Arc<StoredWorkspace>> {
        self.on_disk.borrow().clone()
    }

    /// What this agent has called last, the newest first and no more than `most`. After the end, nothing can be read.
    pub fn last_calls(
        &self,
        client: ClientId,
        most: usize,
    ) -> Pending<Result<Vec<AuditEntry>, StoreError>> {
        self.ask_store(move |store| store.last_calls(client, most))
    }

    pub fn calls_since(
        &self,
        client: ClientId,
        since: Timestamp,
    ) -> Pending<Result<u64, StoreError>> {
        self.ask_store(move |store| store.calls_since(client, since))
    }

    fn ask_store<T: Send + 'static>(
        &self,
        question: impl FnOnce(&dyn DataStore) -> Result<T, StoreError> + Send + 'static,
    ) -> Pending<Result<T, StoreError>> {
        let store = self.store.upgrade();
        let broken = || Err(StoreError::NotReadable);
        Pending::start(&self.on, broken, async move {
            let Some(store) = store else {
                return broken();
            };
            let answer = blocking(move || question(&*store)).await;
            answer.unwrap_or_else(|Broke| broken())
        })
    }

    /// Lets agents see the workspace as it is now. Call it after every command that was applied, with
    /// [`Workspace::snapshot`](tandem_core::Workspace::snapshot), and once at the start. Before that, every agent is
    /// refused.
    pub fn publish(&self, snapshot: Snapshot) {
        self.shared.send_replace(Some(Arc::new(snapshot)));
    }

    /// For whoever answers agents. It gets nothing else.
    pub fn agent_view(&self) -> AgentView {
        self.agents.clone()
    }

    /// What the sources contain.
    pub fn catalogs(&self) -> &Catalogs {
        &self.catalogs
    }

    /// The rows of all runs, for the human's eyes.
    pub fn results(&self) -> &HumanResults {
        &self.results
    }

    /// Sets how many bytes all results together may take, instead of [`MEMORY_CAP`]. A lower number frees nothing by
    /// itself: it counts for the next rows that arrive.
    pub fn keep_results_within(&self, bytes: usize) {
        self.results.keep_within(bytes);
    }

    /// What the app shows or hides for this kind of source.
    pub fn capabilities(&self, of: &SourceConfig) -> Capabilities {
        self.connectors.of(of).capabilities
    }

    /// For the colors of an editor, see [`Language::color`], and for the statements that Tandem itself writes, see
    /// [`Language::build`]. Both take a moment only. Everything else it can do has its own method here, off the interface
    /// thread.
    pub fn language(&self, of: &SourceConfig) -> Arc<dyn Language> {
        self.connectors.of(of).language.clone()
    }

    /// Every statement of a text, in its order. Pass them to [`statement_at`](crate::statement_at) with the cursor.
    ///
    /// Drop the last one before you ask for a newer text. A long text takes a while, and only one is read at a time.
    pub fn statements(&self, of: &SourceConfig, text: &TabText) -> Pending<Vec<StatementSpan>> {
        let (connector, text) = (self.connectors.of(of).connector.clone(), text.clone());
        let splitting = self.splitting.clone();
        Pending::start(&self.on, Vec::new, async move {
            let turn = splitting.acquire_owned().await;
            let found = blocking(move || {
                // Until the end of the work, also if nobody waits for it any more.
                let _turn = turn;
                let mut found = connector.language().split(&text.to_string());
                // Whoever cuts the text there would panic, and that is the interface.
                found.retain(|span| span.range.fits(&text) && span.reach.fits(&text));
                found
            });
            found.await.unwrap_or_default()
        })
    }

    /// Reads a pasted address. The address can hold a password, and so can the draft, but no error does.
    pub fn read_address(&self, address: &str) -> Pending<Result<SourceDraft, AddressError>> {
        let connector = self.connectors.postgres.connector.clone();
        let address = address.to_owned();
        let broken = || Err(AddressError::NotUnderstood);
        Pending::start(&self.on, broken, async move {
            let read = blocking(move || connector.read_address(&address));
            match timeout(FORM_PATIENCE, read).await {
                Ok(read) => read.unwrap_or_else(|Broke| broken()),
                Err(_) => Err(AddressError::NotSupported("a file that does not answer")),
            }
        })
    }

    /// Sources that files of other programs on this machine name.
    pub fn find_sources(&self) -> Pending<FoundSources> {
        let connector = self.connectors.postgres.connector.clone();
        let nothing = || FoundSources {
            sources: Vec::new(),
            ignored: Vec::new(),
        };
        Pending::start(&self.on, nothing, async move {
            let find = guard(async { connector.find_sources().await });
            match timeout(FORM_PATIENCE, find).await {
                Ok(Ok(found)) => found,
                Ok(Err(Broke)) | Err(_) => nothing(),
            }
        })
    }

    /// Connects, looks around and leaves. Saves nothing and changes no source. Without a password, the connector looks
    /// where its own tools would, such as in `.pgpass`.
    pub fn test_source(
        &self,
        to: SourceConfig,
        password: Option<Secret>,
    ) -> Pending<Result<SourceReport, ConnectError>> {
        let connector = self.connectors.of(&to).connector.clone();
        Pending::start(&self.on, || Err(broken()), test(connector, to, password))
    }

    /// The same for a source that is being changed, as long as nobody has typed another password. It uses the one that
    /// the source has, but only for [the same login](SourceConfig::is_same_login): to another host it is never sent, and
    /// then this is a test without a password. What `to` says about an instance of Google counts as little as when it is
    /// saved, see [`SourceConfig::typed_over`].
    ///
    /// The keychain may ask the human first, so this can take a minute longer.
    pub fn test_change(
        &self,
        of: Arc<Source>,
        to: SourceConfig,
    ) -> Pending<Result<SourceReport, ConnectError>> {
        let to = of.config.typed_over(to);
        let connector = self.connectors.of(&to).connector.clone();
        let (answer, found) = oneshot::channel();
        let _ = self.work.send(Work::FindPassword {
            of,
            to: to.clone(),
            answer,
        });
        Pending::start(&self.on, || Err(broken()), async move {
            match found.await {
                Ok(Ok(password)) => test(connector, to, password).await,
                Ok(Err(_)) => Err(no_answer(NOT_HANDED_OVER)),
                Err(_) => Err(broken()),
            }
        })
    }

    /// For whoever ends the program.
    pub fn closer(&self) -> Closer {
        self.closer.clone()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // Nobody would keep this up to date any more.
        self.shared.send_replace(None);
        self.closer.closing.send_replace(true);
    }
}

/// Ends everything in order, from any thread.
#[derive(Clone)]
pub struct Closer {
    on: Handle,
    closing: Arc<watch::Sender<bool>>,
    closed: Arc<watch::Sender<bool>>,
}

impl Closer {
    /// Cancels all runs, saves what is still to be saved, and closes all connections. Returns when that is done. The
    /// closing goes on even if the answer is dropped, and what the runtime is asked for afterwards does not happen.
    ///
    /// Every run still gets its [`RunFinished`](tandem_core::Command::RunFinished), as cancelled because its tab was
    /// closed.
    pub fn close(&self) -> Pending<()> {
        self.closing.send_replace(true);
        let mut closed = self.closed.subscribe();
        Pending::start(&self.on, || (), async move {
            // The only error is that everyone who could close is gone.
            let _ = closed.wait_for(|closed| *closed).await;
        })
    }
}

async fn test(
    connector: Arc<dyn Connector>,
    to: SourceConfig,
    password: Option<Secret>,
) -> Result<SourceReport, ConnectError> {
    let test = guard(async { connector.test(&to, password.as_ref()).await });
    match timeout(FORM_PATIENCE, test).await {
        Ok(tested) => tested.unwrap_or_else(|Broke| Err(broken())),
        Err(_) => Err(no_answer("No answer within a minute.")),
    }
}

const NOT_HANDED_OVER: &str = "The keychain did not hand over the password of this source.";

fn broken() -> ConnectError {
    no_answer("Tandem itself has a fault here. Its log says where.")
}

pub(crate) fn no_answer(message: &str) -> ConnectError {
    ConnectError {
        cause: ConnectCause::Other,
        code: None,
        message: message.to_owned(),
    }
}
