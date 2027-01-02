use std::collections::BTreeMap;
use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use std::{fs, process};

use tandem_core::{PasswordState, Secret, Source, SourceConfig, SourceId, SourceStore, StoreError};
use tracing_subscriber::filter::LevelFilter;

use super::{LONG, Place, StandIn, folder, in_process, login, source, with};
use crate::Store;
use crate::keychain::{Fault, Keychain};

/// Passwords that are easy to find again.
const MARKERS: [&str; 2] = ["hunter2-Mật-khẩu", "correct\"horse\\battery"];
/// It is only asked about, and never stored.
const ANOTHER_HOST: &str = "another.example.com";

struct Answers(Result<Option<&'static str>, Fault>);

impl Keychain for Answers {
    fn save(&self, _account: &str, _password: &Secret) -> Result<(), Fault> {
        self.0.map(drop)
    }

    fn find(&self, _account: &str) -> Result<Option<Secret>, Fault> {
        self.0.map(|found| found.map(Secret::new))
    }

    fn remove(&self, _account: &str) -> Result<(), Fault> {
        self.0.map(drop)
    }
}

/// How long a call waits for a keychain that is [`Locked`].
const SOON: Duration = Duration::from_millis(300);

/// Waits for a word from the test before each answer, as for a human who has to unlock it.
struct Locked {
    inner: StandIn,
    unlocked: Receiver<()>,
    asked: Arc<AtomicU32>,
}

impl Locked {
    fn wait(&self) {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let _ = self.unlocked.recv();
    }
}

impl Keychain for Locked {
    fn save(&self, account: &str, password: &Secret) -> Result<(), Fault> {
        self.wait();
        self.inner.save(account, password)
    }

    fn find(&self, account: &str) -> Result<Option<Secret>, Fault> {
        self.wait();
        self.inner.find(account)
    }

    fn remove(&self, account: &str) -> Result<(), Fault> {
        self.wait();
        self.inner.remove(account)
    }
}

fn locked() -> (Locked, Sender<()>) {
    let (unlock, unlocked) = channel();
    let keychain = Locked {
        inner: StandIn::default(),
        unlocked,
        asked: Arc::default(),
    };
    (keychain, unlock)
}

const ID: SourceId = SourceId::new(7);

#[test]
fn a_saved_password_is_found_again_and_replaced() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    store.save_source(&source(7)).unwrap();
    assert_eq!(store.password(ID, &login()), Ok(None));
    for password in MARKERS {
        store
            .save_password(ID, &login(), &Secret::new(password))
            .unwrap();
        assert_eq!(
            store.password(ID, &login()),
            Ok(Some(Secret::new(password)))
        );
    }
    assert_eq!(store.password(SourceId::new(8), &login()), Ok(None));
    drop(store);
    let store = place.open_with(keychain).unwrap();
    assert_eq!(
        store.password(ID, &login()),
        Ok(Some(Secret::new(MARKERS[1])))
    );
}

#[test]
fn a_removed_password_is_gone_and_that_of_another_source_is_not() {
    let place = Place::new();
    let store = place.open().unwrap();
    let other = SourceId::new(8);
    for id in [ID, other] {
        store
            .save_password(id, &login(), &Secret::new("x"))
            .unwrap();
    }
    // The second time there is nothing to remove, and that is fine.
    for _ in 0..2 {
        store.remove_password(ID).unwrap();
        assert_eq!(store.password(ID, &login()), Ok(None));
    }
    assert_eq!(store.password(other, &login()), Ok(Some(Secret::new("x"))));
}

#[test]
fn a_keychain_that_refuses_has_its_own_error_and_nothing_else_does() {
    for fault in [Fault::Missing, Fault::NoAccess, Fault::Other] {
        let place = Place::new();
        let store = place.open_with(Answers(Err(fault))).unwrap();
        let saved = store.save_password(ID, &login(), &Secret::new("x"));
        assert_eq!(saved, Err(StoreError::KeychainRefused));
        assert_eq!(
            store.password(ID, &login()),
            Err(StoreError::KeychainRefused)
        );
        assert_eq!(store.remove_password(ID), Err(StoreError::KeychainRefused));
        store.save_source(&source(7)).unwrap();
        assert_eq!(store.sources(), Ok(vec![source(7)].into()));
    }
    let place = Place::new();
    let store = place.open_with(Answers(Ok(None))).unwrap();
    assert_eq!(store.password(ID, &login()), Ok(None));
}

