use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Hidden, Secret, SourceId};

/// One database, or later one Google Cloud project, as it is stored: without its password.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub id: SourceId,
    /// The label on screen. Hidden in logs, because people put the host in it.
    pub name: Hidden<String>,
    pub environment: Environment,
    pub config: SourceConfig,
    pub password: PasswordState,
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
    /// On its way to the keychain. Not stored yet, and the interface does not claim so.
    Saving,
    InKeychain,
    /// The keychain refused it. It works until the app ends, and is asked for again after that.
    OnlyThisSession,
}

/// Where sources and passwords are kept. `store` implements it and `runtime` calls it, and neither knows the other.
///
/// Every call may block, so never call it on the UI thread.
pub trait SourceStore: Send + Sync {
    fn sources(&self) -> Result<Vec<Source>, StoreError>;
    /// Adds the source, or replaces the one with the same id.
    fn save_source(&self, source: &Source) -> Result<(), StoreError>;
    fn save_password(&self, source: SourceId, password: &Secret) -> Result<(), StoreError>;
    /// `None` if the keychain works and has none for this source.
    fn password(&self, source: SourceId) -> Result<Option<Secret>, StoreError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum StoreError {
    #[error("the keychain refused")]
    KeychainRefused,
    #[error("the data folder cannot be read")]
    NotReadable,
    #[error("the data folder cannot be written")]
    NotWritable,
}
