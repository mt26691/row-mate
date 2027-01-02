//! The SQLite file.
//!
//! All threads share one connection behind one lock: a call holds it for one short transaction, never while it waits for
//! the keychain.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, FileControl, OpenFlags, Transaction, TransactionBehavior};
use tandem_core::{SetAside, StoreError};

use crate::migrations::{migrate, newest};
use crate::{OpenError, folder};

pub const FILE: &str = "tandem.db";
/// Before the number of one that was set aside.
const DAMAGED: &str = "tandem-damaged-";

/// A process that is just ending gets this long to let go of the database.
const WAIT: Duration = Duration::from_secs(2);

pub struct Database {
    files: Files,
    migrations: Vec<&'static str>,
    access: Mutex<Access>,
}

enum Access {
    Full(Connection),
    /// The folder cannot be written. Without a connection if it cannot be read any more either.
    OnlyReading(Option<Connection>),
}

impl Database {
    /// An error leaves everything as it was.
    pub fn open(folder: &Path, migrations: &[&'static str]) -> Result<Self, OpenError> {
        let (files, _alone) = Files::alone(folder)?;
        let access = Access::Full(files.open(migrations)?);
        Ok(Self::new(files, migrations, access))
    }

    /// The same, but it goes on where that is possible without losing or hiding anything: a damaged file is moved aside
    /// and a new one begins, and if the folder cannot be written, what is in it can be read.
    pub fn open_leniently(folder: &Path, migrations: &[&'static str]) -> Result<Self, OpenError> {
        let (files, _alone) = Files::alone(folder)?;
        let opened = match files.open(migrations) {
            Err(OpenError::Damaged) => {
                files.set_aside()?;
                files.open(migrations)
            }
            opened => opened,
        };
        let access = match opened {
            Ok(connection) => Access::Full(connection),
            Err(why @ (OpenError::NotWritable | OpenError::NotReadable)) => {
                Access::OnlyReading(Some(files.only_read(newest(migrations), why)?))
            }
            Err(why) => return Err(why),
        };
        Ok(Self::new(files, migrations, access))
    }

    fn new(files: Files, migrations: &[&'static str], access: Access) -> Self {
        Self {
            files,
            migrations: migrations.to_vec(),
            access: Mutex::new(access),
        }
    }

    pub fn read<T>(
        &self,
        work: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        let access = self.lock();
        let (Access::Full(connection) | Access::OnlyReading(Some(connection))) = &*access else {
            return Err(StoreError::NotReadable);
        };
        work(connection).map_err(|error| {
            tracing::warn!(code = error.sqlite_extended_error_code(), "cannot read");
            StoreError::NotReadable
        })
    }

    /// All or nothing: an error or a panic in `work` takes everything back.
    pub fn write<T>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        let mut access = self.lock();
        let connection = self.writable(&mut access)?;
        let written = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .and_then(|change| {
                let result = work(&change)?;
                change.commit()?;
                Ok(result)
            });
        written.map_err(|error| not_written(&error))
    }

    /// What was deleted is in no file afterwards: `secure_delete` has overwritten it in its page, and older copies of the
    /// page were in the journal. Without this, they would stay there until other changes have filled it.
    pub fn empty_journal(&self) -> Result<(), StoreError> {
        let mut access = self.lock();
        let connection = self.writable(&mut access)?;
        let empty = "PRAGMA wal_checkpoint(TRUNCATE)";
        let is_busy = connection.query_row(empty, [], |row| row.get(0));
        match is_busy {
            Ok(false) => Ok(()),
            Ok(true) => {
                tracing::warn!("something else reads the journal");
                Err(StoreError::NotWritable)
            }
            Err(error) => Err(not_written(&error)),
        }
    }

    /// What was moved away by this start or an earlier one, the last of it.
    pub fn set_aside(&self) -> Option<SetAside> {
        self.files.newest_set_aside()
    }

    /// Looks each time whether the folder can be written now.
    fn writable<'a>(&self, access: &'a mut Access) -> Result<&'a mut Connection, StoreError> {
        if let Access::OnlyReading(connection) = access {
            // Before the other one opens, because closing it later would give up the lock of that one.
            drop(connection.take());
            *access = match self.open_again() {
                Ok(connection) => {
                    tracing::info!("the data folder can be written again");
                    Access::Full(connection)
                }
                Err(why) => {
                    Access::OnlyReading(self.files.only_read(newest(&self.migrations), why).ok())
                }
            };
        }
        match access {
            // Without this, SQLite goes on writing into a file that nobody finds again.
            Access::Full(connection) if has_moved(connection) => {
                tracing::warn!("the database is not in its folder any more");
                Err(StoreError::NotWritable)
            }
            Access::Full(connection) => Ok(connection),
            Access::OnlyReading(_) => Err(StoreError::NotWritable),
        }
    }

    fn open_again(&self) -> Result<Connection, OpenError> {
        let _alone = folder::lock(&self.files.folder, WAIT)?;
        // A new one would be empty. What was read from the old one is not what is missing there.
        if self.files.are_missing()? {
            return Err(OpenError::NotReadable);
        }
        self.files.open(&self.migrations)
    }

