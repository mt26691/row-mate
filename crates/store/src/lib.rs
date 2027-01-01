//! Keeps what must survive a restart: SQLite for data, the system keychain for secrets.
//!
//! - **Every call may block**, on the disk or on a human who has to unlock the keychain. Never call one on the UI thread.
//! - **A password touches the keychain only.** It is in no file, no log line and no error.
//! - **To store something new,** add a migration in `migrations.rs` and a module that uses `Database::read` and
//!   `Database::write`, as `sources.rs` does.

mod database;
mod folder;
mod keychain;
mod migrations;
mod sources;
mod workspaces;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::time::Duration;

use tandem_core::{SourceStore, StoreError, Stored, WorkspaceId, WorkspaceStore};
use thiserror::Error;

use crate::database::Database;
use crate::keychain::{Keychain, KeychainThread, PATIENCE, SystemKeychain};

/// Everything Tandem keeps, for one data folder. Any number of threads may share it.
pub struct Store {
    database: Database,
    keychain: KeychainThread,
    /// What this database calls itself in the keychain.
    keychain_name: String,
}

impl Store {
    /// Creates the folder and the database if they are missing, and brings an older database to this version.
    ///
    /// An error leaves the data as it was.
    pub fn open(folder: &Path) -> Result<Self, OpenError> {
        Self::with(folder, SystemKeychain, PATIENCE)
    }

    fn with(folder: &Path, keychain: impl Keychain, patience: Duration) -> Result<Self, OpenError> {
        let database = Database::open(folder, migrations::ALL)?;
        let keychain_name = database
            .read(|data| data.query_row("SELECT name FROM keychain", [], |row| row.get(0)))
            .map_err(|_| OpenError::Damaged)?;
        Ok(Self {
            database,
            keychain: KeychainThread::start(keychain, patience),
            keychain_name,
        })
    }

    /// Everything the app starts with. Call it once, before anything is saved.
    pub fn stored(&self) -> Result<Stored, StoreError> {
        Ok(Stored {
            sources: self.sources()?,
            workspace: self.workspace(WorkspaceId::FIRST)?.unwrap_or_default(),
            set_aside: None,
        })
    }
}

/// Why there is no [`Store`]. The data is `tandem.db`, and `tandem.db-wal` if the last process did not end well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum OpenError {
    /// Two at once would overwrite each other.
    #[error("another process uses the data folder")]
    InUse,
    /// A newer Tandem wrote it. The numbers count the migrations of each side.
    #[error("the data is of version {found}, and this program knows versions up to {known}")]
    Newer { found: i32, known: i32 },
    /// Not a database, not ours, or its contents contradict each other. To start anew, move both files away together.
    #[error("the database is damaged")]
    Damaged,
    /// The data is as it was and the version that wrote it can still use it, but this one cannot.
    #[error("the data cannot be brought to this version")]
    NotUpgraded,
    /// Others can read the folder and that cannot be changed: it is not the user's, it is one for everybody like
    /// `/tmp`, or the disk knows no permissions.
    #[error("others can read the data folder")]
    NotPrivate,
    #[error("the data folder cannot be read")]
    NotReadable,
    /// No permission, or the disk is full.
    #[error("the data folder cannot be written")]
    NotWritable,
}
