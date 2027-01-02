use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ConnectError, GroupName, Hidden, InstanceLink, RunId, Secret, SourceId, Way};

/// One database, or one project of BigQuery, as it is stored: without its password.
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
    BigQuery(BigQueryConfig),
}

/// What a password belongs to, and all that its entry in the keychain says about that.
///
/// Also for a source that knows its instance. The entry never names the instance: our own file can be an older copy, and
/// the address in it can belong to somebody else by now. So when [`Command::FollowInstances`](crate::Command) has changed
/// the address, the entry still has the old one until somebody stores the password for the new one. Until then nobody
/// gets it, and the human is asked once.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PasswordLogin<'a> {
    pub host: &'a str,
    pub port: u16,
    pub role: &'a str,
}

impl SourceConfig {
    /// `None` if nothing of this kind has a password: for BigQuery, gcloud has the login of the person.
    pub fn password_login(&self) -> Option<PasswordLogin<'_>> {
        match self {
            Self::Postgres(to) => Some(PasswordLogin {
                host: &to.host,
                port: to.port,
                role: &to.role,
            }),
            Self::BigQuery(_) => None,
        }
    }

    /// Whether a password of the one is also a password of the other: the same role on the [same
    /// server](PostgresConfig::is_same_server). For BigQuery, which has no password, whether both use the same account.
    ///
    /// A form can ask this before the change is sent, to say what will become of the password. It has to ask about what
    /// [`Self::typed_over`] makes of its fields.
    pub fn is_same_login(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Postgres(one), Self::Postgres(other)) => {
                one.role == other.role && one.is_same_server(other)
            }
            (Self::BigQuery(one), Self::BigQuery(other)) => one.account == other.account,
            (Self::Postgres(_), Self::BigQuery(_)) | (Self::BigQuery(_), Self::Postgres(_)) => {
                false
            }
        }
    }

    /// Whether both lead to the same tables, as far as an address can tell. Another role may see fewer of them.
    pub fn is_same_database(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Postgres(one), Self::Postgres(other)) => {
                one.database == other.database && one.is_same_server(other)
            }
            (Self::BigQuery(one), Self::BigQuery(other)) => {
                (&one.project, &one.shown) == (&other.project, &other.shown)
            }
            (Self::Postgres(_), Self::BigQuery(_)) | (Self::BigQuery(_), Self::Postgres(_)) => {
                false
            }
        }
    }

    /// Whether what was opened or read with the one still holds for the other. Not for a password, which wants less, and
    /// not for [`Self::is_same_database`], which wants less too.
    pub fn is_same_place(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Postgres(one), Self::Postgres(other)) => one == other,
            (Self::BigQuery(one), Self::BigQuery(other)) => {
                // Taken apart, so that a new field does not compile before somebody has decided about it.
                let BigQueryConfig {
                    account,
                    project,
                    shown,
                    dataset,
                    // Another price leads nowhere else, and reading all datasets again would take a while.
                    limits: _,
                } = one;
                (account, project, shown, dataset)
                    == (&other.account, &other.project, &other.shown, &other.dataset)
            }
            (Self::Postgres(_), Self::BigQuery(_)) | (Self::BigQuery(_), Self::Postgres(_)) => {
                false
            }
        }
    }

    /// Whether agents may ever get something of it. Only where the server says itself what a statement reads can Tandem
    /// tell which values are masked. BigQuery does not.
    pub fn admits_agents(&self) -> bool {
        match self {
            Self::Postgres(_) => true,
            Self::BigQuery(_) => false,
        }
    }

    /// What this becomes when a human saves `typed` in its form, see [`PostgresConfig::typed_over`]. Whoever tests a
    /// change before it is saved has to test this one.
    pub fn typed_over(&self, typed: Self) -> Self {
        match (self, typed) {
            (Self::Postgres(before), Self::Postgres(typed)) => {
                Self::Postgres(before.typed_over(typed))
            }
            // Nobody can save that, and there was no address that Google could have named.
            (Self::BigQuery(_), Self::Postgres(typed)) => Self::Postgres(PostgresConfig {
                instance: None,
                ..typed
            }),
            (Self::Postgres(_) | Self::BigQuery(_), Self::BigQuery(typed)) => Self::BigQuery(typed),
        }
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
    /// The one of Google's instances that this is, if Google's list has led here. Not written if there is none, so that
    /// every other source is stored as it always was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<Box<InstanceLink>>,
}

impl fmt::Debug for PostgresConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostgresConfig")
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

