//! Passwords go to the keychain of the system and nowhere else. There is no fallback, whatever it answers.
//!
//! An entry has the service `Tandem` and an account such as `3f…c9/source_7`: the name of the database, which is stored
//! in it and not derived from its place, then the source. Two data folders therefore never share an entry, and a folder
//! that was moved or restored finds its own again. Only a copied folder shares its entries with the original.
//!
//! **Removing a source:** its entry first and the source afterwards. The other way round, a crash leaves a password that
//! nobody knows of. A second password of a source, as SRC-6 needs it, gets a longer account: `3f…c9/source_7/agent`.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use tandem_core::Secret;

const SERVICE: &str = "Tandem";

/// Long enough for a human to find the keychain's question and type a password.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// What we need of a keychain. The tests have their own, because they may not touch the one of the system.
pub trait Keychain: Send + 'static {
    /// Replaces what is there.
    fn save(&self, account: &str, password: &Secret) -> Result<(), Fault>;
    /// `None` if it works and has nothing.
    fn find(&self, account: &str) -> Result<Option<Secret>, Fault>;
    /// Fine if it works and has nothing.
    fn remove(&self, account: &str) -> Result<(), Fault>;
}

/// For the log. Everybody else only learns that it refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No keychain service runs here.
    Missing,
    /// It stayed locked, or the human said no.
    NoAccess,
    /// No answer in time.
    Silent,
    Other,
}

pub struct SystemKeychain;

impl SystemKeychain {
    fn entry(account: &str) -> Result<keyring::Entry, Fault> {
        keyring::Entry::new(SERVICE, account).map_err(Fault::from)
    }
}

impl Keychain for SystemKeychain {
    fn save(&self, account: &str, password: &Secret) -> Result<(), Fault> {
        Self::entry(account)?
            .set_password(password.expose())
            .map_err(Fault::from)
    }

    fn find(&self, account: &str) -> Result<Option<Secret>, Fault> {
        match Self::entry(account)?.get_password() {
            Ok(password) => Ok(Some(Secret::new(password))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn remove(&self, account: &str) -> Result<(), Fault> {
        match Self::entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

/// Only the kind is kept: `BadEncoding` and `BadDataFormat` hold the password itself and print it.
impl From<keyring::Error> for Fault {
    fn from(error: keyring::Error) -> Self {
        match error {
            keyring::Error::NoDefaultStore => Self::Missing,
            keyring::Error::NoStorageAccess(_) => Self::NoAccess,
            _ => Self::Other,
        }
    }
}

type Work = Box<dyn FnOnce(&dyn Keychain) + Send>;

/// A keychain can wait for a human for ever, and its calls cannot be cancelled. So they happen on a thread of their own,
/// one after the other, and a caller gives up after a while.
///
/// If the caller gives up while the keychain is at work on its password, that may still be saved afterwards. Then the
/// keychain has more than we claim.
pub struct KeychainThread {
    work: Sender<Work>,
    patience: Duration,
}

impl KeychainThread {
    /// The thread ends with this value, or with the process if the keychain never answers.
    pub fn start(keychain: impl Keychain, patience: Duration) -> Self {
        let (work, waiting) = channel::<Work>();
        // If there is no thread, every call is an error.
        let _ = thread::Builder::new()
            .name("keychain".to_owned())
            .spawn(move || waiting.iter().for_each(|work| work(&keychain)));
        Self { work, patience }
    }

    pub fn save(&self, account: String, password: Secret) -> Result<(), Fault> {
        self.ask(move |keychain| keychain.save(&account, &password))
    }

    pub fn find(&self, account: String) -> Result<Option<Secret>, Fault> {
        self.ask(move |keychain| keychain.find(&account))
    }

    pub fn remove(&self, account: String) -> Result<(), Fault> {
        self.ask(move |keychain| keychain.remove(&account))
    }

    fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&dyn Keychain) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Fault> {
        let (sender, answer) = sync_channel(1);
        let end = Instant::now() + self.patience;
        let work = move |keychain: &dyn Keychain| {
            // Nobody waits for it after that, and it could make the keychain ask the human once more.
            if Instant::now() < end {
                let _ = sender.send(question(keychain));
            }
        };
        self.work.send(Box::new(work)).map_err(|_| Fault::Other)?;
        match answer.recv_timeout(self.patience) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => Err(Fault::Silent),
            Err(RecvTimeoutError::Disconnected) => Err(Fault::Other),
        }
    }
}
