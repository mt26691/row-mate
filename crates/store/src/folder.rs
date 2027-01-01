//! The data folder is readable only by its owner.

use std::fs::{self, DirBuilder, File, Permissions, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::OpenError;

const OTHERS: u32 = 0o077;
/// Marks a folder that everybody may write to, such as `/tmp`.
const STICKY: u32 = 0o1000;

pub fn prepare(folder: &Path) -> Result<(), OpenError> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .map_err(|_| OpenError::NotWritable)?;
    close_to_others(folder)
}

/// Lets one process at a time look at the folder and create what is missing. Dropping it lets the next one in, and so
/// does the end of the process. What keeps others out for as long as the app is open is the lock of SQLite.
pub fn lock(folder: &Path, wait: Duration) -> Result<Option<File>, OpenError> {
    let Ok(opened) = File::open(folder) else {
        return Ok(None);
    };
    let started = Instant::now();
    loop {
        match opened.try_lock() {
            Ok(()) => return Ok(Some(opened)),
            Err(TryLockError::WouldBlock) if started.elapsed() > wait => {
                return Err(OpenError::InUse);
            }
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
            // Some network folders cannot lock a folder. Then only two first starts in the same moment are in each
            // other's way.
            Err(TryLockError::Error(_)) => return Ok(None),
        }
    }
}

/// Takes away what others may do with a file or a folder. What does not exist is fine.
pub fn close_to_others(path: &Path) -> Result<(), OpenError> {
    let mode = || fs::metadata(path).map(|found| found.permissions().mode());
    let before = match mode() {
        Ok(mode) => mode,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(OpenError::NotReadable),
    };
    if before & OTHERS == 0 {
        return Ok(());
    }
    // Closing it would break the machine for everybody else.
    if before & STICKY != 0 {
        return Err(OpenError::NotPrivate);
    }
    let closed = fs::set_permissions(path, Permissions::from_mode(before & !OTHERS));
    // Asked again, because some file systems accept the change and ignore it.
    match closed.and_then(|()| mode()) {
        Ok(after) if after & OTHERS == 0 => Ok(()),
        _ => Err(OpenError::NotPrivate),
    }
}
