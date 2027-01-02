//! Saves tabs and layout while the human goes on typing.
//!
//! Each state holds everything, so only the newest one matters. The pause is counted from the first change that is not
//! saved. Counted from the last one, somebody who never stops typing would never be saved.

use std::future::{Future, pending};
use std::mem::take;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tandem_core::{
    Command, StorageState, StoreError, StoredWorkspace, WorkspaceId, WorkspaceStore,
};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until};

use crate::answers::Reply;
use crate::guard::blocking;

/// How long a change waits for more.
const PAUSE: Duration = Duration::from_millis(500);

/// After an error. Seldom enough for a disk that is in trouble, and soon enough for a human who has just made room.
const AGAIN: Duration = Duration::from_secs(5);

/// A disk that says nothing for this long counts as one that does not work, until it answers.
const PATIENCE: Duration = Duration::from_secs(5);

pub(crate) enum Ask {
    Save(Arc<StoredWorkspace>),
    /// At once, and then answer what came of it.
    TryAgain(oneshot::Sender<StorageState>),
}

/// What the file held after the last time that saving worked. `None` if it has not worked since the start.
pub(crate) type OnDisk = Option<Arc<StoredWorkspace>>;

/// There is one workspace until TAB-5. Two would need one of these each, because only the newest state is kept here.
pub(crate) struct Saving {
    store: Arc<dyn WorkspaceStore>,
    newest: Option<Arc<StoredWorkspace>>,
    /// What the file holds. `None` if that is not known, as at the start and after an error.
    stored: Option<Arc<StoredWorkspace>>,
    /// The same for the interface, and an error takes nothing back: it changes nothing in the file.
    on_disk: watch::Sender<OnDisk>,
    /// When to save next.
    due: Option<Instant>,
    /// Those who get their answer from the next try, or when patience with this one ends.
    waiting: Vec<oneshot::Sender<StorageState>>,
    running: Option<Save>,
    state: StorageState,
    /// What the interface knows.
    told: StorageState,
}

struct Save {
    work: Pin<Box<dyn Future<Output = Result<(), StoreError>> + Send>>,
    /// `None` if it only asks whether saving works.
    of: Option<Arc<StoredWorkspace>>,
    waiting: Vec<oneshot::Sender<StorageState>>,
    /// When patience ends, or `None` if it has.
    late: Option<Instant>,
}

impl Saving {
    pub fn new(store: Arc<dyn WorkspaceStore>, on_disk: watch::Sender<OnDisk>) -> Self {
        Self {
            store,
            newest: None,
            stored: None,
            on_disk,
            // To know it before the human has typed the first word.
            due: Some(Instant::now()),
            waiting: Vec::new(),
            running: None,
            state: StorageState::default(),
            told: StorageState::default(),
        }
    }

    /// Ends when nobody can ask any more and the newest state was saved, or was tried once more. What comes of that last
    /// one is for the log: nobody can do anything about it then.
    pub async fn work(mut self, mut asked: UnboundedReceiver<Ask>, reply: Reply) {
        let mut open = true;
        while open || self.running.is_some() || self.due.is_some() {
            let due = self.due.filter(|_| self.running.is_none());
            let late = self.running.as_ref().and_then(|save| save.late);
            tokio::select! {
                ask = asked.recv(), if open => match ask {
                    Some(Ask::Save(now)) => {
                        self.newest = Some(now);
                        self.due.get_or_insert_with(|| Instant::now() + PAUSE);
                    }
                    Some(Ask::TryAgain(answer)) => self.try_again(answer),
                    None => {
                        open = false;
                        self.due = self.is_unsaved().then(Instant::now);
                    }
                },
                () = until(due) => self.start(),
                saved = end(&mut self.running) => self.ended(saved, open),
                () = until(late) => self.is_late(),
                // Not by waiting for it: an interface that does not listen must not keep a text from the disk.
                room = reply.room(), if self.told != self.state => {
                    if let Some(room) = room {
                        room.send(reply.envelope(Command::StorageChanged(self.state)));
                    }
                    self.told = self.state;
                }
            }
        }
        if self.is_unsaved() {
            tracing::error!("the last changes of the tabs were not saved");
        }
    }

    fn is_unsaved(&self) -> bool {
        match (&self.newest, &self.stored) {
            (Some(newest), Some(stored)) => !Arc::ptr_eq(newest, stored),
            (newest, None) => newest.is_some(),
            (None, Some(_)) => false,
        }
    }

    fn try_again(&mut self, answer: oneshot::Sender<StorageState>) {
        if self
            .running
            .as_ref()
            .is_some_and(|save| save.late.is_none())
        {
            // No second try can begin before this one ends, and the human should not wait for that.
            let _ = answer.send(self.state);
        } else {
            self.waiting.push(answer);
            self.due = Some(Instant::now());
        }
    }

    fn start(&mut self) {
        self.due = None;
        let (now, before) = (self.newest.clone(), self.stored.clone());
        let (of, store) = (now.clone(), self.store.clone());
        let work = blocking(move || match &now {
            Some(now) => store.save_workspace(now, before.as_deref()),
            None => {
                let nothing = StoredWorkspace::empty(WorkspaceId::FIRST);
                store.save_workspace(&nothing, Some(&nothing))
            }
        });
        self.running = Some(Save {
            // Only the log knows where it panicked.
            work: Box::pin(async { work.await.unwrap_or(Err(StoreError::NotWritable)) }),
            of,
            waiting: take(&mut self.waiting),
            late: Some(Instant::now() + PATIENCE),
        });
    }

    fn ended(&mut self, saved: Result<(), StoreError>, open: bool) {
        let Some(Save { of, waiting, .. }) = self.running.take() else {
            return;
        };
        match saved {
            Ok(()) => {
                self.state = StorageState::Works;
                if of.is_some() {
                    self.on_disk.send_replace(of.clone());
                }
                self.stored = of.or(self.stored.take());
                if !self.is_unsaved() && self.waiting.is_empty() {
                    self.due = None;
                }
            }
            Err(error) => {
                if self.state != StorageState::NotSaved(error) {
                    tracing::warn!(%error, "the tabs were not saved");
                }
                self.state = StorageState::NotSaved(error);
                // Nothing should have changed. But if that is why it failed, the next try has to look.
                self.stored = None;
                if open && self.waiting.is_empty() {
                    self.due = Some(Instant::now() + AGAIN);
                }
            }
        }
        self.answer(waiting);
    }

    fn is_late(&mut self) {
        let Some(save) = &mut self.running else {
            return;
        };
        save.late = None;
        let mut waiting = take(&mut save.waiting);
        // The next try cannot begin either.
        waiting.append(&mut self.waiting);
        tracing::warn!("the disk does not answer");
        self.state = StorageState::NotSaved(StoreError::NotWritable);
        self.answer(waiting);
    }

    fn answer(&self, waiting: Vec<oneshot::Sender<StorageState>>) {
        for answer in waiting {
            let _ = answer.send(self.state);
        }
    }
}

async fn until(moment: Option<Instant>) {
    match moment {
        Some(moment) => sleep_until(moment).await,
        None => pending().await,
    }
}

async fn end(running: &mut Option<Save>) -> Result<(), StoreError> {
    match running {
        Some(save) => save.work.as_mut().await,
        None => pending().await,
    }
}
