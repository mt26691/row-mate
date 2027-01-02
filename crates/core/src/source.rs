use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ConnectError, GroupName, Hidden, RunId, Secret, SourceId};

/// One database, or later one Google Cloud project, as it is stored: without its password.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub id: SourceId,
    /// The label on screen. Hidden in logs, because people put the host in it.
    pub name: Hidden<String>,
    pub environment: Environment,
    pub config: SourceConfig,
    pub password: PasswordState,
    /// Only for finding it. Everything that has to be safe looks at `environment`.
    #[serde(default)]
    pub group: Option<GroupName>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Environment {
    Local,
    Development,
    Staging,
    Production,
}

/// Where a source is and how to reach it. One variant for each kind of connector.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceConfig {
    Postgres(PostgresConfig),
}

impl SourceConfig {
    /// Whether a password of the one is also a password of the other: the same role on the same host and port. A form can
    /// ask this before the change is sent, to say what will become of the password.
    pub fn is_same_login(&self, other: &Self) -> bool {
        let (Self::Postgres(one), Self::Postgres(other)) = (self, other);
        (&one.host, one.port, &one.role) == (&other.host, other.port, &other.role)
    }

    /// Whether both lead to the same tables, as far as an address can tell. Another role may see fewer of them.
    pub fn is_same_database(&self, other: &Self) -> bool {
        let (Self::Postgres(one), Self::Postgres(other)) = (self, other);
        (&one.host, one.port, &one.database) == (&other.host, other.port, &other.database)
    }
}

/// Empty text is a field that the human still has to fill in. `Debug` leaves out everything that names a server.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostgresConfig {
    /// A name, an address, or the folder of a local socket.
    pub host: String,
    pub port: u16,
    pub database: String,
    pub role: String,
    /// `None` keeps the `search_path` of the role.
    pub schema: Option<String>,
    pub tls: TlsMode,
    /// A certificate file to trust instead of the system's authorities.
    pub authority: Option<PathBuf>,
}

impl fmt::Debug for PostgresConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostgresConfig")
            .field("port", &self.port)
            .field("tls", &self.tls)
            .finish_non_exhaustive()
    }
}

/// How sure we have to be about the server. [`Self::at_first`] is where a new source starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TlsMode {
    Off,
    /// Encrypted, but to whom is not checked.
    Encrypt,
    /// The certificate must come from a trusted authority.
    VerifyAuthority,
    /// It must also be for this host.
    VerifyFull,
}

impl TlsMode {
    /// What a source gets while nobody has chosen. Off only where the connection does not leave this machine.
    pub fn at_first(host: &str) -> Self {
        let loopback = host
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback());
        if loopback || host.starts_with('/') || host.eq_ignore_ascii_case("localhost") {
            Self::Off
        } else {
            Self::VerifyFull
        }
    }
}

/// Where the password of a source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PasswordState {
    /// We hold none. The connector may still find one, such as in `.pgpass`.
    NotGiven,
    /// On its way to the keychain. Not stored yet, and the interface does not claim so. Whatever the keychain has now can
    /// be for another server, so a start does not look there.
    Saving,
    /// The keychain has confirmed it, for the host, port and role of this record.
    InKeychain,
    /// The keychain refused it. It works until the app ends, and is asked for again after that.
    OnlyThisSession,
    /// The same, because the human wanted it like that. Nothing is wrong, so nothing offers to store it.
    OnlyThisSessionByChoice,
}

/// How long a password that the human gives is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepPassword {
    InKeychain,
    /// In memory, until the app ends. One that the keychain has for this source goes, or the next start would use it.
    ThisSession,
}

/// What becomes of the password when a source is changed. The interface never learns a stored one, so it can only say
/// what to do with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasswordChange {
    /// The one that the source has stays, wherever it is. With another host, port or role this is the same as
    /// [`Self::Forget`]: it was for the old one, and must not be sent to another.
    Keep,
    /// From now on there is none.
    Forget,
    /// Goes to the keychain.
    New(Secret),
}

