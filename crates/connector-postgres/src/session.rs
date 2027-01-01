//! One session: a connection that is logged in, and the task that reads from it.

use std::convert::Infallible;
use std::future::poll_fn;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    CatalogScope, CatalogSink, RowSink, RunError, RunLimits, RunSummary, Session, Statement,
    TlsReport,
};
use tokio::sync::{Mutex, OwnedMutexGuard, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_postgres::{AsyncMessage, CancelToken, Client, Connection};

use crate::connect::{Deadline, Heard, Line, Ready, Way};
use crate::read::{self, PATIENCE};
use crate::tree::Notices;

const CANCEL_LIMIT: Duration = Duration::from_secs(10);

/// How long the driver has to say goodbye. Without it, the server's log gets two lines about a broken connection for
/// every tab that is closed. This sends one message and waits for nothing, so an idle session needs next to no time.
const GOODBYE_LIMIT: Duration = Duration::from_millis(200);

/// Dropping it closes the connection.
pub(crate) struct PostgresSession {
    /// Gives every type as `text`, see [`Heard`]. Ask with simple queries, which answer with text anyway.
    pub client: Client,
    /// What was agreed on when the session started.
    pub tls: Option<TlsReport>,
    pub heard: Arc<Heard>,
    pub notices: Arc<Notices>,
    /// How long a read waits at its limit.
    pub patience: Duration,
    /// How long a cancel may take. It opens a connection of its own, so it needs as many round trips as a login
    /// without the password.
    pub cancel_limit: Duration,
    asking: Arc<Asking>,
    /// Held while a cancel is on its way.
    on_its_way: Arc<Mutex<()>>,
    is_running: AtomicBool,
    /// Somebody cancelled what runs now.
    cancelled: watch::Sender<bool>,
    /// Dropping this tells the driver that nobody wants anything from the connection any more.
    wanted: oneshot::Sender<Infallible>,
    driver: JoinHandle<()>,
}

impl PostgresSession {
    pub fn start(
        client: Client,
        connection: Connection<Line, Line>,
        way: Way,
        tls: Option<TlsReport>,
        heard: Arc<Heard>,
    ) -> Self {
        let (wanted, unwanted) = oneshot::channel();
        let asking = Asking {
            way,
            token: client.cancel_token(),
            is_doubtful: AtomicBool::new(false),
        };
        let notices = Arc::<Notices>::default();
        let driver = tokio::spawn(drive(connection, notices.clone(), unwanted));
        Self {
            client,
            tls,
            heard,
            notices,
            patience: PATIENCE,
            cancel_limit: CANCEL_LIMIT,
            asking: Arc::new(asking),
            on_its_way: Arc::default(),
            is_running: AtomicBool::new(false),
            cancelled: watch::Sender::new(false),
            wanted,
            driver,
        }
    }

    /// Ends the session like dropping it, and waits until the connection is closed.
    pub async fn leave(self) {
        let Self {
            client,
            wanted,
            driver,
            ..
        } = self;
        drop((client, wanted));
        let _ = driver.await;
    }

    /// Closes the connection without waiting for anything. The only thing that stops a server while it sends, which
    /// neither a cancel nor its own limits do. Nobody can use the session after that.
    pub fn hang_up(&self) {
        self.driver.abort();
    }

    /// For a run. Until the answer is dropped, a cancel means this run.
    pub async fn turn(&self) -> Turn<'_> {
        // One for the run before may still be on its way, and would hit this one.
        drop(self.on_its_way.lock().await);
        self.cancelled.send_replace(false);
        self.is_running.store(true, Ordering::Relaxed);
        Turn(self)
    }

    /// Whether the run before left a state that we know: no transaction is open, and no cancel can still arrive.
    pub fn is_ready(&self) -> bool {
        self.heard.is_idle() && !self.asking.is_doubtful.load(Ordering::Relaxed)
    }

    pub fn was_cancelled(&self) -> bool {
        *self.cancelled.borrow()
    }

    /// Waits until somebody cancels what runs now.
    pub async fn cancelled(&self) {
        let mut cancelled = self.cancelled.subscribe();
        // Fails only if the sender is gone, and that one is here.
        let _ = cancelled.wait_for(|cancelled| *cancelled).await;
    }

    /// Asks the server to end what it does for this session. When this returns, the cancel has hit that, or nothing.
    pub async fn ask_to_cancel(&self) {
        self.ask(self.on_its_way.clone().lock_owned().await).await;
    }

    async fn ask(&self, on_its_way: OwnedMutexGuard<()>) {
        let (asking, limit) = (self.asking.clone(), self.cancel_limit);
        // Whoever wanted this can stop waiting when the run ends. The next run still has to wait, so a task of its own
        // finishes it.
        let asked = tokio::spawn(async move {
            asking.ask(limit).await;
            drop(on_its_way);
        });
        let _ = asked.await;
    }
}

/// How to end what the server does for a session.
struct Asking {
    way: Way,
    token: CancelToken,
    /// A cancel was sent, and nobody knows whether it has arrived.
    is_doubtful: AtomicBool,
}

impl Asking {
    async fn ask(&self, limit: Duration) {
        let by = Deadline::after(limit);
        let mut line = match self.way.again(by).await {
            Ok(line) => line,
            Err(error) => {
                tracing::warn!(cause = ?error.cause, "no connection for a cancel");
                return;
            }
        };
        let asked = async {
            let sent = self.token.cancel_query_raw(&mut line, Ready).await;
            // The server closes after it has passed the request on. Whoever does not wait for that can hit the next
            // statement.
            if sent.is_ok() {
                line.closed().await;
            }
            Ok(())
        };
        let asked = by.keep("The server did not take the cancel", asked).await;
        if asked.is_err() {
            tracing::warn!("nobody knows whether a cancel has arrived");
            self.is_doubtful.store(true, Ordering::Relaxed);
        }
    }
}

/// The time in which a session works for one run.
pub(crate) struct Turn<'a>(&'a PostgresSession);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.is_running.store(false, Ordering::Relaxed);
    }
}

/// Sends and receives for the session, until the connection ends or nobody wants it any more.
async fn drive(
    mut connection: Connection<Line, Line>,
    notices: Arc<Notices>,
    unwanted: oneshot::Receiver<Infallible>,
) {
    // The connection is a future itself, but that one writes every notice of the server into the log, and a notice can
    // hold anything, such as a row.
    let messages = async {
        while let Some(Ok(message)) = poll_fn(|context| connection.poll_message(context)).await {
            if let AsyncMessage::Notice(notice) = message {
                notices.hear(&notice);
            }
        }
    };
    tokio::pin!(messages);
    tokio::select! {
        () = &mut messages => {}
        // Without a limit it would first read every row that is still on its way.
        _ = unwanted => {
            let _ = timeout(GOODBYE_LIMIT, messages).await;
        }
    }
}

#[async_trait]
impl Session for PostgresSession {
    async fn run(
        &self,
        statement: &Statement,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        read::run(self, statement, limits, rows).await
    }

    async fn catalog(
        &self,
        _scope: &CatalogScope,
        _found: &mut dyn CatalogSink,
    ) -> Result<(), RunError> {
        tracing::error!("reading the catalog of PostgreSQL is not built");
        Err(RunError::Broken)
    }

    async fn cancel(&self) {
        let on_its_way = self.on_its_way.clone().lock_owned().await;
        if self.is_running.load(Ordering::Relaxed) {
            self.cancelled.send_replace(true);
            self.ask(on_its_way).await;
        }
    }
}
