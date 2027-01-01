use std::sync::Arc;

use tandem_connector_api::{
    AddressError, Capabilities, Connector, FoundSources, SourceDraft, SourceReport, StatementSpan,
};
use tandem_core::{
    ConnectCause, ConnectError, Effect, RunEnd, RunError, Secret, SourceConfig, SourceStore,
    TabText, Tally,
};
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::spawn_blocking;

use crate::answers::{self, Reply};
use crate::guard::{Broke, guard, guarded};
use crate::results::Rows;
use crate::{Answers, HumanResults, Ids, Pending};

/// What the runtime works with. `desktop` puts it together, and a test does with stand-ins.
pub struct Parts {
    /// For every [`SourceConfig::Postgres`].
    pub postgres: Arc<dyn Connector>,
    pub store: Arc<dyn SourceStore>,
    /// The same that the interface uses.
    pub ids: Ids,
}

/// Does everything that takes time, so that the interface never does. `app` holds it beside the workspace.
///
/// No method waits. Dropping it ends all runs and closes all connections, as [`Closer::close`] does.
pub struct Runtime {
    on: Handle,
    connectors: Connectors,
    work: mpsc::UnboundedSender<Work>,
    results: HumanResults,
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
        on.spawn(carry_out(waiting, reply, closer.clone()));
        let runtime = Self {
            on: on.clone(),
            connectors: Connectors {
                postgres: Kind::of(parts.postgres),
            },
            work,
            results: HumanResults::default(),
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
                Effect::StartRun { run, .. } => Some(self.results.expect(run.id)),
                Effect::DropResult { run } => {
                    self.results.forget(*run);
                    None
                }
                _ => None,
            };
            // Nobody listens only after the end of tokio, and then the program ends too.
            let _ = self.work.send(Work { effect, rows });
        }
    }

    /// The rows of all runs, for the human's eyes.
    pub fn results(&self) -> &HumanResults {
        &self.results
    }

    /// What the app shows or hides for this kind of source.
    pub fn capabilities(&self, of: &SourceConfig) -> Capabilities {
        self.connectors.of(of).capabilities
    }

    /// Every statement of a text, in its order. Pass them to [`statement_at`](crate::statement_at) with the cursor.
    ///
    /// Drop the last one before you ask for a newer text. A long text takes a while, and only one is read at a time.
    pub fn statements(&self, of: &SourceConfig, text: &TabText) -> Pending<Vec<StatementSpan>> {
        let (connector, text) = (self.connectors.of(of).connector.clone(), text.clone());
        let splitting = self.splitting.clone();
        Pending::start(&self.on, async move {
            let turn = splitting.acquire_owned().await;
            blocking(move || {
                let mut found = connector.language().split(&text.to_string());
                // Whoever cuts the text there would panic, and that is the interface.
                found.retain(|span| span.range.fits(&text) && span.reach.fits(&text));
                drop(turn);
                found
            })
            .await
            .unwrap_or_default()
        })
    }

    /// Reads a pasted address. The address can hold a password, and so can the draft, but no error does.
    pub fn read_address(&self, address: &str) -> Pending<Result<SourceDraft, AddressError>> {
        let (connector, address) = (
            self.connectors.postgres.connector.clone(),
            address.to_owned(),
        );
        Pending::start(&self.on, async move {
            blocking(move || connector.read_address(&address))
                .await
                .unwrap_or(Err(AddressError::NotUnderstood))
        })
    }

    /// Sources that files of other programs on this machine name.
    pub fn find_sources(&self) -> Pending<FoundSources> {
        let connector = self.connectors.postgres.connector.clone();
        Pending::start(&self.on, async move {
            guard(async { connector.find_sources().await })
                .await
                .unwrap_or_else(|Broke| FoundSources {
                    sources: Vec::new(),
                    ignored: Vec::new(),
                })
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
        Pending::start(&self.on, async move {
            guard(async { connector.test(&to, password.as_ref()).await })
                .await
                .unwrap_or_else(|Broke| Err(broken()))
        })
    }

    /// For whoever ends the program.
    pub fn closer(&self) -> Closer {
        self.closer.clone()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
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
        Pending::start(&self.on, async move {
            // The only error is that everyone who could close is gone.
            let _ = closed.wait_for(|closed| *closed).await;
        })
    }
}

/// An effect, and the place for the rows if it has some.
struct Work {
    effect: Effect,
    rows: Option<Arc<Rows>>,
}

/// One connector for each kind of source.
struct Connectors {
    postgres: Kind,
}

impl Connectors {
    fn of(&self, source: &SourceConfig) -> &Kind {
        match source {
            SourceConfig::Postgres(_) => &self.postgres,
        }
    }
}

struct Kind {
    connector: Arc<dyn Connector>,
    /// Asked for once, so that the interface thread never calls a connector.
    capabilities: Capabilities,
}

impl Kind {
    fn of(connector: Arc<dyn Connector>) -> Self {
        Self {
            capabilities: connector.capabilities(),
            connector,
        }
    }
}

/// For code of a connector that may keep its thread for a while.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Broke> {
    // The other error is the end of tokio.
    spawn_blocking(|| guarded(work)).await.unwrap_or(Err(Broke))
}

fn broken() -> ConnectError {
    ConnectError {
        cause: ConnectCause::Other,
        code: None,
        message: "Tandem itself has a fault here. Its log says where.".to_owned(),
    }
}

/// **Not built yet.** Every run fails, and nothing is saved.
async fn carry_out(mut waiting: mpsc::UnboundedReceiver<Work>, reply: Reply, closer: Closer) {
    let mut closing = closer.closing.subscribe();
    loop {
        let work = tokio::select! {
            work = waiting.recv() => work,
            _ = closing.wait_for(|closing| *closing) => None,
        };
        let Some(Work { effect, rows }) = work else {
            break;
        };
        drop(rows);
        if let Effect::StartRun { run, .. } = effect {
            reply
                .send(tandem_core::Command::RunFinished {
                    run: run.id,
                    end: RunEnd::Failed(RunError::Broken),
                    tally: Tally::default(),
                })
                .await;
        }
    }
    closer.closed.send_replace(true);
}
