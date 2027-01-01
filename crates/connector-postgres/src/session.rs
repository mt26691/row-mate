//! One session: a connection that is logged in, and the task that reads from it.

use std::convert::Infallible;
use std::future::poll_fn;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    ConnectError, RowSink, RunError, RunLimits, RunSummary, Session, Statement, TlsReport,
};
use tokio::sync::{Mutex, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_postgres::{Client, Connection};

use crate::connect::{Deadline, Heard, Line, Ready, Way};
use crate::read::{self, PATIENCE};

/// How long a cancel may take. It opens a connection of its own, so it needs as many round trips as a login without
/// the password.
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
    /// How long a read waits at its limit.
    pub patience: Duration,
    way: Way,
    /// Held while a cancel is on its way.
    asking: Mutex<()>,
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
        Self {
            client,
            tls,
            heard,
            patience: PATIENCE,
            way,
            asking: Mutex::new(()),
            is_running: AtomicBool::new(false),
            cancelled: watch::Sender::new(false),
            wanted,
            driver: tokio::spawn(drive(connection, unwanted)),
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

    /// For a run. Until the answer is dropped, a cancel means this run.
    pub async fn turn(&self) -> Turn<'_> {
        // One for the run before may still be on its way, and would hit this one.
        drop(self.asking.lock().await);
        self.cancelled.send_replace(false);
        self.is_running.store(true, Ordering::Relaxed);
        Turn(self)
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

    /// Returns when it has arrived. Then it has hit what ran, or nothing.
    pub async fn ask_to_cancel(&self) -> Result<(), ConnectError> {
        let _asking = self.asking.lock().await;
        self.send_cancel().await
    }

    async fn send_cancel(&self) -> Result<(), ConnectError> {
        let by = Deadline::after(CANCEL_LIMIT);
        let mut line = self.way.again(by).await?;
        let asked = async {
            let sent = self
                .client
                .cancel_token()
                .cancel_query_raw(&mut line, Ready)
                .await;
            // The server closes after it has passed the request on. Whoever does not wait for that can hit the next
            // statement.
            if sent.is_ok() {
                line.closed().await;
            }
            Ok(())
        };
        by.keep("The server did not take the cancel", asked).await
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
async fn drive(mut connection: Connection<Line, Line>, unwanted: oneshot::Receiver<Infallible>) {
    // The connection is a future itself, but that one writes every notice of the server into the log, and a notice can
    // hold anything, such as a row.
    let messages = async {
        while let Some(Ok(_)) = poll_fn(|context| connection.poll_message(context)).await {}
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

    async fn cancel(&self) {
        let _asking = self.asking.lock().await;
        if !self.is_running.load(Ordering::Relaxed) {
            return;
        }
        self.cancelled.send_replace(true);
        if let Err(error) = self.send_cancel().await {
            tracing::warn!(cause = ?error.cause, "the cancel did not reach the server");
        }
    }
}
