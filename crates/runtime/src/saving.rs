//! Saves tabs and layout while the human goes on typing, and what they decide about agents.
//!
//! Each state holds everything, so only the newest one matters. The pause is counted from the first change that is not
//! saved. Counted from the last one, somebody who never stops typing would never be saved.

use std::future::{Future, pending};
use std::mem::take;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tandem_core::{Command, StorageState, StoreError, StoredAgents, StoredWorkspace, WorkspaceId};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until};

use crate::answers::Reply;
use crate::guard::blocking;
use crate::runtime::DataStore;

/// After an error. Seldom enough for a disk that is in trouble, and soon enough for a human who has just made room.
const AGAIN: Duration = Duration::from_secs(5);

/// A disk that says nothing for this long counts as one that does not work, until it answers.
const PATIENCE: Duration = Duration::from_secs(5);

/// A state that is saved as a whole.
pub(crate) trait Saved: Send + Sync + 'static {
    /// For the log.
    const WHAT: &str;
    /// How long a change waits for more.
    const PAUSE: Duration;
    /// Whether to find out at the start if saving works, before there is anything to save.
    const TRIED_AT_START: bool;

    fn save(&self, before: Option<&Self>, to: &dyn DataStore) -> Result<(), StoreError>;

    /// Changes nothing and says whether saving works.
    fn try_saving(to: &dyn DataStore) -> Result<(), StoreError>;

    fn tell(state: StorageState) -> Command;

    /// Says that the disk has this one now, if the workspace wants to know.
    fn is_saved(this: Arc<Self>) -> Option<Command>;

    /// Right after an error, and it may block too: looks what is there now, if the workspace wants to know.
    fn is_not_saved(this: &Arc<Self>, before: Option<&Self>, on: &dyn DataStore)
    -> Option<Command>;
}

impl Saved for StoredWorkspace {
    const WHAT: &str = "the tabs";
    const PAUSE: Duration = Duration::from_millis(500);
    /// To know it before the human has typed the first word.
    const TRIED_AT_START: bool = true;

    fn save(&self, before: Option<&Self>, to: &dyn DataStore) -> Result<(), StoreError> {
        to.save_workspace(self, before)
    }

    fn try_saving(to: &dyn DataStore) -> Result<(), StoreError> {
        let nothing = Self::empty(WorkspaceId::FIRST);
        to.save_workspace(&nothing, Some(&nothing))
    }

    fn tell(state: StorageState) -> Command {
        Command::StorageChanged(state)
    }

    fn is_saved(_: Arc<Self>) -> Option<Command> {
        None
    }

    fn is_not_saved(_: &Arc<Self>, _: Option<&Self>, _: &dyn DataStore) -> Option<Command> {
        None
    }
}

/// An agent that was revoked comes back if the program ends before this is saved. So nothing waits here.
impl Saved for StoredAgents {
    const WHAT: &str = "the rules for agents";
    const PAUSE: Duration = Duration::ZERO;
    const TRIED_AT_START: bool = false;

    fn save(&self, before: Option<&Self>, to: &dyn DataStore) -> Result<(), StoreError> {
        to.save_agents(self, before)
    }

    fn try_saving(to: &dyn DataStore) -> Result<(), StoreError> {
        let nothing = Self::default();
        to.save_agents(&nothing, Some(&nothing))
    }

    fn tell(state: StorageState) -> Command {
        Command::AgentStorageChanged(state)
    }

    /// The very one that it sent, so that it finds it again without comparing all of it.
    fn is_saved(this: Arc<Self>) -> Option<Command> {
        Some(Command::AgentsSaved(this))
    }

    fn is_not_saved(
        this: &Arc<Self>,
        before: Option<&Self>,
        on: &dyn DataStore,
    ) -> Option<Command> {
        // Without an answer everything that could be there stays possible.
        let mut there = on.agents().ok()?;
        // What is equal is the same again, or the thread of the interface would compare thousands of columns.
        for (id, policy) in &mut there.policies {
            let known = [Some(&**this), before].into_iter().flatten();
            let mut known = known.filter_map(|known| known.policies.get(id));
            if let Some(known) = known.find(|known| *known == policy) {
                *policy = known.clone();
            }
        }
        Some(Command::AgentsNotSaved {
            tried: this.clone(),
            there: there.into(),
        })
    }
}

pub(crate) enum Ask<T> {
    Save(Arc<T>),
    /// At once, and then answer what came of it.
    TryAgain(oneshot::Sender<StorageState>),
}

/// What the file held after the last time that saving worked. `None` if it has not worked since the start.
pub(crate) type OnDisk<T> = Option<Arc<T>>;

/// There is one workspace until TAB-5. Two would need one of these each, because only the newest state is kept here.
pub(crate) struct Saving<T> {
    store: Arc<dyn DataStore>,
    newest: Option<Arc<T>>,
    /// What the file holds. `None` if that is not known, as at the start and after an error.
    stored: Option<Arc<T>>,
    /// The same for the interface, if it wants to know it, and an error takes nothing back: it changes nothing in the
    /// file.
    on_disk: Option<watch::Sender<OnDisk<T>>>,
    /// Whether something else can be saved that the interface does not tell apart from this. Told from here too, or "it
    /// works" of the one would hide the trouble of the other.
    beside: watch::Receiver<StorageState>,
    /// When to save next.
    due: Option<Instant>,
    /// Those who get their answer from the next try, or when patience with this one ends.
    waiting: Vec<oneshot::Sender<StorageState>>,
    running: Option<Save<T>>,
    state: StorageState,
    /// What the interface knows.
    told: StorageState,
    /// What the interface does not know yet of the newest try: that it was saved, or what is there instead.
    untold: Option<Command>,
}

