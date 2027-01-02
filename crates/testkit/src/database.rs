use std::env::{VarError, var};
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tandem_connector_api::{PostgresConfig, SourceConfig, TlsMode};
use tokio::sync::OnceCell;
use tokio::time::timeout;
use tokio_postgres::{Client, Error, SimpleQueryMessage};

use crate::servers::{Login, connect, describe, elsewhere, elsewhere_and_wait, no_connection};

const ALL: RangeInclusive<u16> = 15..=19;
const SETTING: &str = "TANDEM_PG";
const HOST: &str = "127.0.0.1";

/// The PostgreSQL versions to test on: 15 to 19, unless `TANDEM_PG` names others, such as `TANDEM_PG=18` or `15,19`.
pub fn versions() -> Vec<u16> {
    let setting = match var(SETTING) {
        Ok(setting) => Some(setting),
        Err(VarError::NotPresent) => None,
        Err(error @ VarError::NotUnicode(_)) => panic!("{SETTING}: {error}"),
    };
    chosen(setting.as_deref()).unwrap_or_else(|sentence| panic!("{sentence}"))
}

fn chosen(setting: Option<&str>) -> Result<Vec<u16>, String> {
    let Some(setting) = setting else {
        return Ok(ALL.collect());
    };
    let version = |text: &str| {
        let number = text.trim().parse().ok();
        number.filter(|version| ALL.contains(version))
    };
    // Empty is an error too. Otherwise a test on no version at all would pass.
    setting
        .split(',')
        .map(version)
        .collect::<Option<_>>()
        .ok_or_else(|| {
            format!("{SETTING} is `{setting}`, but must name versions from 15 to 19, such as `18` or `15,19`.")
        })
}

/// Runs a test on every one of [`versions`], each time in a new database. If it fails, the output names the version.
///
/// ```no_run
/// # use tandem_testkit::on_each_version;
/// # async fn example() {
/// on_each_version(async |db| {
///     db.execute("CREATE TABLE orders (id int)").await;
///     assert_eq!(db.value("SELECT count(*) FROM orders").await, "0");
/// })
/// .await;
/// # }
/// ```
pub async fn on_each_version(test: impl AsyncFn(Database)) {
    for version in versions() {
        test(Database::on(version).await).await;
    }
}

/// A database that only this test has. It is dropped with this value, also when the test panics and while sessions are
/// still connected to it. If the whole process is killed, the next one that makes a database on that server drops it.
///
/// It can stay a little longer than the test. A server drops no database while any of its sessions, of whatever test,
/// waits for somebody to read its rows, as a read does that is paused at its limit.
///
/// Do not stop tokio's clock in a test of a real server: it jumps ahead while the server is still at work.
pub struct Database {
    version: u16,
    name: String,
}

impl Database {
    /// On this version, whatever [`versions`] says. For a test of something that not every version has.
    pub async fn on(version: u16) -> Self {
        assert!(
            ALL.contains(&version),
            "there is no test server with PostgreSQL {version}, only 15 to 19"
        );
        // From here on `Drop` cleans up, whatever happens.
        let name = or_panic(elsewhere(reserve(version)).await);
        let database = Self { version, name };
        or_panic(elsewhere(create(version, database.name.clone())).await);
        database
    }

