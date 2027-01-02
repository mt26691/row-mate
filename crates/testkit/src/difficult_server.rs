use std::fs::{File, TryLockError};
use std::marker::PhantomData;
use std::path::PathBuf;
use std::time::Duration;

use tandem_connector_api::{PostgresConfig, Secret, SourceConfig, TlsMode};
use tokio::net::TcpSocket;
use tokio::time::{Instant, sleep};
use tokio_postgres::Client;

use crate::servers::{
    Login, connect, describe, elsewhere, elsewhere_and_wait, folder, no_connection, not_running,
};

const NAME: &str = "The difficult server";

// These stand in scripts/dev-pg.sh too, which makes the server.
const VERSION: u16 = 18;
const PORT: u16 = 5520;
const SLOTS: usize = 5;
const ROLE: &str = "shop"; // The database has the same name.
const PASSWORD: &str = "only-for-tests";

/// PostgreSQL 18 that demands a password and TLS, has a certificate from an authority of its own for `localhost` only,
/// and has five connections for everybody.
///
/// Only one test at a time has it, in all processes together, because otherwise one would use up the connections of
/// another. So ask for it once, and give it back by dropping it.
///
/// ```no_run
/// # use tandem_connector_api::{ConnectCause, Connector};
/// # async fn example(connector: impl Connector) {
/// let server = tandem_testkit::DifficultServer::take().await;
/// let login = server.wrong_password();
/// let error = connector.test(&login.config, login.password.as_ref()).await.unwrap_err();
/// assert_eq!(error.cause, ConnectCause::WrongPassword);
/// # }
/// ```
pub struct DifficultServer {
    _turn: File,
    /// Bound, but not listening. So nobody else can open this port.
    closed: TcpSocket,
}

impl DifficultServer {
    /// Waits until no other test has it, and ends what sessions are left of that one.
    pub async fn take() -> Self {
        let turn = elsewhere(async {
            let turn = take_turn().await?;
            end_sessions().await?;
            Ok::<_, String>(turn)
        });
        let turn = turn.await.unwrap_or_else(|sentence| panic!("{sentence}"));
        let closed = TcpSocket::new_v4()
            .and_then(|socket| socket.bind(([127, 0, 0, 1], 0).into()).map(|()| socket))
            .expect("a free port on this machine");
        Self {
            _turn: turn,
            closed,
        }
    }

    /// The right one, with everything checked.
    pub fn login(&self) -> Login {
        Login {
            config: SourceConfig::Postgres(config()),
            password: Some(Secret::new(PASSWORD)),
        }
    }

    pub fn unknown_host(&self) -> Login {
        // No name under `invalid` exists, by RFC 6761.
        self.login_but(|config| config.host = "nowhere.invalid".into())
    }

    pub fn closed_port(&self) -> Login {
        let closed = self.closed.local_addr().expect("a bound socket");
        self.login_but(|config| config.port = closed.port())
    }

    /// The authority is not given, and no system knows it.
    pub fn untrusted_certificate(&self) -> Login {
        self.login_but(|config| config.authority = None)
    }

    /// The authority is right, but the certificate is for another name. Works with [`TlsMode::VerifyAuthority`].
    pub fn certificate_for_another_host(&self) -> Login {
        self.login_but(|config| config.host = "127.0.0.1".into())
    }

    pub fn wrong_password(&self) -> Login {
        Login {
            password: Some(Secret::new("wrong")),
            ..self.login()
        }
    }

    pub fn unknown_database(&self) -> Login {
        self.login_but(|config| config.database = "nowhere".into())
    }

    /// Uses up all connections until the result is dropped. Nobody may be connected at that time.
    pub async fn no_free_slot(&self) -> NoFreeSlot<'_> {
        let sessions = elsewhere(async {
            let mut sessions = Vec::new();
            while sessions.len() < SLOTS {
                sessions.push(inside(ROLE).await?);
            }
            Ok::<_, String>(sessions)
        });
        NoFreeSlot {
            sessions: sessions
                .await
                .unwrap_or_else(|sentence| panic!("{sentence}")),
            _server: PhantomData,
        }
    }

    fn login_but(&self, change: impl FnOnce(&mut PostgresConfig)) -> Login {
        let mut config = config();
        change(&mut config);
        Login {
            config: SourceConfig::Postgres(config),
            ..self.login()
        }
    }
}

/// From [`DifficultServer::no_free_slot`]. When it is gone, all connections are free again.
pub struct NoFreeSlot<'a> {
    sessions: Vec<Client>,
    _server: PhantomData<&'a DifficultServer>,
}

impl Drop for NoFreeSlot<'_> {
    fn drop(&mut self) {
        self.sessions.clear();
        // The server needs a moment until it has noticed.
        let end = elsewhere_and_wait(Duration::from_secs(30), end_sessions());
        if let Some(Err(sentence)) = end {
            eprintln!("{sentence}");
        }
    }
}

fn config() -> PostgresConfig {
    PostgresConfig {
        host: "localhost".into(),
        port: PORT,
        database: ROLE.into(),
        role: ROLE.into(),
        schema: None,
        tls: TlsMode::VerifyFull,
        authority: Some(authority()),
        instance: None,
    }
}

fn authority() -> PathBuf {
    folder().join("difficult/authority.crt")
}

/// The operating system gives the lock back when the file is closed, however the process died.
async fn take_turn() -> Result<File, String> {
    let file = File::open(authority())
        .map_err(|error| not_running(NAME, VERSION, PORT, &error.to_string()))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(error)) => return Err(format!("no lock: {error}")),
            Err(TryLockError::WouldBlock) if start.elapsed() > Duration::from_secs(120) => {
                return Err("Another test has had the difficult server for two minutes.".into());
            }
            Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(10)).await,
        }
    }
}

/// Uses the one connection that is kept for the superuser, so this works when all others are taken.
async fn end_sessions() -> Result<(), String> {
    let superuser = inside("postgres").await?;
    let others =
        "FROM pg_stat_activity WHERE backend_type = 'client backend' AND pid <> pg_backend_pid()";
    let start = Instant::now();
    loop {
        let sql = format!("SELECT count(pg_terminate_backend(pid)) {others}");
        let ended: i64 = superuser
            .query_one(&sql, &[])
            .await
            .map_err(|error| describe(&error))?
            .get(0);
        if ended == 0 {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(10) {
            return Err(format!(
                "{ended} sessions on the difficult server do not end."
            ));
        }
        sleep(Duration::from_millis(5)).await;
    }
}

/// Through the local socket, which needs neither password nor TLS.
async fn inside(role: &str) -> Result<Client, String> {
    let socket = folder().join("run");
    connect(&socket.to_string_lossy(), PORT, role, ROLE)
        .await
        .map_err(|error| no_connection(NAME, VERSION, PORT, &error))
}
