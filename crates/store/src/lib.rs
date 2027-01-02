//! Keeps what must survive a restart: SQLite for data, the system keychain for secrets.
//!
//! - **Every call may block**, on the disk or on a human who has to unlock the keychain. Never call one on the UI thread.
//! - **A password touches the keychain only.** It is in no file, no log line and no error.
//! - **To store something new,** add a migration in `migrations.rs` and a module that uses `Database::read` and
//!   `Database::write`, as `sources.rs` does. `rows.rs` writes what has changed and leaves the rest alone.
//!
//! What can lie in the data folder, readable only by its owner:
//!
//! | File | What |
//! | --- | --- |
//! | `tandem.db`, `tandem.db-wal` | The data, and what SQLite has not yet moved into it. They belong together. |
//! | `tandem-version-1.db` | The data before an update changed its format, here from version 1 |
//! | `tandem-damaged-1.db`, `…-wal` | One that could not be read. Counts up, and is never deleted or changed. |
//! | `….new`, `….new-journal` | One that was not finished. The next start throws it away. |

mod agents;
mod audit;
mod database;
mod entry;
mod folder;
mod keychain;
mod migrations;
mod rows;
mod sources;
mod workspaces;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::time::Duration;

use tandem_core::{
    AgentStore, SourceStore, StoreError, Stored, StoredSources, WorkspaceId, WorkspaceStore,
};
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
        let database = Database::open(folder, migrations::ALL)?;
        Self::with(database, SystemKeychain, PATIENCE)
    }

    /// The same for an app that can say what is wrong and lets the human go on working, as APP-5 wants it.
    ///
    /// - **Damaged:** the file is moved aside, and a new and empty one begins. [`Self::stored`] says where the old one is,
    ///   and only then may this be used: an empty list without a word looks as if everything was lost.
    /// - **Not writable:** what is stored can be read if it has the format of this version. Every call that writes is an
    ///   error until the folder can be written, and each one tries that first.
    ///
    /// All other errors stay, above all that of a newer Tandem, whose data is left alone.
    pub fn open_leniently(folder: &Path) -> Result<Self, OpenError> {
        let database = Database::open_leniently(folder, migrations::ALL)?;
        Self::with(database, SystemKeychain, PATIENCE)
    }

    fn with(
        database: Database,
        keychain: impl Keychain,
        patience: Duration,
    ) -> Result<Self, OpenError> {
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
        let sources = self.sources()?;
        let workspace = self.workspace(WorkspaceId::FIRST)?;
        // Not only at the start that moved the file: nobody may have seen that one, and the list is still empty.
        let empty = workspace.is_none() && sources == StoredSources::default();
        // The human can work without agents, so an error there is no reason not to start. Without their log they stop too.
        let calls = self.database.read(audit::last_call_of_each);
        let agents = match &calls {
            Ok(_) => self.agents(),
            Err(error) => Err(*error),
        };
        Ok(Stored {
            sources,
            workspace: workspace.unwrap_or_default(),
            agents,
            last_calls: calls.unwrap_or_default(),
            set_aside: empty.then(|| self.database.set_aside()).flatten(),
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