    /// A thread that panicked here left nothing half done, because its transaction was rolled back.
    fn lock(&self) -> MutexGuard<'_, Access> {
        self.access.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn not_written(error: &rusqlite::Error) -> StoreError {
    tracing::warn!(code = error.sqlite_extended_error_code(), "cannot write");
    match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => StoreError::DiskFull,
        _ => StoreError::NotWritable,
    }
}

/// Whether the folder or the file was moved or deleted since.
fn has_moved(connection: &Connection) -> bool {
    let mut moved = 0;
    let asked = connection.file_control(None::<&str>, FileControl::HasMoved(&mut moved));
    asked.is_ok() && moved != 0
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

/// Decides whether we may use this database, and changes nothing. Returns its version.
fn look(connection: &Connection, files: &Files, known: i32) -> Result<i32, OpenError> {
    let prepare = || {
        connection.busy_timeout(WAIT)?;
        // Keeps the lock until the end, so that a second process cannot start on the same data.
        connection.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        // On closing, SQLite moves a journal that a crash left into the data file. Not before we know that we may.
        connection.set_db_config(
            DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
            size(&files.journal) > Some(0),
        )
    };
    prepare().map_err(|error| refusal(&error, OpenError::NotReadable))?;
    examine(connection, known)
}

/// Whether it is a whole database of ours, and of a version that we know. Returns that.
fn examine(connection: &Connection, known: i32) -> Result<i32, OpenError> {
    keep_to_memory(connection).map_err(|error| refusal(&error, OpenError::NotReadable))?;
    let (version, empty): (i32, bool) = (|| {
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
    folder: PathBuf,
    data: PathBuf,
    /// What SQLite has not yet moved into the data file.
    journal: PathBuf,
}

impl Files {
    /// With the lock that keeps others from doing the same at the same time.
    fn alone(folder: &Path) -> Result<(Self, Option<File>), OpenError> {
        folder::prepare(folder)?;
        let alone = folder::lock(folder, WAIT)?;
        let files = Self {
            folder: folder.to_owned(),
            data: folder.join(FILE),
            journal: journal_of(&folder.join(FILE)),
        };
        files.close_to_others()?;
        Ok((files, alone))
    }

    fn open(&self, migrations: &[&str]) -> Result<Connection, OpenError> {
        if self.are_missing()? {
            self.write_whole(&self.data, |new| fill(new, migrations))?;
        }
        let mut connection = Connection::open_with_flags(
            &self.data,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|_| OpenError::NotReadable)?;
        let version = look(&connection, self, newest(migrations))?;
        let refused = |error: rusqlite::Error| refusal(&error, OpenError::NotWritable);
        for (setting, value) in [
            ("journal_mode", "WAL"),
            // A change is on the disk when `commit` returns, also if the power goes off in the next moment.
            ("synchronous", "FULL"),
            // On a Mac, only this empties the cache of the disk. Other systems do it anyway.
            ("fullfsync", "ON"),
            // Otherwise a token that was revoked, or a tab that was deleted, stays in the file until something else needs
            // the room.
            ("secure_delete", "ON"),
            // Otherwise `INSERT OR REPLACE` takes a row away without asking its trigger, also one that agents must not
            // lose from their log.
            ("recursive_triggers", "ON"),
        ] {
            connection
                .pragma_update(None, setting, value)
                .map_err(refused)?;
        }
        if version < newest(migrations) {
            self.keep_copy(&connection, version)?;
            migrate(&mut connection, version, migrations)?;
        }
        connection
            .set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)
            .map_err(refused)?;
        Ok(connection)
    }

    /// For a folder that cannot be written. There, the usual way ends with an error even for reading, because SQLite
    /// wants to create its journal and to lock the file.
    ///
    /// `why` is the error if this does not help either.
    fn only_read(&self, known: i32, why: OpenError) -> Result<Connection, OpenError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI;
        let opened = if size(&self.journal) > Some(0) {
            // Without locks. `immutable` would leave out the journal, and with it what was saved last.
            Connection::open_with_flags_and_vfs(uri(&self.data, ""), flags, "unix-none").and_then(
                |connection| {
                    connection.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
                    Ok(connection)
                },
            )
        } else {
            Connection::open_with_flags(uri(&self.data, "?immutable=1"), flags)
        };
        let connection = opened.map_err(|_| why)?;
        match examine(&connection, known) {
            Ok(version) if version == known => Ok(connection),
            // An older one would have to be changed first.
            Ok(_) | Err(OpenError::NotReadable) => Err(why),
            Err(error) => Err(error),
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

    /// The file gets its name when it is complete. Whoever is killed before that leaves a `.new` that the next one throws
    /// away, and nothing that looks like damage.
    fn write_whole(
        &self,
        file: &Path,
        fill: impl FnOnce(&Path) -> Result<(), OpenError>,
    ) -> Result<(), OpenError> {
        let not_written = |_: io::Error| OpenError::NotWritable;
        let new = with_end(file, ".new");
        let throw_away = || {
            [&new, &with_end(&new, "-journal")]
                .into_iter()
                .try_for_each(|left| match fs::remove_file(left) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                    removed => removed,
                })
        };
        throw_away().map_err(not_written)?;
        let written = (|| {
            // SQLite keeps the permissions of a file that is there, and would let others read one of its own.
            let created = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&new)
                .map_err(not_written)?;
            fill(&new)?;
            // Otherwise a power cut can leave the name without the content.
            created.sync_all().map_err(not_written)?;
            fs::rename(&new, file).map_err(not_written)?;
            self.sync_names().map_err(not_written)
        })();
        if written.is_err() {
            let _ = throw_away();
        }
        written
    }

    /// For whoever goes back to the version before. There is one for each format, and the newest replaces the one before.
    fn keep_copy(&self, connection: &Connection, version: i32) -> Result<(), OpenError> {
        let copy = self.folder.join(format!("tandem-version-{version}.db"));
        self.write_whole(&copy, |new| {
            connection
                .execute("VACUUM INTO ?1", [uri(new, "")])
                .map(drop)
                .map_err(|error| refusal(&error, OpenError::NotWritable))
        })?;
        tracing::info!(version, "kept a copy of the data before its format changes");
        Ok(())
    }

    fn set_aside(&self) -> Result<(), OpenError> {
        let moved = |from: &Path, to: PathBuf| match fs::rename(from, to) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(OpenError::Damaged),
            _ => Ok(()),
        };
        let last = self.last_set_aside();
        let next = last.checked_add(1).ok_or(OpenError::Damaged)?;
        let data = self.damaged(next);
        // If this is cut off in the middle, the journal must not stay behind alone: the next start brings it to its file.
        let journal = if !self.data.exists() && belongs(&self.journal, &self.damaged(last)) {
            journal_of(&self.damaged(last))
        } else {
            journal_of(&data)
        };
        // The data goes first. If it stayed behind without its journal, it could look whole, only older.
        moved(&self.data, data)?;
        moved(&self.journal, journal)?;
        let _ = self.sync_names();
        tracing::warn!("the database is damaged and was set aside");
        Ok(())
    }

    fn damaged(&self, number: u32) -> PathBuf {
        self.folder.join(format!("{DAMAGED}{number}.db"))
    }

    /// 0 if there is none. The human may have deleted some, so this does not count them.
    fn last_set_aside(&self) -> u32 {
        let number = |name: &str| {
            let name = name.strip_suffix("-wal").unwrap_or(name);
            let number = name.strip_prefix(DAMAGED)?.strip_suffix(".db")?;
            number.parse().ok()
        };
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        files
            .filter_map(|file| number(file.file_name().to_str()?))
            .max()
            .unwrap_or(0)
    }

    fn newest_set_aside(&self) -> Option<SetAside> {
        let data = self.damaged(self.last_set_aside());
        let both = [journal_of(&data), data].into_iter().filter_map(|path| {
            let found = fs::metadata(&path).ok()?;
            Some((path, found.modified().ok()))
        });
        let (mut paths, times): (Vec<_>, Vec<_>) = both.unzip();
        Some(SetAside {
            path: paths.pop()?,
            last_written: times.into_iter().flatten().max().map(Into::into),
        })
    }

    /// Makes the names in the folder survive a power cut. The files themselves are on the disk already.
    fn sync_names(&self) -> io::Result<()> {
        File::open(&self.folder)?.sync_all()
    }
}

