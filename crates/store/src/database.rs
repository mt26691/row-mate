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
        let _alone = folder::lock(folder, WAIT)?;
        let files = Files::of(folder);
        files.close_to_others()?;
        if files.are_missing()? {
            files.create(migrations)?;
        }
        Ok(Self {
            connection: Mutex::new(connect(&files, migrations)?),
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
    /// A new one until it is complete.
    unfinished: PathBuf,
}

impl Files {
    fn of(folder: &Path) -> Self {
        Self {
            data: folder.join(FILE),
            journal: folder.join(format!("{FILE}-wal")),
            unfinished: folder.join(format!("{FILE}.new")),
        }
    }

    /// SQLite gives a journal the permissions of the data file, but one may be there already.
    fn close_to_others(&self) -> Result<(), OpenError> {
        folder::close_to_others(&self.data)?;
        folder::close_to_others(&self.journal)
    }

    /// For SQLite an empty file is a new database, and it deletes the journal beside one. We never leave an empty one
    /// behind, so for us both mean that something was lost.
    fn are_missing(&self) -> Result<bool, OpenError> {
        match size(&self.data) {
            Some(0) => Err(OpenError::Damaged),
            Some(_) => Ok(false),
            None if size(&self.journal) > Some(0) => Err(OpenError::Damaged),
            None => Ok(true),
        }
    }

    /// The file gets its name when it is complete. Whoever is killed before that leaves a `.new` that the next start
    /// throws away, and nothing that looks like damage.
    fn create(&self, migrations: &[&str]) -> Result<(), OpenError> {
        self.remove_unfinished()
            .map_err(|_| OpenError::NotWritable)?;
        let created = self.fill(migrations);
        if created.is_err() {
            let _ = self.remove_unfinished();
        }
        created
    }

    fn fill(&self, migrations: &[&str]) -> Result<(), OpenError> {
        let not_written = |_: io::Error| OpenError::NotWritable;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&self.unfinished)
            .map_err(not_written)?;
        let refused = |error: rusqlite::Error| refusal(&error, OpenError::NotWritable);
        let mut connection =
            Connection::open_with_flags(&self.unfinished, OpenFlags::SQLITE_OPEN_READ_WRITE)
                .map_err(refused)?;
        // A journal would be one more file to throw away, and there is nothing to take back.
        connection
            .pragma_update(None, "journal_mode", "OFF")
            .map_err(refused)?;
        migrate(&mut connection, 0, migrations)?;
        connection.close().map_err(|(_, error)| refused(error))?;
        // Otherwise a power cut can leave the name without the content.
        file.sync_all().map_err(not_written)?;
        fs::rename(&self.unfinished, &self.data).map_err(not_written)
    }

    fn remove_unfinished(&self) -> io::Result<()> {
        match fs::remove_file(&self.unfinished) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => removed,
        }
    }
}

fn size(file: &Path) -> Option<u64> {
    fs::metadata(file).ok().map(|found| found.len())
}
