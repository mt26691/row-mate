//! Everything here that depends on the operating system. macOS and Linux only: on Windows the files have other names
//! and no permission bits.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tandem_connector_api::{IgnoredFile, IgnoredWhy};

/// 200,000 lines of passwords. Whatever is larger is not such a file, and would only fill the memory.
const LARGEST: u64 = 16 << 20;

/// Where the files of PostgreSQL's own tools are. Tests pass in their own folder and variables.
#[derive(Clone)]
pub struct Places {
    home: Option<PathBuf>,
    pgpassfile: Option<PathBuf>,
    pgservicefile: Option<PathBuf>,
    pgsysconfdir: Option<PathBuf>,
}

/// What came of reading a file that may not be there.
pub(super) enum Contents {
    Missing,
    Ignored(IgnoredFile),
    Bytes(Vec<u8>),
}

impl Places {
    pub fn of_this_machine() -> Self {
        Self::new(std::env::home_dir(), |name| std::env::var_os(name))
    }

    /// `variable` gives the value of an environment variable.
    pub fn new(home: Option<PathBuf>, variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let path = |name| {
            variable(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        Self {
            home: home.filter(|home| !home.as_os_str().is_empty()),
            pgpassfile: path("PGPASSFILE"),
            pgservicefile: path("PGSERVICEFILE"),
            pgsysconfdir: path("PGSYSCONFDIR"),
        }
    }

    pub(super) fn password_file(&self) -> Option<PathBuf> {
        self.pgpassfile.clone().or_else(|| self.at_home(".pgpass"))
    }

    /// The file that the human named. There is then no other one for the user.
    pub(super) fn named_service_file(&self) -> Option<PathBuf> {
        self.pgservicefile.clone()
    }

    /// In the order in which they are searched.
    ///
    /// libpq also has a folder for the system that was fixed when it was built. It differs from package to package, and
    /// we have no libpq to ask, so that one counts only if `PGSYSCONFDIR` names it.
    pub(super) fn service_files(&self) -> impl Iterator<Item = PathBuf> {
        let of_the_user = self
            .named_service_file()
            .or_else(|| self.at_home(".pg_service.conf"));
        let of_the_system = self
            .pgsysconfdir
            .as_ref()
            .map(|folder| folder.join("pg_service.conf"));
        of_the_user.into_iter().chain(of_the_system)
    }

    /// The certificate that libpq trusts when an address names none.
    pub(super) fn default_authority(&self) -> Option<PathBuf> {
        self.at_home(".postgresql/root.crt")
            .filter(|file| file.exists())
    }

    fn at_home(&self, name: &str) -> Option<PathBuf> {
        Some(self.home.as_ref()?.join(name))
    }

    /// As people write it: `~/.pgpass`.
    pub(super) fn short(&self, path: &Path) -> String {
        let below_home = self
            .home
            .as_ref()
            .and_then(|home| path.strip_prefix(home).ok());
        match below_home {
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        }
    }
}

pub(super) fn read(path: &Path) -> Contents {
    read_if(path, |_| true)
}

/// Like libpq, uses the file only if nobody else may do anything with it.
pub(super) fn read_private(path: &Path) -> Contents {
    read_if(path, |mode| mode & 0o077 == 0)
}

fn read_if(path: &Path, may_use: impl Fn(u32) -> bool) -> Contents {
    let ignored = |why| {
        Contents::Ignored(IgnoredFile {
            path: path.to_owned(),
            why,
        })
    };
    // Before opening, because opening a named pipe waits until somebody writes to it.
    match fs::metadata(path) {
        Ok(found) if found.is_file() => {}
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Contents::Missing;
        }
        _ => return ignored(IgnoredWhy::NotReadable),
    }
    let Ok(file) = File::open(path) else {
        return ignored(IgnoredWhy::NotReadable);
    };
    // Of the file that is open now, whatever happened to its name since.
    let Ok(opened) = file.metadata() else {
        return ignored(IgnoredWhy::NotReadable);
    };
    if !may_use(opened.permissions().mode()) {
        return ignored(IgnoredWhy::OthersCanRead);
    }
    let mut bytes = Vec::new();
    match file.take(LARGEST + 1).read_to_end(&mut bytes) {
        Ok(_) if bytes.len() as u64 <= LARGEST => Contents::Bytes(bytes),
        _ => ignored(IgnoredWhy::NotReadable),
    }
}
