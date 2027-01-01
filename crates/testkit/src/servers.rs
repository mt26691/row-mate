//! What [`crate::Database`] and [`crate::DifficultServer`] share.

use std::error::Error as _;
use std::future::Future;
use std::panic::resume_unwind;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use tandem_connector_api::{Secret, SourceConfig};
use tokio::runtime::{Builder, Runtime};
use tokio::time::{Instant, sleep};
use tokio_postgres::error::SqlState;
use tokio_postgres::{Client, Config, Error, NoTls};

/// What a connector needs to connect.
#[derive(Clone, Debug)]
pub struct Login {
    pub config: SourceConfig,
    pub password: Option<Secret>,
}

/// Work with servers happens on a thread of its own. So it works in every test, also with a stopped clock, without
/// tokio, and in `Drop`, and a test that blocks its own runtime cannot block the cleaning up.
static THREAD: LazyLock<Runtime> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("testkit-servers")
        .enable_all()
        .build()
        .expect("the thread for test servers must start")
});

pub(crate) async fn elsewhere<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
) -> T {
    match THREAD.spawn(work).await {
        Ok(result) => result,
        Err(error) => resume_unwind(error.into_panic()),
    }
}

/// For `Drop`. Blocks until `work` is done, but not longer than this. `None` if it is still going on then. Never call it
/// from `work` itself.
pub(crate) fn elsewhere_and_wait<T: Send + 'static>(
    patience: Duration,
    work: impl Future<Output = T> + Send + 'static,
) -> Option<T> {
    let (send, receive) = mpsc::channel();
    THREAD.spawn(async move { send.send(work.await) });
    match receive.recv_timeout(patience) {
        Ok(result) => Some(result),
        Err(RecvTimeoutError::Timeout) => None,
        Err(RecvTimeoutError::Disconnected) => panic!("work on test servers must not panic"),
    }
}

/// Where `scripts/dev-env.sh` puts the servers.
pub(crate) fn folder() -> PathBuf {
    std::env::var_os("TANDEM_DEV").map_or_else(|| "/opt/tandem-dev".into(), PathBuf::from)
}

/// `host` can also be the folder of a local socket. Waits for a free slot, because many tests use these servers, and
/// because a server frees a slot only some time after its session has ended.
pub(crate) async fn connect(
    host: &str,
    port: u16,
    role: &str,
    database: &str,
) -> Result<Client, Error> {
    let mut config = Config::new();
    config.host(host).port(port).user(role).dbname(database);
    config.application_name("tandem-testkit");
    let start = Instant::now();
    loop {
        match config.connect(NoTls).await {
            Ok((client, connection)) => {
                // Ends with the client. An error of it also reaches whoever uses the client.
                tokio::spawn(connection);
                return Ok(client);
            }
            Err(error)
                if error.code() == Some(&SqlState::TOO_MANY_CONNECTIONS)
                    && start.elapsed() < Duration::from_secs(30) =>
            {
                sleep(Duration::from_millis(10)).await;
            }
            Err(error) => return Err(error),
        }
    }
}

/// In full, because these servers hold nothing but test data.
pub(crate) fn describe(error: &Error) -> String {
    match (error.as_db_error(), error.source()) {
        (Some(answer), _) => format!("{} ({})", answer.message(), answer.code().code()),
        (None, Some(source)) => format!("{error}: {source}"),
        (None, None) => error.to_string(),
    }
}

/// The one sentence for a server that a test cannot use.
pub(crate) fn no_connection(server: &str, version: u16, port: u16, error: &Error) -> String {
    if error.as_db_error().is_some() {
        return format!("{server} refuses the tests: {}", describe(error));
    }
    not_running(server, version, port, &describe(error))
}

pub(crate) fn not_running(server: &str, version: u16, port: u16, why: &str) -> String {
    let program = folder().join(format!("pg/envs/pg{version}/bin/postgres"));
    let script = if program.exists() {
        "scripts/dev-pg.sh up"
    } else {
        "scripts/dev-env.sh pg"
    };
    format!("{server} does not answer on 127.0.0.1:{port}. Start it with `{script}`. ({why})")
}