#[test]
fn a_keychain_that_waits_for_a_human_ends_in_an_error_and_works_once_it_is_unlocked() {
    let place = Place::new();
    let (keychain, unlock) = locked();
    let asked = keychain.asked.clone();
    let store = with(&place.data(), keychain, SOON).unwrap();

    let start = Instant::now();
    let saved = store.save_password(ID, &login(), &Secret::new("first"));
    assert_eq!(saved, Err(StoreError::KeychainRefused));
    for _ in 0..3 {
        assert_eq!(
            store.password(ID, &login()),
            Err(StoreError::KeychainRefused)
        );
    }
    assert!(start.elapsed() < Duration::from_secs(5));
    // The data does not wait for it.
    store.save_source(&source(7)).unwrap();

    for _ in 0..5 {
        unlock.send(()).unwrap();
    }
    assert_eq!(store.password(ID, &login()), Ok(Some(Secret::new("first"))));
    // The human is not asked again for the three calls that nobody waits for any more.
    assert_eq!(asked.load(Ordering::Relaxed), 2);
}

/// Also when the app ends: nobody waits for a keychain that never answers.
#[test]
fn closing_does_not_wait_for_the_keychain() {
    let place = Place::new();
    let (keychain, _unlock) = locked();
    let store = with(&place.data(), keychain, SOON).unwrap();
    assert!(store.password(ID, &login()).is_err());
    let asked = Instant::now();
    drop(store);
    assert!(asked.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_keychain_that_panics_is_an_error_now_and_later() {
    struct Panics;
    impl Keychain for Panics {
        fn save(&self, _account: &str, _password: &Secret) -> Result<(), Fault> {
            panic!("on purpose")
        }
        fn find(&self, _account: &str) -> Result<Option<Secret>, Fault> {
            panic!("on purpose")
        }
        fn remove(&self, _account: &str) -> Result<(), Fault> {
            panic!("on purpose")
        }
    }
    let place = Place::new();
    let store = place.open_with(Panics).unwrap();
    for _ in 0..2 {
        let saved = store.save_password(ID, &login(), &Secret::new("x"));
        assert_eq!(saved, Err(StoreError::KeychainRefused));
        assert_eq!(
            store.password(ID, &login()),
            Err(StoreError::KeychainRefused)
        );
    }
    store.save_source(&source(7)).unwrap();
}

#[test]
fn two_data_folders_do_not_see_each_others_passwords() {
    let (one, other) = (Place::new(), Place::new());
    let keychain = StandIn::default();
    let first = one.open_with(keychain.clone()).unwrap();
    let second = other.open_with(keychain.clone()).unwrap();
    first
        .save_password(ID, &login(), &Secret::new("first"))
        .unwrap();
    assert_eq!(second.password(ID, &login()), Ok(None));
    second
        .save_password(ID, &login(), &Secret::new("second"))
        .unwrap();
    assert_eq!(first.password(ID, &login()), Ok(Some(Secret::new("first"))));

    // Nothing in the name of an entry tells what it is for: other programs can read it without unlocking.
    for account in keychain.entries.lock().unwrap().keys() {
        let (database, source) = account.split_once('/').unwrap();
        assert!(database.len() == 32 && source == "source_7", "{account}");
        // And a person can be told which one it is.
        assert!([first.account(ID), second.account(ID)].contains(account));
    }
}

/// Otherwise the password of an old source would be sent to the server of a new one.
#[test]
fn a_new_database_in_the_same_folder_does_not_find_the_old_passwords() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    store
        .save_password(ID, &login(), &Secret::new("old"))
        .unwrap();
    drop(store);
    let (file, aside) = (place.data().join("tandem.db"), place.0.join("aside.db"));
    fs::rename(&file, &aside).unwrap();
    let store = place.open_with(keychain.clone()).unwrap();
    assert_eq!(store.password(ID, &login()), Ok(None));
    drop(store);
    // And the old one still fits, if it comes back.
    fs::rename(aside, file).unwrap();
    let store = place.open_with(keychain).unwrap();
    assert_eq!(store.password(ID, &login()), Ok(Some(Secret::new("old"))));
}

pub fn has(files: &BTreeMap<String, Vec<u8>>, text: &str) -> Vec<String> {
    let text = text.as_bytes();
    let found = files
        .iter()
        .filter(|(_, bytes)| bytes.windows(text.len()).any(|part| part == text));
    found.map(|(name, _)| name.clone()).collect()
}

/// Logs everything of every crate into the data folder, as the app could at its most talkative.
pub fn log_everything() {
    let log = Arc::new(File::create(folder().join("tandem.log")).unwrap());
    tracing_subscriber::fmt()
        .with_max_level(LevelFilter::TRACE)
        .with_ansi(false)
        .with_writer(log)
        .init();
    tracing::info!("the log works");
}

/// Everything that can happen to a password, in the data folder of this process.
fn use_passwords() {
    drop(open(StandIn::default()));
    log_everything();
    let [old, new] = MARKERS.map(Secret::new);
    for fault in [Fault::Missing, Fault::NoAccess, Fault::Other] {
        let store = open(Answers(Err(fault)));
        store.save_source(&source(7)).unwrap();
        assert!(store.save_password(ID, &login(), &old).is_err());
        assert!(store.password(ID, &login()).is_err());
        let refused = Source {
            password: PasswordState::OnlyThisSession,
            ..source(7)
        };
        store.save_source(&refused).unwrap();
    }
    let store = open(StandIn::default());
    store.save_password(ID, &login(), &old).unwrap();
    store.save_password(ID, &login(), &new).unwrap();
    assert_eq!(store.password(ID, &login()), Ok(Some(new)));
    // And one that is for somebody else, which the log mentions.
    let SourceConfig::Postgres(mut other) = login() else {
        panic!("not PostgreSQL")
    };
    other.host = ANOTHER_HOST.to_owned();
    assert_eq!(store.password(ID, &SourceConfig::Postgres(other)), Ok(None));
}

fn open(keychain: impl Keychain) -> Store {
    with(&folder(), keychain, LONG).unwrap()
}

#[test]
#[ignore = "started by another test"]
fn crashes_after_saving() {
    use_passwords();
    let store = open(StandIn::default());
    store.save_source(&source(8)).unwrap();
    store
        .save_password(ID, &login(), &Secret::new(MARKERS[0]))
        .unwrap();
    process::abort();
}

#[test]
#[ignore = "started by another test"]
fn crashes_while_writing() {
    use_passwords();
    let store = open(StandIn::default());
    store
        .save_password(ID, &login(), &Secret::new(MARKERS[0]))
        .unwrap();
    let _ = store.database.write(|data| -> rusqlite::Result<()> {
        // More than SQLite keeps in memory, so that the unfinished change is on the disk.
        data.execute("UPDATE source SET name = ?1", ["y".repeat(5_000_000)])?;
        process::abort()
    });
}

#[test]
#[ignore = "started by another test"]
fn crashes_while_the_keychain_is_locked() {
    use_passwords();
    let (keychain, _unlock) = locked();
    let store = with(&folder(), keychain, SOON).unwrap();
    store.save_source(&source(8)).unwrap();
    assert!(
        store
            .save_password(ID, &login(), &Secret::new(MARKERS[0]))
            .is_err()
    );
    process::abort();
}

#[test]
fn no_file_ever_holds_a_password() {
    for test in [
        "crashes_after_saving",
        "crashes_while_writing",
        "crashes_while_the_keychain_is_locked",
    ] {
        let place = Place::new();
        let mut child = in_process(&format!("passwords::{test}"), &place.data());
        let output = child.output().unwrap();
        assert!(!output.status.success());
        let mut files = place.files();
        files.insert("stdout".to_owned(), output.stdout);
        files.insert("stderr".to_owned(), output.stderr);

        // The search works: it finds what may be there, and where the crash left it.
        assert!(!has(&files, "db.example.com").is_empty(), "{test}");
        assert!(files["tandem.db-wal"].len() > 1000, "{test}");
        assert_eq!(has(&files, "the log works"), ["tandem.log"]);
        assert_eq!(has(&files, "the keychain refused"), ["tandem.log"]);
        assert_eq!(has(&files, "is not for the login"), ["tandem.log"]);
        // For whom a password is stands in the data and in the keychain, and nobody reads it in a log.
        assert_eq!(has(&files, ANOTHER_HOST), [""; 0], "{test}");
        for file in ["tandem.log", "stdout", "stderr"] {
            let of_the_login = ["db.example.com", "reader"].map(|one| has(&files, one));
            assert!(of_the_login.iter().flatten().all(|found| found != file));
        }
        for marker in MARKERS {
            let escaped = format!("{marker:?}");
            for form in [marker, &escaped[1..escaped.len() - 1], &marker[..8]] {
                assert_eq!(has(&files, form), [""; 0], "{test}");
            }
        }
        // What becomes of the journal after the crash is no different.
        drop(place.open().unwrap());
        for marker in MARKERS {
            assert_eq!(has(&place.files(), &marker[..8]), [""; 0], "{test}");
        }
    }
}
