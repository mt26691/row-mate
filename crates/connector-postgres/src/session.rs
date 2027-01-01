//! One session: a connection that is logged in, and the task that reads from it.

use std::future::poll_fn;
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    ConnectError, RowSink, RunError, RunLimits, RunSummary, Session, Statement, TlsReport,
};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_postgres::{Client, Connection};

use crate::connect::{Deadline, Line, Ready, Way};

/// How long a cancel may take. It opens a connection of its own, so it needs as many round trips as a login without
/// the password.
const CANCEL_LIMIT: Duration = Duration::from_secs(10);

/// How long a test waits until the server was told goodbye.
const GOODBYE_LIMIT: Duration = Duration::from_secs(1);

pub(crate) struct PostgresSession {
    pub client: Client,
    /// What was agreed on when the session started.
    pub tls: Option<TlsReport>,
    way: Way,
    driver: Driver,
}

impl PostgresSession {
    pub fn start(
        client: Client,
        connection: Connection<Line, Line>,
        way: Way,
        tls: Option<TlsReport>,
    ) -> Self {
        Self {
            client,
            tls,
            way,
            driver: Driver(tokio::spawn(drive(connection))),
        }
    }

    /// Ends the session in the way the server expects it. Dropping it is enough, and for a session that runs something
    /// the only way that does not wait.
    pub async fn leave(self) {
        let Self {
            client, mut driver, ..
        } = self;
        drop(client);
        let _ = timeout(GOODBYE_LIMIT, &mut driver.0).await;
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

/// Sends and receives for the session. Dropping it closes the connection at once.
///
/// Dropping the client alone is not enough: then the driver would first read every row that is still on its way.
struct Driver(JoinHandle<()>);

impl Drop for Driver {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The connection is a future itself, but that one writes every notice of the server into the log, and a notice can
/// hold anything, such as a row.
async fn drive(mut connection: Connection<Line, Line>) {
    while let Some(Ok(_)) = poll_fn(|context| connection.poll_message(context)).await {}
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
        tracing::error!("this version can not run statements");
        Err(RunError::Broken)
    }

    async fn cancel(&self) {
        if let Err(error) = self.ask_to_cancel().await {
            tracing::warn!(cause = ?error.cause, "the cancel did not reach the server");
        }
    }
}
