//! One session: a connection that is logged in, and the task that reads from it.

use std::convert::Infallible;
use std::future::poll_fn;
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    ConnectError, RowSink, RunError, RunLimits, RunSummary, Session, Statement, TlsReport,
};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_postgres::{Client, Connection};

use crate::connect::{Deadline, Line, Ready, Way};

/// How long a cancel may take. It opens a connection of its own, so it needs as many round trips as a login without
/// the password.
const CANCEL_LIMIT: Duration = Duration::from_secs(10);

/// How long the driver has to say goodbye. Without it, the server's log gets two lines about a broken connection for
/// every tab that is closed. This sends one message and waits for nothing, so an idle session needs next to no time.
const GOODBYE_LIMIT: Duration = Duration::from_millis(200);

/// Dropping it closes the connection.
pub(crate) struct PostgresSession {
    pub client: Client,
    /// What was agreed on when the session started.
    pub tls: Option<TlsReport>,
    way: Way,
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
    ) -> Self {
        let (wanted, unwanted) = oneshot::channel();
        Self {
            client,
            tls,
            way,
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

    async fn ask_to_cancel(&self) -> Result<(), ConnectError> {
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
    /// Not built yet, and nothing is sent. That is a fault of ours, and the only error that says so.
    async fn run(
        &self,
        _: &Statement,
        _: RunLimits,
        _: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        tracing::error!("this version cannot run statements");
        Err(RunError::Broken)
    }

    async fn cancel(&self) {
        if let Err(error) = self.ask_to_cancel().await {
            tracing::warn!(cause = ?error.cause, "the cancel did not reach the server");
        }
    }
}
