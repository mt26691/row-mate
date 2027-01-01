#![cfg(test)]

use std::{env, fs, ops::Deref, path::Path, path::PathBuf, process};

/// A data folder for one test, which does not exist at first and is gone afterwards.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        Self(env::temp_dir().join(format!("tandem-{name}-{}", process::id())))
    }
}

impl Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