    pub fn version(&self) -> u16 {
        self.version
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// As the superuser.
    pub fn login(&self) -> Login {
        self.login_as("postgres")
    }

    pub fn login_as(&self, role: &str) -> Login {
        Login {
            config: SourceConfig::Postgres(PostgresConfig {
                host: HOST.into(),
                port: port(self.version),
                database: self.name.clone(),
                role: role.into(),
                schema: None,
                tls: TlsMode::Off,
                authority: None,
                instance: None,
            }),
            password: None,
        }
    }

    /// Makes an ordinary role that can log in, and returns its full name. Roles belong to the whole server, so this one
    /// starts with the name of the database, and is dropped after it.
    pub async fn role(&self, name: &str) -> String {
        let role = format!("{}_{name}", self.name);
        assert!(
            role.len() <= 63
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "`{name}` is not up to 18 lower-case letters, digits and underscores"
        );
        self.execute(&format!("CREATE ROLE {role} LOGIN")).await;
        role
    }

    /// Runs statements as the superuser. Each call has a session of its own, called `tandem-testkit` in
    /// `pg_stat_activity`.
    pub async fn execute(&self, sql: &str) {
        self.ask(sql).await;
    }

    /// The only value of the only row, as the server writes it.
    pub async fn value(&self, sql: &str) -> String {
        let rows = self.ask(sql).await;
        match &rows[..] {
            [row] if row.len() == 1 => match &row[0] {
                Some(value) => value.clone(),
                None => panic!("expected a value and got NULL: {sql}"),
            },
            _ => panic!("expected one row with one column: {sql}"),
        }
    }

    async fn ask(&self, sql: &str) -> Vec<Vec<Option<String>>> {
        let (version, name, text) = (self.version, self.name.clone(), sql.to_owned());
        let answer = elsewhere(async move {
            let client = connect(HOST, port(version), "postgres", &name).await?;
            ask(&client, &text).await
        });
        answer.await.unwrap_or_else(|error| {
            panic!(
                "PostgreSQL {} says: {}\n{sql}",
                self.version,
                describe(&error)
            )
        })
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        let end = elsewhere_and_wait(PATIENCE, remove(self.version, self.name.clone()));
        if thread::panicking() {
            eprintln!("This test failed on PostgreSQL {}.", self.version);
        }
        if let Some(Err(sentence)) = end {
            if thread::panicking() {
                eprintln!("{sentence}");
            } else {
                panic!("{sentence}");
            }
        }
    }
}

fn or_panic<T>(result: Result<T, String>) -> T {
    result.unwrap_or_else(|sentence| panic!("{sentence}"))
}

fn port(version: u16) -> u16 {
    5500 + version
}

async fn ask(client: &Client, sql: &str) -> Result<Vec<Vec<Option<String>>>, Error> {
    let messages = client.simple_query(sql).await?;
    Ok(messages
        .iter()
        .filter_map(|message| match message {
            SimpleQueryMessage::Row(row) => Some(
                (0..row.len())
                    .map(|at| row.get(at).map(str::to_owned))
                    .collect(),
            ),
            _ => None,
        })
        .collect())
}

// How databases are told apart from those of other running tests, also in other processes: as long as its process
// lives, a name is locked on the server, by a session that the process keeps open in the database `postgres`. The server
// itself gives the lock back when that session ends, however the process died.

const PREFIX: &str = "tandem_test_";
/// The prefix and a UUID without its dashes. Roles have more behind it.
const NAME_LENGTH: usize = PREFIX.len() + 32;

/// How long a test waits for a drop. Usually it takes some 50 ms, but it can be held up by others, see [`Database`]. Then
/// it goes on beside the next tests. What is not done when the process ends is left to the next one.
const PATIENCE: Duration = Duration::from_secs(2);

/// What a process keeps open on one server. Two sessions for all its tests, because there are only 100 for everybody.
struct Sessions {
    /// Holds the locks, and does what is quick.
    names: Client,
    /// Drops one after the other.
    drops: Arc<Client>,
}

static SESSIONS: [OnceCell<Sessions>; 5] = [const { OnceCell::const_new() }; 5];

async fn sessions(version: u16) -> Result<&'static Sessions, String> {
    let open = || async {
        let client = connect(HOST, port(version), "postgres", "postgres").await;
        client.map_err(|error| sentence(version, &error))
    };
    let sessions = SESSIONS[usize::from(version - ALL.start())]
        .get_or_try_init(|| async {
            let (names, drops) = (open().await?, Arc::new(open().await?));
            let _ = timeout(PATIENCE, tokio::spawn(remove_old(version, drops.clone()))).await;
            Ok::<_, String>(Sessions { names, drops })
        })
        .await?;
    if sessions.names.is_closed() || sessions.drops.is_closed() {
        return Err(format!(
            "PostgreSQL {version} ended a session of the tests. Was it restarted while they ran?"
        ));
    }
    Ok(sessions)
}

fn sentence(version: u16, error: &Error) -> String {
    no_connection(
        &format!("PostgreSQL {version}"),
        version,
        port(version),
        error,
    )
}

/// A new name, already locked.
async fn reserve(version: u16) -> Result<String, String> {
    let client = &sessions(version).await?.names;
    let locked = async {
        let sql = format!("SELECT '{PREFIX}' || replace(gen_random_uuid()::text, '-', '')");
        let name = names(client, &sql).await?.remove(0);
        ask(client, &format!("SELECT pg_advisory_lock({})", key(&name))).await?;
        Ok(name)
    };
    locked.await.map_err(|error: Error| describe(&error))
}

