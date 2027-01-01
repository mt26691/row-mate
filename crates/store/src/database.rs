//! The SQLite file.
//!
//! All threads share one connection behind one lock: a call holds it for one short transaction, never while it waits for
//! the keychain.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior};
use tandem_core::StoreError;

use crate::migrations::{migrate, newest};
use crate::{OpenError, folder};

pub const FILE: &str = "tandem.db";

/// A process that is just ending gets this long to let go of the database.
const WAIT: Duration = Duration::from_secs(2);

pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    pub fn open(folder: &Path, migrations: &[&str]) -> Result<Self, OpenError> {
        folder::prepare(folder)?;
        let files = Files::of(folder);
        files.close_to_others()?;
        let created = files.create()?;
        let opened = connect(&files, migrations);
        if created && opened.is_err() {
            files.remove_if_empty();
        }
        Ok(Self {
            connection: Mutex::new(opened?),
        })
    }

    pub fn read<T>(
        &self,
        work: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        work(&self.lock()).map_err(|error| {
            tracing::warn!(code = error.sqlite_extended_error_code(), "cannot read");
            StoreError::NotReadable
        })
    }

    /// All or nothing: an error or a panic in `work` takes everything back.
    pub fn write<T>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        let mut connection = self.lock();
        let written = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .and_then(|change| {
                let result = work(&change)?;
                change.commit()?;
                Ok(result)
            });
        written.map_err(|error| {
            tracing::warn!(code = error.sqlite_extended_error_code(), "cannot write");
            StoreError::NotWritable
        })
    }

    /// A thread that panicked here left nothing half done, because its transaction was rolled back.
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// What an error means for the whole database. Only its code is logged: the message can hold a path or a value.
pub fn refusal(error: &rusqlite::Error, otherwise: OpenError) -> OpenError {
    tracing::warn!(
        code = error.sqlite_extended_error_code(),
        "cannot use the database"
    );
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => OpenError::InUse,
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => OpenError::Damaged,
        // The database itself is open by now, so what cannot be opened is a journal that has to be created.
        Some(ErrorCode::ReadOnly | ErrorCode::DiskFull | ErrorCode::CannotOpen) => {
            OpenError::NotWritable
        }
        _ => otherwise,
    }
}

fn connect(files: &Files, migrations: &[&str]) -> Result<Connection, OpenError> {
    let mut connection = Connection::open_with_flags(
        &files.data,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| OpenError::NotReadable)?;
    let version = look(&connection, files, newest(migrations))?;
    connection
        .pragma_update(None, "journal_mode", "WAL")
        .map_err(|error| refusal(&error, OpenError::NotWritable))?;
    migrate(&mut connection, version, migrations)?;
    connection
        .set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)
        .map_err(|error| refusal(&error, OpenError::NotWritable))?;
    Ok(connection)
}

/// Decides whether we may use this database, and changes nothing. Returns its version.
fn look(connection: &Connection, files: &Files, known: i32) -> Result<i32, OpenError> {
    let (version, empty): (i32, bool) = (|| {
        connection.busy_timeout(WAIT)?;
        // Keeps the lock until the end, so that a second process cannot start on the same data.
        connection.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        // On closing, SQLite moves a journal that a crash left into the data file. Not before we know that we may.
        connection.set_db_config(
            DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
            size(&files.journal) > Some(0),
        )?;
        let version = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let empty = "SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema)";
        Ok((version, connection.query_row(empty, [], |row| row.get(0))?))
    })()
    .map_err(|error| refusal(&error, OpenError::NotReadable))?;
    if version > known {
        return Err(OpenError::Newer {
            found: version,
            known,
        });
    }
    // Tables without a version are somebody else's.
    if version < 0 || (version == 0) != empty {
        return Err(OpenError::Damaged);
    }
    let health: String = connection
        .pragma_query_value(None, "quick_check", |row| row.get(0))
        .map_err(|error| refusal(&error, OpenError::NotReadable))?;
    if health == "ok" {
        Ok(version)
    } else {
        Err(OpenError::Damaged)
    }
}

/// While the database is open, nothing else in this process may open these files. Closing them again would give up
/// SQLite's lock, because such a lock belongs to the process. Copy them with `VACUUM INTO`.
struct Files {
    data: PathBuf,
    /// What SQLite has not yet moved into the data file.
    journal: PathBuf,
}

impl Files {
    fn of(folder: &Path) -> Self {
        Self {
            data: folder.join(FILE),
            journal: folder.join(format!("{FILE}-wal")),
        }
    }

    /// SQLite gives a journal the permissions of the data file, but one may be there already.
    fn close_to_others(&self) -> Result<(), OpenError> {
        folder::close_to_others(&self.data)?;
        folder::close_to_others(&self.journal)
    }

    /// Returns `false` if there is a database already.
    ///
    /// For SQLite an empty file is a new database, and it deletes the journal beside one. For us both mean that
    /// something was lost.
    fn create(&self) -> Result<bool, OpenError> {
        match size(&self.data) {
            Some(0) => return Err(OpenError::Damaged),
            Some(_) => return Ok(false),
            None if size(&self.journal) > Some(0) => return Err(OpenError::Damaged),
            None => {}
        }
        let created = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&self.data);
        match created {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(_) => Err(OpenError::NotWritable),
        }
    }

    /// Otherwise the next start would take what we just created for a damaged file.
    fn remove_if_empty(&self) {
        if size(&self.data) == Some(0) {
            // If it stays, the next start says that it is damaged, and nothing is lost.
            let _ = fs::remove_file(&self.data);
        }
    }
}

fn size(file: &Path) -> Option<u64> {
    fs::metadata(file).ok().map(|found| found.len())
}