impl PostgresConfig {
    /// The same address, or the same instance at two addresses that Google has named. Nothing that a human has typed is
    /// believed to be that instance, also if it once was.
    pub fn is_same_server(&self, other: &Self) -> bool {
        let links = self.named_by_google().zip(other.named_by_google());
        (&self.host, self.port) == (&other.host, other.port)
            || links
                .is_some_and(|(one, other)| one.is_same_instance(&other.name, other.id.as_ref()))
    }

    /// The instance, if Google has named the address of this source for it.
    fn named_by_google(&self) -> Option<&InstanceLink> {
        self.instance.as_deref().filter(|link| match link.way {
            Way::Private | Way::Public => true,
            Way::ByHand => false,
        })
    }

    /// With the address that Google names now. `None` if it is not for the instance of this source, if nobody can tell
    /// that, or if it was not Google who named it.
    pub(crate) fn followed(&self, to: &InstanceAddress) -> Option<Self> {
        let link = self.instance.as_ref()?;
        let now = Self {
            host: String::clone(&to.host),
            port: to.port,
            instance: Some(to.instance.clone().into()),
            ..self.clone()
        };
        let found = now.named_by_google()?;
        link.is_same_instance(&found.name, found.id.as_ref())
            .then_some(now)
    }

    /// What this becomes when a human saves `typed` over it. What `typed` says about an instance counts for nothing:
    /// another host or port was typed by hand, and only [`Command::FollowInstances`](crate::Command) brings one that
    /// Google has named.
    ///
    /// The source still belongs to its instance, and the certificate of that is still its proof.
    pub fn typed_over(&self, typed: Self) -> Self {
        let is_same_address = (&self.host, self.port) == (&typed.host, typed.port);
        let mut instance = self.instance.clone();
        if let Some(link) = &mut instance
            && !is_same_address
        {
            link.way = Way::ByHand;
        }
        Self { instance, ..typed }
    }
}

/// One project that pays for what is asked, and what is shown of BigQuery. `Debug` leaves out everything that names
/// somebody.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BigQueryConfig {
    /// One of those that gcloud knows, whichever is its current one.
    pub account: String,
    /// It pays, and its data is shown.
    pub project: String,
    /// More projects whose data is shown.
    pub shown: Vec<String>,
    /// Where BigQuery looks for a name without a dataset.
    pub dataset: Option<String>,
    pub limits: CostLimits,
}

impl fmt::Debug for BigQueryConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BigQueryConfig")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// What a run may read, in bytes. A file can say anything here, also 0 and a second number below the first one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostLimits {
    /// More than this asks the human first. Also the most that BigQuery is told to read without a question.
    pub ask_above: u64,
    /// More than this is not sent at all.
    pub refuse_above: u64,
    /// What the human has typed for one TiB, in cents of a dollar. Without it no money appears anywhere.
    pub cents_per_tib: Option<u32>,
}

/// Where Google says that an instance is now, for a source that belongs to it. Everything else of the source stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceAddress {
    pub source: SourceId,
    pub host: Hidden<String>,
    pub port: u16,
    /// As Google's list has it now, with the certificate. Its way is never [`Way::ByHand`].
    pub instance: InstanceLink,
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
    /// The keychain has confirmed it. Its entry says for [whom](PasswordLogin), and that is not always this record: see
    /// there.
    InKeychain,
    /// The keychain refused it. It works until the app ends, and is asked for again after that.
    OnlyThisSession,
    /// The same, because the human wanted it like that. Nothing is wrong, so nothing offers to store it.
    OnlyThisSessionByChoice,
    /// This kind of source has no password. Nobody asks the keychain or the human, and no other state is ever that of
    /// such a source.
    NotNeeded,
}

impl PasswordState {
    /// Whether the source has one, wherever it is.
    pub fn is_there(self) -> bool {
        match self {
            Self::NotGiven | Self::NotNeeded => false,
            Self::Saving
            | Self::InKeychain
            | Self::OnlyThisSession
            | Self::OnlyThisSessionByChoice => true,
        }
    }

    /// For a source that is new, or whose password is gone.
    pub(crate) fn without(config: &SourceConfig) -> Self {
        match config.password_login() {
            Some(_) => Self::NotGiven,
            None => Self::NotNeeded,
        }
    }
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
    /// Replaces the one that is there, whoever that was given for. The entry itself says for which
    /// [login](PasswordLogin) this one is, because the record of the source can be an older one at the next start. An
    /// error for a source that has no login.
    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError>;
    /// `None` if the keychain works and has none for this source, or only one whose entry names another
    /// [login](PasswordLogin) than this one. Less than [`SourceConfig::is_same_login`]: the same instance at another
    /// address is another login here.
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