async fn create(version: u16, name: String) -> Result<(), String> {
    // Not from `template1`, because nobody can make one while somebody else is connected to that.
    let sql = format!("CREATE DATABASE {name} TEMPLATE template0");
    let made = ask(&sessions(version).await?.names, &sql).await;
    made.map(drop).map_err(|error| {
        format!(
            "PostgreSQL {version} made no database: {}",
            describe(&error)
        )
    })
}

async fn remove(version: u16, name: String) -> Result<(), String> {
    let sessions = sessions(version).await?;
    let removed = async {
        end_sessions(&sessions.names, &name).await?;
        remove_with(&sessions.drops, &name).await?;
        let unlock = format!("SELECT pg_advisory_unlock({})", key(&name));
        ask(&sessions.names, &unlock).await
    };
    removed.await.map(drop).map_err(|error| {
        let why = describe(&error);
        format!("PostgreSQL {version} still has the database {name}: {why}")
    })
}

/// Has to come before any drop, also of another database: one of these sessions could be what holds up that drop, and
/// then both would wait for ever.
async fn end_sessions(client: &Client, name: &str) -> Result<(), Error> {
    let sql =
        format!("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{name}'");
    ask(client, &sql).await.map(drop)
}

/// Drops the database and the roles that start with its name.
async fn remove_with(client: &Client, name: &str) -> Result<(), Error> {
    let sql = format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)");
    ask(client, &sql).await?;
    let roles = format!("SELECT rolname FROM pg_roles WHERE starts_with(rolname, '{name}_')");
    for role in names(client, &roles).await? {
        ask(client, &format!("DROP ROLE {role}")).await?;
    }
    Ok(())
}

/// What killed processes left behind. A failure is not the fault of this one, and the next process tries again.
async fn remove_old(version: u16, client: Arc<Client>) {
    let all = format!(
        "SELECT DISTINCT left(name, {NAME_LENGTH}) FROM
           (SELECT datname::text AS name FROM pg_database UNION ALL SELECT rolname::text FROM pg_roles) AS names
         WHERE name ~ '^{PREFIX}[0-9a-f]{{32}}(_|$)'"
    );
    let removed = async {
        let mut old = Vec::new();
        for name in names(&client, &all).await? {
            // Kept until this session ends, because no name comes twice.
            let lock = format!("SELECT pg_try_advisory_lock({})", key(&name));
            if names(&client, &lock).await? == ["t"] {
                end_sessions(&client, &name).await?;
                old.push(name);
            }
        }
        for name in old {
            remove_with(&client, &name).await?;
        }
        Ok(())
    };
    if let Err(error) = removed.await {
        let error: Error = error;
        eprintln!(
            "Old test databases stay on PostgreSQL {version}: {}",
            describe(&error)
        );
    }
}

/// For a query with one column that is never NULL.
async fn names(client: &Client, sql: &str) -> Result<Vec<String>, Error> {
    Ok(ask(client, sql)
        .await?
        .into_iter()
        .flatten()
        .flatten()
        .collect())
}

fn key(name: &str) -> String {
    format!("hashtextextended('{name}', 0)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_setting_chooses_the_versions() {
        assert_eq!(chosen(None).unwrap(), [15, 16, 17, 18, 19]);
        assert_eq!(chosen(Some("18")).unwrap(), [18]);
        assert_eq!(chosen(Some("15, 19")).unwrap(), [15, 19]);
        for wrong in ["", " ", "14", "20", "all", "15,", "15-19"] {
            let sentence = chosen(Some(wrong)).unwrap_err();
            assert!(sentence.contains("TANDEM_PG"), "{sentence}");
        }
    }

    #[tokio::test]
    async fn a_server_that_is_not_running_names_the_script() {
        // Nobody listens on port 1.
        let error = connect(HOST, 1, "postgres", "postgres")
            .await
            .err()
            .unwrap();
        let sentence = sentence(16, &error);
        assert!(
            sentence.starts_with(
                "PostgreSQL 16 does not answer on 127.0.0.1:5516. Start it with `scripts/dev-"
            ),
            "{sentence}"
        );
        assert!(sentence.contains("Connection refused"), "{sentence}");
    }
}