/// An error, and what to tell about it.
type Ended = Result<(), (StoreError, Option<Box<Command>>)>;

struct Save<T> {
    work: Pin<Box<dyn Future<Output = Ended> + Send>>,
    /// `None` if it only asks whether saving works.
    of: Option<Arc<T>>,
    waiting: Vec<oneshot::Sender<StorageState>>,
    /// When patience ends, or `None` if it has.
    late: Option<Instant>,
}

impl<T: Saved> Saving<T> {
    pub fn new(
        store: Arc<dyn DataStore>,
        on_disk: Option<watch::Sender<OnDisk<T>>>,
        beside: Option<watch::Receiver<StorageState>>,
    ) -> Self {
        let nothing = || watch::channel(StorageState::Works).1;
        Self {
            store,
            beside: beside.unwrap_or_else(nothing),
            newest: None,
            stored: None,
            on_disk,
            due: T::TRIED_AT_START.then(Instant::now),
            waiting: Vec::new(),
            running: None,
            state: StorageState::default(),
            told: StorageState::default(),
            untold: None,
        }
    }

    /// Ends when nobody can ask any more and the newest state was saved, or was tried once more. What comes of that last
    /// one is for the log: nobody can do anything about it then.
    pub async fn work(mut self, mut asked: UnboundedReceiver<Ask<T>>, reply: Reply) {
        let mut open = true;
        let mut beside = self.beside.clone();
        while open || self.running.is_some() || self.due.is_some() {
            let due = self.due.filter(|_| self.running.is_none());
            let late = self.running.as_ref().and_then(|save| save.late);
            tokio::select! {
                ask = asked.recv(), if open => match ask {
                    Some(Ask::Save(now)) => {
                        self.newest = Some(now);
                        let due = Instant::now() + T::PAUSE;
                        if T::PAUSE.is_zero() {
                            // Also soon after an error: until then, what was taken back would be named as not saved.
                            self.due = Some(due);
                        } else {
                            self.due.get_or_insert(due);
                        }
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
                // Looks again whether there are news. An error means that nothing else comes from there.
                Ok(()) = beside.changed() => {}
                // Not by waiting for it: an interface that does not listen must not keep a text from the disk.
                room = reply.room(), if self.has_news() => {
                    // What was saved comes first: "it works again" is the end of what could still come back.
                    let news = self.untold.take().unwrap_or_else(|| {
                        self.told = self.state_of_both();
                        T::tell(self.told)
                    });
                    if let Some(room) = room {
                        room.send(reply.envelope(news));
                    }
                }
            }
        }
        if self.is_unsaved() {
            tracing::error!("the last changes of {} were not saved", T::WHAT);
        }
    }

    fn is_unsaved(&self) -> bool {
        match (&self.newest, &self.stored) {
            (Some(newest), Some(stored)) => !Arc::ptr_eq(newest, stored),
            (newest, None) => newest.is_some(),
            (None, Some(_)) => false,
        }
    }

    fn has_news(&self) -> bool {
        self.untold.is_some() || self.told != self.state_of_both()
    }

    fn state_of_both(&self) -> StorageState {
        match self.state {
            StorageState::Works => *self.beside.borrow(),
            trouble => trouble,
        }
    }

    fn try_again(&mut self, answer: oneshot::Sender<StorageState>) {
        if !T::TRIED_AT_START && !self.is_unsaved() {
            // Nobody has asked for more than that.
            let _ = answer.send(self.state);
        } else if self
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
            Some(now) => now.save(before.as_deref(), &*store).map_err(|error| {
                let there = T::is_not_saved(now, before.as_deref(), &*store);
                (error, there.map(Box::new))
            }),
            None => T::try_saving(&*store).map_err(|error| (error, None)),
        });
        self.running = Some(Save {
            // Only the log knows where it panicked.
            work: Box::pin(async { work.await.unwrap_or(Err((StoreError::NotWritable, None))) }),
            of,
            waiting: take(&mut self.waiting),
            late: Some(Instant::now() + PATIENCE),
        });
    }

    fn ended(&mut self, saved: Ended, open: bool) {
        let Some(Save { of, waiting, .. }) = self.running.take() else {
            return;
        };
        match saved {
            Ok(()) => {
                self.state = StorageState::Works;
                if let Some(saved) = of {
                    if let Some(on_disk) = &self.on_disk {
                        on_disk.send_replace(Some(saved.clone()));
                    }
                    self.untold = T::is_saved(saved.clone());
                    self.stored = Some(saved);
                }
                if !self.is_unsaved() && self.waiting.is_empty() {
                    self.due = None;
                }
            }
            Err((error, there)) => {
                self.untold = there.map(|there| *there).or(self.untold.take());
                if self.state != StorageState::NotSaved(error) {
                    tracing::warn!(%error, "{} were not saved", T::WHAT);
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

async fn end<T>(running: &mut Option<Save<T>>) -> Ended {
    match running {
        Some(save) => save.work.as_mut().await,
        None => pending().await,
    }
}
