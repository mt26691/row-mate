use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use thiserror::Error;

use crate::{
    CatalogScope, CatalogSink, ConnectError, Extent, Hidden, Language, RowSink, RunError,
    RunLimits, Secret, SourceConfig,
};

/// One kind of server. There is one of these in the app, for all its sources.
#[async_trait]
pub trait Connector: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    /// Shared, so that a long text can be read away from the UI thread.
    fn language(&self) -> Arc<dyn Language>;

    /// Reads a pasted URL. This can read the disk too, if the address names a file, so never call it on the UI thread.
    fn read_address(&self, address: &str) -> Result<SourceDraft, AddressError>;

    /// What files of other programs on this machine name. Reads the disk.
    async fn find_sources(&self) -> FoundSources;

    /// Connects, looks around and leaves.
    ///
    /// No password means that we hold none. The connector then looks where its own tools would, such as `.pgpass`.
    async fn test(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError>;

    /// Opens one session. Passwords as in [`Self::test`].
    async fn connect(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError>;
}

/// One connection with its own settings, temporary tables and at most one running statement.
///
/// Dropping the last `Arc` closes the connection without waiting for the server.
#[async_trait]
pub trait Session: Send + Sync {
    /// Runs one statement to its end and hands its rows to `rows`.
    ///
    /// The future stays alive while the run is paused at the limit, and ends by itself when nobody wants more rows in
    /// time. Whoever drops it earlier must drop the session too, since nobody knows what it was in the middle of.
    ///
    /// Never returns [`RunError::Connect`] or [`RunError::Broken`]: those are for the runtime.
    async fn run(
        &self,
        statement: &Statement,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError>;

    /// Reads one scope of what the source contains, and hands it over piece by piece. Runs nothing that the human wrote,
    /// and changes nothing.
    ///
    /// A schema that does not exist is an error with [`DatabaseCause::DoesNotExist`], and not an empty one. One that
    /// the role may not look into is an error with [`DatabaseCause::MissingPrivilege`]; why is in
    /// [`SchemaInfo::no_access`]. Inside an open schema, what the role may not read is there all the same, because the
    /// human has to know that it exists.
    ///
    /// If only the functions or only the types cannot be read, that is no error: [`CatalogPart`] says so.
    ///
    /// Dropping the future, [`Self::cancel`] and the errors are as with [`Self::run`].
    ///
    /// [`DatabaseCause::DoesNotExist`]: crate::DatabaseCause::DoesNotExist
    /// [`DatabaseCause::MissingPrivilege`]: crate::DatabaseCause::MissingPrivilege
    /// [`SchemaInfo::no_access`]: crate::SchemaInfo::no_access
    /// [`CatalogPart`]: crate::CatalogPart
    async fn catalog(
        &self,
        scope: &CatalogScope,
        found: &mut dyn CatalogSink,
    ) -> Result<(), RunError>;

    /// Asks the server to end what runs here. Returns once it was asked, and `run` then returns with what the server
    /// said. If nothing runs, nothing happens.
    async fn cancel(&self);
}

/// What the app shows or hides. It never asks which connector it has. No default, so that every connector answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub transactions: bool,
    pub cancel: bool,
    pub explain: bool,
    pub time_range: bool,
    /// Can watch for new entries.
    pub follow: bool,
    pub editable_rows: bool,
}

/// Exactly one statement, as the human or the agent wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub text: Hidden<String>,
}

/// What came of a run that the server finished or that stopped early on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunSummary {
    pub extent: Extent,
}

/// What a test found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceReport {
    pub took: Duration,
    /// Product and version, such as `PostgreSQL 16.4`.
    pub server: String,
    /// `None` if the connection is not encrypted.
    pub tls: Option<TlsReport>,
    pub role: Hidden<String>,
    pub readable_tables: u64,
    pub writable_tables: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TlsReport {
    /// Such as `TLS 1.3`.
    pub version: String,
    /// Whether the certificate was checked, and not just accepted.
    pub verified: bool,
}

/// Enough to fill the form. Fields the address does not name are empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceDraft {
    pub config: SourceConfig,
    /// Only if the address itself had one. A password in `.pgpass` stays there and is not in here.
    pub password: Option<Secret>,
}

/// A source that another program on this machine knows. `Debug` leaves out its name, which is usually the host.
#[derive(Clone, PartialEq, Eq)]
pub struct FoundSource {
    /// Such as `replica-1.example.com / checkout`.
    pub name: String,
    /// The file, as people write it, such as `~/.pgpass`.
    pub place: String,
    pub draft: SourceDraft,
}

impl fmt::Debug for FoundSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FoundSource")
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundSources {
    pub sources: Vec<FoundSource>,
    /// Files that exist and were not used. Said aloud, or the human looks for the fault in the password.
    pub ignored: Vec<IgnoredFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoredFile {
    pub path: PathBuf,
    pub why: IgnoredWhy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoredWhy {
    /// It holds passwords, and other users of this machine can read it.
    OthersCanRead,
    NotReadable,
}

/// Why an address fills no form. Holds no text of the address, because a password can be anywhere in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum AddressError {
    #[error("this is not an address of this kind of server")]
    NotUnderstood,
    /// A part that would change where or how we connect, and that we cannot do. Ours to name, so `'static`.
    #[error("the address asks for something that is not supported: {0}")]
    NotSupported(&'static str),
}