/// Otherwise SQLite writes what is too large for its memory into a file in the system's folder for temporary files. Texts
/// of tabs have no business there, and that disk can be full too.
fn keep_to_memory(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "temp_store", "MEMORY")
}

/// Makes a new database in an empty file.
fn fill(new: &Path, migrations: &[&str]) -> Result<(), OpenError> {
    let refused = |error: rusqlite::Error| refusal(&error, OpenError::NotWritable);
    let mut connection =
        Connection::open_with_flags(new, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(refused)?;
    keep_to_memory(&connection).map_err(refused)?;
    // A journal would be one more file to throw away, and there is nothing to take back.
    connection
        .pragma_update(None, "journal_mode", "OFF")
        .map_err(refused)?;
    migrate(&mut connection, 0, migrations)?;
    connection.close().map_err(|(_, error)| refused(error))
}

/// Whether nothing was written to the journal since the data file got its name. Otherwise it is that of a later one.
fn belongs(journal: &Path, data: &Path) -> bool {
    let (Ok(journal), Ok(data)) = (fs::metadata(journal), fs::metadata(data)) else {
        return false;
    };
    (journal.mtime(), journal.mtime_nsec()) <= (data.ctime(), data.ctime_nsec())
}

fn journal_of(data: &Path) -> PathBuf {
    with_end(data, "-wal")
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// SQLite takes options only behind a name of this kind. Every byte is written as its number, because some have a
/// meaning there.
fn uri(path: &Path, options: &str) -> String {
    let bytes = path.as_os_str().as_bytes().iter();
    let path: String = bytes.map(|byte| format!("%{byte:02X}")).collect();
    format!("file:{path}{options}")
}

fn size(file: &Path) -> Option<u64> {
    fs::metadata(file).ok().map(|found| found.len())
}
