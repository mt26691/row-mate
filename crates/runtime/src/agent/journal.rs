//! Writes down what agents ask for and what they get. What the log does not take is not done, and not answered.
//!
//! After an error nothing is tried for an agent until a line has gone through: the one that failed, which says something
//! true either way. So the human is told once, and agents go on by themselves when the disk works again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use tandem_core::{
    AuditEntry, AuditLog, CallId, Conclusion, Decision, Reason, StorageState, StoreError,
};
use tokio::sync::{Mutex as Turn, watch};
use tokio::time::{Instant, sleep, timeout, timeout_at};

use crate::guard::{Broke, blocking};

/// A disk that says nothing for this long counts as one that does not work.†
const PATIENCE: Duration = Duration::from_secs(5);

/// After an error, as for everything else that is saved.
pub(super) const AGAIN: Duration = Duration::from_secs(5);

/// It does not keep the store. At the end that has to be let go, and agents can hold on to this.
#[derive(Clone)]
pub(crate) struct Journal(Arc<Shared>);

struct Shared {
    log: Weak<dyn AuditLog>,
    /// One line at a time, so that a disk that hangs takes one thread and not one for each call.
    turn: Arc<Turn<()>>,
    failed: Mutex<Option<Line>>,
    state: watch::Sender<StorageState>,
    is_closed: AtomicBool,
}

#[derive(Clone)]
enum Line {
    Call(AuditEntry),
    Answer(CallId, Conclusion),
}

/// The log has not taken it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotWritten {
    /// It is the one that is tried again until it goes through.
    Kept,
    /// Nobody has tried, and nobody will.
    Lost,
}

impl Journal {
    pub fn new(log: Weak<dyn AuditLog>) -> Self {
        Self(Arc::new(Shared {
            log,
            turn: Arc::default(),
            failed: Mutex::default(),
            state: watch::Sender::new(StorageState::Works),
            is_closed: AtomicBool::new(false),
        }))
    }

    /// Whether the log takes anything. For whoever tells the human.
    pub fn state(&self) -> watch::Receiver<StorageState> {
        self.0.state.subscribe()
    }

    /// Returns when the log takes something.
    pub async fn works(&self) {
        let mut state = self.state();
        // It is this that could say that nothing comes any more, and it is here.
        let _ = state.wait_for(|state| *state == StorageState::Works).await;
    }

    /// Returns when it is on the disk.
    pub async fn record(&self, entry: AuditEntry) -> Result<CallId, NotWritten> {
        let why = match entry.decision {
            // It stands for many, and the log has to say so.
            Decision::Refused(Reason::TooManyCalls { times }) => Reason::TooManyCalls { times },
            _ => Reason::Stopped,
        };
        let refused = Line::Call(AuditEntry {
            decision: Decision::Refused(why),
            ..entry.clone()
        });
        self.write(refused, move |log| log.record(&entry)).await
    }

    /// The same for what became of a call.
    pub async fn conclude(&self, call: CallId, end: Conclusion) -> Result<(), NotWritten> {
        let kept_back = Conclusion {
            decision: match &end.decision {
                // It was done all the same, and the log must not hide that.
                Decision::Allowed { .. } | Decision::NotAnswered => Decision::NotAnswered,
                Decision::Refused(why) => Decision::Refused(why.clone()),
            },
            ..end.clone()
        };
        let kept_back = Line::Answer(call, kept_back);
        self.write(kept_back, move |log| log.conclude(call, &end))
            .await
    }

    /// If it fails, `or_else` is true, and is what the next try writes.
    async fn write<T: Send + 'static>(
        &self,
        or_else: Line,
        write: impl FnOnce(&dyn AuditLog) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, NotWritten> {
        let until = Instant::now() + PATIENCE;
        self.is_well()?;
        // Whoever has the turn reports what is wrong, if it does not get done.
        let turn = timeout_at(until, self.0.turn.clone().lock_owned()).await;
        let turn = turn.map_err(|_| NotWritten::Lost)?;
        self.is_well()?;
        let log = self.0.log.upgrade().ok_or(NotWritten::Lost)?;
        let work = blocking(move || {
            // Until the end of the work, also if nobody waits for it any more.
            let _turn = turn;
            write(&*log)
        });
        let why = match timeout_at(until, work).await {
            Ok(Ok(Ok(written))) => return Ok(written),
            Ok(Ok(Err(why))) => why,
            Ok(Err(Broke)) => StoreError::NotWritable,
            Err(_) => {
                tracing::warn!("the disk does not answer");
                StoreError::NotWritable
            }
        };
        tracing::warn!(error = %why, "what an agent does was not written down");
        *self.failed() = Some(or_else);
        self.0.state.send_replace(StorageState::NotSaved(why));
        Err(NotWritten::Kept)
    }

    /// For a human who has made room. Does nothing if nothing is wrong.
    pub async fn try_again(&self) -> StorageState {
        let until = Instant::now() + PATIENCE;
        let turn = timeout_at(until, self.0.turn.clone().lock_owned()).await;
        let failed = self.failed().clone().filter(|_| !self.is_closed());
        let log = self.0.log.upgrade();
        if let (Ok(turn), Some(line), Some(log)) = (turn, failed, log) {
            let journal = self.clone();
            let work = blocking(move || {
                let _turn = turn;
                let written = match &line {
                    Line::Call(entry) => log.record(entry).map(drop),
                    Line::Answer(call, end) => log.conclude(*call, end),
                };
                journal.has_tried(written);
            });
            // What comes of it is written down where everybody looks, also if it comes later.
            let _ = timeout_at(until, work).await;
        }
        *self.0.state.borrow()
    }

    fn has_tried(&self, written: Result<(), StoreError>) {
        let state = match written {
            Ok(()) => {
                *self.failed() = None;
                StorageState::Works
            }
            Err(why) => StorageState::NotSaved(why),
        };
        self.0.state.send_replace(state);
    }

    /// Ends with the runtime, whoever still holds this.
    pub async fn keep_trying(self, mut closing: watch::Receiver<bool>) {
        let mut state = self.state();
        let keep_trying = async {
            // It is this that could say that nothing comes any more, and it is here.
            while state
                .wait_for(|state| *state != StorageState::Works)
                .await
                .is_ok()
            {
                sleep(AGAIN).await;
                self.try_again().await;
            }
        };
        tokio::select! {
            () = keep_trying => {}
            _ = closing.wait_for(|closing| *closing) => {}
        }
    }

    fn is_well(&self) -> Result<(), NotWritten> {
        let is_well = self.failed().is_none() && !self.is_closed();
        is_well.then_some(()).ok_or(NotWritten::Lost)
    }

    pub fn is_closed(&self) -> bool {
        self.0.is_closed.load(Ordering::SeqCst)
    }

    /// Returns when nobody writes any more, so that the store can be let go. A disk that does not answer is not waited for
    /// longer than that.
    pub async fn close(&self) {
        self.0.is_closed.store(true, Ordering::SeqCst);
        let _ = timeout(PATIENCE, self.0.turn.lock()).await;
    }

    fn failed(&self) -> MutexGuard<'_, Option<Line>> {
        let failed = self.0.failed.lock();
        failed.unwrap_or_else(PoisonError::into_inner)
    }
}