/// What Tandem has to ask the human before it can connect to a source. There is one for each source, however many wait
/// for it: their runs stay [`Queued`](crate::RunState::Queued), and go on or end together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasswordQuestion {
    pub why: PasswordNeed,
    /// The run that waits for the longest time. The question stands in its tab, and every other tab points there.
    /// `None` if it is the catalog that waits.
    pub run: Option<RunId>,
    /// An answer is being tried, and nobody can give another one until the server has replied.
    pub answered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasswordNeed {
    /// The server asks for one, and neither we nor the connector have any. The error can say why a file with passwords
    /// was not used.
    Missing(ConnectError),
    /// The server did not take the one we had, or the one that was just typed.
    Refused(ConnectError),
    /// The keychain has one and does not hand it over. Nothing was sent.
    NotHandedOver,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasswordAnswer {
    /// Kept only once the server has taken it, so that no wrong one is stored.
    Use {
        password: Secret,
        keep: KeepPassword,
    },
    AskKeychainAgain,
    /// For all that wait. Their statements are not sent, and they end as [`NoPassword`](crate::CancelReason::NoPassword).
    DoNotConnect,
}

/// Whether the connection of a tab is the one that its source describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Current,
    /// The config or the password of the source was changed since it was opened. The next run does not use it any more.
    /// Another name, environment or group changes nothing here.
    Outdated,
}

/// How far the removal of a source is. Until it is done, the source stays where it is and nothing runs on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// The keychain may be asking the human.
    UnderWay,
    /// The source is still there, and [`SourceChange::Removed`](crate::SourceChange::Removed) says what became of its
    /// password.
    Failed(StoreError),
}

/// What [`SourceStore::sources`] found, or some of it to be saved. Both lists are in the order of the ids, and that is
/// the order in which the sources were added.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredSources {
    pub readable: Vec<Source>,
    /// Said aloud, or the human looks for a source that seems to be lost.
    pub unreadable: Vec<UnreadableSource>,
}

impl From<Vec<Source>> for StoredSources {
    fn from(readable: Vec<Source>) -> Self {
        Self {
            readable,
            unreadable: Vec::new(),
        }
    }
}

/// A stored source that this version does not understand, such as one of a newer kind. It can be removed like any other,
/// and its group can change. The rest of it stays stored as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadableSource {
    pub id: SourceId,
    pub name: Hidden<String>,
    /// If that is understood.
    pub environment: Option<Environment>,
    /// Not for showing, because these sources stand apart. But what happens to a group happens to them too, or a newer
    /// Tandem would bring back a name that the human has given up.
    pub group: Option<GroupName>,
    pub why: Unreadable,
}

/// The first part that is not understood. Nothing is guessed in its place: a source with less TLS than it was stored
/// with would be dangerous.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    Environment,
    /// Its kind, or how to reach it.
    Config,
    PasswordState,
}

/// Where sources and passwords are kept. `store` implements it and `runtime` calls it, and neither knows the other.
///
/// Every call may block, so never call it on the UI thread.
pub trait SourceStore: Send + Sync {
    fn sources(&self) -> Result<StoredSources, StoreError>;
    /// Adds the source, or replaces the one with the same id.
    fn save_source(&self, source: &Source) -> Result<(), StoreError>;
    /// The same for several, all or none. Of those that this version cannot read, only the group is written.
    fn save_sources(&self, sources: &StoredSources) -> Result<(), StoreError>;
    /// Replaces the one that is there, whoever that was given for. The entry itself says for which login this one is,
    /// because the record of the source can be an older one at the next start.
    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError>;
    /// `None` if the keychain works and has none for this source, or only one that was given for another login than this
    /// one, see [`SourceConfig::is_same_login`].
    fn password(
        &self,
        source: SourceId,
        login: &SourceConfig,
    ) -> Result<Option<Secret>, StoreError>;
    /// Whoever it was given for. Fine if the keychain works and has none.
    fn remove_password(&self, source: SourceId) -> Result<(), StoreError>;
    /// Leaves the password alone. Remove that first: if only one of the two works, a source without its password can be
    /// seen and repaired, and a password without its source is never found again.
    fn remove_source(&self, source: SourceId) -> Result<(), StoreError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum StoreError {
    #[error("the keychain refused")]
    KeychainRefused,
    #[error("the data folder cannot be read")]
    NotReadable,
    #[error("the data folder cannot be written")]
    NotWritable,
    #[error("the disk is full")]
    DiskFull,
    /// Goes with the last thing that `store` cannot do yet.
    #[error("this version cannot do that yet")]
    NotBuilt,
}
