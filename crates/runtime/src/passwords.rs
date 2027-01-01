use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tandem_core::{
    Command, ConnectCause, ConnectError, PasswordState, Secret, Source, SourceChange, SourceId,
    SourceStore,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

use crate::answers::Reply;
use crate::guard::blocking;

/// The passwords of this session. One that the human gives works at once, whatever the keychain says about it and
/// however long that takes.
pub(crate) struct Passwords {
    held: Arc<Held>,
    saving: UnboundedSender<Given>,
    store: Arc<dyn SourceStore>,
    reply: Reply,
}

/// The lock is taken for moments only, and never on the interface thread.
#[derive(Default)]
struct Held(Mutex<HashMap<SourceId, Given>>);

#[derive(Clone)]
struct Given {
    source: SourceId,
    password: Secret,
    /// Tells two passwords of one source apart.
    number: u64,
}

impl Passwords {
    /// The task ends after this value, once the keychain has answered for every password.
    pub fn new(store: Arc<dyn SourceStore>, reply: Reply) -> (Self, JoinHandle<()>) {
        let (saving, waiting) = mpsc::unbounded_channel();
        let held = Arc::new(Held::default());
        let task = save(store.clone(), held.clone(), waiting, reply.clone());
        let passwords = Self {
            held,
            saving,
            store,
            reply,
        };
        (passwords, tokio::spawn(task))
    }

    /// What comes of it is told as [`SourceChange::Password`].
    pub fn save(&self, source: SourceId, password: Secret) {
        let given = Given {
            source,
            password,
            number: self.reply.ids.next().number(),
        };
        self.held.lock().insert(source, given.clone());
        // The task listens for as long as this exists.
        let _ = self.saving.send(given);
    }

    /// For a new connection. `None` if we hold none, and then the connector looks for one itself.
    ///
    /// The keychain may wait for a human, so this can take a minute.
    pub async fn find(&self, source: &Source) -> Result<Option<Secret>, ConnectError> {
        let held = self.held.password(source.id);
        if held.is_some() || source.password != PasswordState::InKeychain {
            return Ok(held);
        }
        let (id, store) = (source.id, self.store.clone());
        let found = blocking(move || store.password(id)).await;
        // The human may have given one in the meantime.
        if let Some(held) = self.held.password(id) {
            return Ok(Some(held));
        }
        match found {
            Ok(Ok(Some(password))) => Ok(Some(password)),
            Ok(Ok(None)) => {
                // Somebody removed it there, and whoever looks at the source should know.
                self.reply
                    .send(password_is(id, PasswordState::NotGiven))
                    .await;
                Ok(None)
            }
            // Trying without one would end as "wrong password", and the human would look for the fault there.
            Ok(Err(_)) | Err(_) => Err(ConnectError {
                cause: ConnectCause::Other,
                code: None,
                message: "The keychain did not hand over the password of this source.".to_owned(),
            }),
        }
    }
}

impl Held {
    fn lock(&self) -> MutexGuard<'_, HashMap<SourceId, Given>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn password(&self, source: SourceId) -> Option<Secret> {
        self.lock().get(&source).map(|given| given.password.clone())
    }

    fn is_newest(&self, given: &Given) -> bool {
        self.lock()
            .get(&given.source)
            .is_some_and(|held| held.number == given.number)
    }
}

/// One after the other, because the last password of a source has to win.
async fn save(
    store: Arc<dyn SourceStore>,
    held: Arc<Held>,
    mut waiting: UnboundedReceiver<Given>,
    reply: Reply,
) {
    while let Some(given) = waiting.recv().await {
        let (store, wanted) = (store.clone(), given.clone());
        let saved = blocking(move || store.save_password(wanted.source, &wanted.password)).await;
        // Nobody asks about an older one any more, and its answer would be taken for that of the newer one.
        if held.is_newest(&given) {
            let state = match saved {
                Ok(Ok(())) => PasswordState::InKeychain,
                Ok(Err(_)) | Err(_) => PasswordState::OnlyThisSession,
            };
            reply.send(password_is(given.source, state)).await;
        }
    }
}

fn password_is(source: SourceId, state: PasswordState) -> Command {
    Command::SourceChanged {
        source,
        change: SourceChange::Password(state),
    }
}
