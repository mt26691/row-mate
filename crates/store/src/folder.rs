//! The data folder is readable only by its owner.

use std::fs::{self, DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;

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
