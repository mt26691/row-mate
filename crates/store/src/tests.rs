//! What the rest of the app can rely on. Everything here happens in folders of its own, and with a keychain that only
//! exists in memory. The one of the system is never touched.

mod data_folder;
mod migrating;
mod passwords;
mod saved_sources;
mod trouble;

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::os::unix::fs::{MetadataExt, chown};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, fs, process};

use tandem_core::{
    Environment, PasswordState, PostgresConfig, Secret, Source, SourceConfig, SourceId, TlsMode,
};

use crate::keychain::{Fault, Keychain};
use crate::{OpenError, Store};

/// Never reached by a keychain that answers, however busy the machine is.
const LONG: Duration = Duration::from_secs(60);

/// A folder that is gone after the test. What the store gets is the folder `data` in it, which does not exist yet.
struct Place(PathBuf);

impl Place {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("tandem-store-{}-{number}", process::id());
        let folder = env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    fn open(&self) -> Result<Store, OpenError> {
        self.open_with(StandIn::default())
    }

    fn open_with(&self, keychain: impl Keychain) -> Result<Store, OpenError> {
        Store::with(&self.data(), keychain, LONG)
    }

    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        files(&self.data())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        (name, fs::read(path).unwrap())
    });
    entries.collect()
}

/// A keychain in memory. Clones are the same keychain.
#[derive(Clone, Default)]
struct StandIn {
    entries: Arc<Mutex<HashMap<String, String>>>,
}

impl Keychain for StandIn {
    fn save(&self, account: &str, password: &Secret) -> Result<(), Fault> {
        let mut entries = self.entries.lock().unwrap();
        entries.insert(account.to_owned(), password.expose().to_owned());
        Ok(())
    }

    fn find(&self, account: &str) -> Result<Option<Secret>, Fault> {
        let entries = self.entries.lock().unwrap();
        Ok(entries.get(account).map(Secret::new))
    }
}

fn source(number: u64) -> Source {
    Source {
        id: SourceId::new(number),
        name: "Đơn hàng".into(),
        environment: Environment::Production,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "db.example.com".to_owned(),
            port: 5432,
            database: "shop".to_owned(),
            role: "reader".to_owned(),
            schema: Some("sales".to_owned()),
            tls: TlsMode::VerifyFull,
            authority: Some("/etc/ssl/shop.pem".into()),
        }),
        password: PasswordState::Saving,
        group: None,
    }
}

/// Runs a test that is marked as ignored in a process of its own, with [`folder`] as its data folder.
fn in_process(test: &str, folder: &Path) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", &format!("tests::{test}"), "--ignored"])
        .args(["--nocapture", "--test-threads=1"])
        .env("TANDEM_STORE_TEST", folder);
    command
}

/// For the process that [`in_process`] starts.
fn folder() -> PathBuf {
    env::var_os("TANDEM_STORE_TEST")
        .expect("only other tests start this one")
        .into()
}

const READY: &str = "ready to be killed";

/// Is killed at the latest when the test ends, also when the test fails.
struct Running(Child);

impl Running {
    /// Waits until the process prints [`READY`].
    fn start(mut command: Command) -> Self {
        let mut running = Self(command.stdout(Stdio::piped()).spawn().unwrap());
        let output = BufReader::new(running.0.stdout.take().unwrap());
        let ready = output.lines().any(|line| line.unwrap().contains(READY));
        assert!(ready, "it ended early");
        running
    }

    fn is_alive(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The administrator may write everywhere, so what is about permissions runs as somebody else.
fn as_nobody(mut command: Command, own: &Path) -> Command {
    const NOBODY: u32 = 65534;
    if fs::metadata(own).unwrap().uid() == 0 {
        for path in [own.to_owned()].into_iter().chain(
            fs::read_dir(own)
                .unwrap()
                .map(|entry| entry.unwrap().path()),
        ) {
            chown(path, Some(NOBODY), Some(NOBODY)).unwrap();
        }
        command.uid(NOBODY).gid(NOBODY);
    }
    command
}
