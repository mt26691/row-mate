//! The way through, for every call the same. The order of its steps is what counts, and each has a test that fails without
//! it or in another place.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tandem_core::{
    AuditEntry, CallId, Client, Conclusion, DecidedBy, Decision, Hidden, NameRule, Noted, Reason,
    Request, Secret, SharedTab, Snapshot, SourceId,
};
use tandem_policy::text_for_agent;
use tokio::runtime::Handle;
use tokio::sync::{Mutex as Turn, Semaphore, watch};
use tokio::time::{Instant, sleep_until, timeout_at};

use super::answer::{Done, length_in_json};
use super::ground::{Ground, known, nobody, not_paused};
use super::journal::{Journal, NotWritten};
use super::limits::Limits;
use super::seen::Seen;
use super::{AgentError, Answer, Call, Shared, Visitor, token};
use crate::guard::{Broke, blocking};

/// For the work of one call, also if it has to wait for its turn or is done again.†
const DEADLINE: Duration = Duration::from_secs(5);

/// All agents together compute on so many threads, and the others stay free for the human.†
const AT_WORK: usize = 2;

/// An answer is made anew when the human changes what it stands on. Nobody does that all the time.
const TRIES: usize = 3;

/// Names in one call, and the bytes of everything that an agent has written in it, as they stand in JSON.† The log keeps
/// the beginning, see [`Noted`].
const MOST_NAMES: usize = 50;
const MOST_TEXT: usize = 2_000;

/// What is done for a call that came through, on a thread that it may keep for a while. At the given moment nobody waits for
/// it any more, and it has to end: until then the thread is taken.
pub(super) type Work =
    dyn Fn(&Ground, &Visitor, &Call, Instant) -> Result<Done, Reason> + Send + Sync;

pub(super) struct Door {
    pub on: Handle,
    pub shared: watch::Receiver<Shared>,
    pub journal: Journal,
    pub seen: Seen,
    pub work: Box<Work>,
    limits: Limits,
    at_work: Arc<Semaphore>,
}

impl Door {
    pub fn new(
        on: Handle,
        shared: watch::Receiver<Shared>,
        journal: Journal,
        seen: Seen,
        work: Box<Work>,
    ) -> Self {
        Self {
            on,
            shared,
            journal,
            seen,
            work,
            limits: Limits::default(),
            at_work: Arc::new(Semaphore::new(AT_WORK)),
        }
    }

    pub fn identify(&self, token: &Secret) -> Result<Visitor, Reason> {
        let snapshot = self.snapshot()?;
        let token = token::hash(token);
        let Some(client) = snapshot.client_with(&token) else {
            let why = nobody(&snapshot);
            if why == Reason::UnknownClient {
                self.seen.stranger();
            }
            return Err(why);
        };
        self.seen.client(client, token);
        Ok(Visitor { client, token })
    }

    pub async fn pass(self: Arc<Self>, visitor: Visitor, call: Call) -> Result<Answer, AgentError> {
        let began = Instant::now();
        let snapshot = self.snapshot()?;
        let client = known(&snapshot, &visitor)?;
        // While agents are paused or stopped their calls count too, or the log would be full of them.
        let place = self.limits.enter(client.id);
        let paused = not_paused(&snapshot);
        let place = match place {
            Ok(place) => place,
            Err(over) => {
                if let Some(until) = over.counted_until {
                    let entry = entry(client, &call, &snapshot);
                    self.refuse_many(entry, until).await?;
                }
                paused?;
                return Err(AgentError::too_many(over.wait));
            }
        };
        let entry = entry(client, &call, &snapshot);
        if let Err(why) = paused {
            return Err(self.refuse(entry, why).await);
        }
        if asks_too_much(&call) {
            return Err(self.refuse(entry, Reason::AsksTooMuch).await);
        }
        let ground = match Ground::of(snapshot, &visitor, &call) {
            Ok(ground) => ground,
            Err(why) => return Err(self.refuse(entry, why).await),
        };
        let written = self.journal.record(entry).await?;
        let call = Arc::new(call);
        let (me, turn) = (&visitor, &place.turn);
        let end = self.answer(ground, me, turn, &call, written, began).await;
        let why = match end {
            Ok(answer) => return Ok(answer),
            Err(End::NotWritten) => return Err(Reason::Stopped.into()),
            // The log goes on saying that nobody knows what was done.
            Err(End::Broken) => return Err(Reason::Broken.into()),
            Err(End::Refused(why)) => why,
        };
        let refused = Decision::Refused(why.clone());
        self.conclude(written, refused, began).await?;
        Err(why.into())
    }

    async fn answer(
        self: &Arc<Self>,
        mut ground: Ground,
        visitor: &Visitor,
        turn: &Arc<Turn<()>>,
        call: &Arc<Call>,
        written: CallId,
        began: Instant,
    ) -> Result<Answer, End> {
        let until = Instant::now() + DEADLINE;
        for _ in 0..TRIES {
            let ground_now = Arc::new(ground);
            let done = tokio::select! {
                biased;
                changed = self.changed(&ground_now, visitor, call) => {
                    ground = changed?;
                    continue;
                }
                done = self.work(ground_now.clone(), visitor, turn, call, until) => done?,
            };
            let allowed = Decision::Allowed {
                by: DecidedBy::Rules,
                sent: done.sent,
            };
            self.conclude(written, allowed, began).await?;
            // The disk has taken its time, and the human may have closed what this is about.
            match self.still(&ground_now, visitor, call)? {
                None => return Ok(done.answer),
                Some(changed) => ground = changed,
            }
        }
        Err(Reason::TookTooLong.into())
    }

    /// Returns when the answer cannot leave any more, or has to be made for something else.
    async fn changed(
        &self,
        ground: &Ground,
        visitor: &Visitor,
        call: &Call,
    ) -> Result<Ground, Reason> {
        let mut shared = self.shared.clone();
        loop {
            if let Some(changed) = self.still(ground, visitor, call)? {
                return Ok(changed);
            }
            if shared.changed().await.is_err() {
                return Err(Reason::Stopped);
            }
        }
    }

    fn still(
        &self,
        ground: &Ground,
        visitor: &Visitor,
        call: &Call,
    ) -> Result<Option<Ground>, Reason> {
        ground.now(self.snapshot()?, visitor, call)
    }

    async fn work(
        self: &Arc<Self>,
        ground: Arc<Ground>,
        visitor: &Visitor,
        turn: &Arc<Turn<()>>,
        call: &Arc<Call>,
        until: Instant,
    ) -> Result<Done, End> {
        let late = |_| End::Refused(Reason::TookTooLong);
        // Its own calls come one after the other, and wait here. So it never stands twice in the line of all agents.
        let turn = timeout_at(until, turn.clone().lock_owned()).await;
        let turn = turn.map_err(late)?;
        let thread = timeout_at(until, self.at_work.clone().acquire_owned());
        let thread = thread.await.map_err(late)?;
        let (door, visitor, call) = (self.clone(), *visitor, call.clone());
        let work = blocking(move || {
            // Until the end of the work, also if nobody waits for it any more.
            let _taken = (turn, thread);
            (door.work)(&ground, &visitor, &call, until)
        });
        match timeout_at(until, work).await.map_err(late)? {
            Ok(done) => Ok(done?),
            Err(Broke) => Err(End::Broken),
        }
    }

    /// Says why, once that is in the log.
    async fn refuse(&self, entry: AuditEntry, why: Reason) -> AgentError {
        let decision = Decision::Refused(why.clone());
        let written = self.journal.record(AuditEntry { decision, ..entry }).await;
        match written {
            Ok(_) => why.into(),
            Err(not) => not.into(),
        }
    }

    /// Thousands of them have one entry together. It is written for the first one, and gets their number a minute later. If
    /// the log takes nothing then, the number waits for it.
    async fn refuse_many(&self, entry: AuditEntry, until: Instant) -> Result<(), AgentError> {
        let client = entry.client;
        let decision = |times| Decision::Refused(Reason::TooManyCalls { times });
        let entry = AuditEntry {
            decision: decision(1),
            ..entry
        };
        let written = self.journal.record(entry.clone()).await;
        let counted = u32::from(written != Err(NotWritten::Lost));
        let (limits, journal) = (self.limits.clone(), self.journal.clone());
        let mut shared = self.shared.clone();
        self.on.spawn(async move {
            tokio::select! {
                () = sleep_until(until) => {}
                () = is_over(&mut shared) => {}
            }
            let mut times = 0;
            loop {
                // A runtime that ends takes the number with it, and not the other way round.
                let is_last = tokio::select! {
                    biased;
                    () = is_over(&mut shared) => true,
                    () = journal.works() => false,
                };
                times += limits.counted(client);
                if times <= counted {
                    return;
                }
                let end = match written {
                    Ok(first) => {
                        let end = Conclusion {
                            class: None,
                            decision: decision(times),
                            took: Duration::ZERO,
                        };
                        journal.conclude(first, end).await
                    }
                    Err(_) => {
                        let others = AuditEntry {
                            decision: decision(times - counted),
                            ..entry.clone()
                        };
                        journal.record(others).await.map(drop)
                    }
                };
                if is_last || journal.is_closed() || end != Err(NotWritten::Lost) {
                    return;
                }
            }
        });
        written.map(drop).map_err(AgentError::from)
    }

    async fn conclude(
        &self,
        call: CallId,
        decision: Decision,
        began: Instant,
    ) -> Result<(), NotWritten> {
        let end = Conclusion {
            class: None,
            decision,
            took: began.elapsed(),
        };
        self.journal.conclude(call, end).await
    }

    fn snapshot(&self) -> Result<Arc<Snapshot>, Reason> {
        self.shared.borrow().clone().ok_or(Reason::Stopped)
    }
}

/// Why there is no answer after all.
enum End {
    Refused(Reason),
    NotWritten,
    Broken,
}

impl From<Reason> for End {
    fn from(why: Reason) -> Self {
        Self::Refused(why)
    }
}

impl From<NotWritten> for End {
    fn from(_: NotWritten) -> Self {
        Self::NotWritten
    }
}

/// It hears nothing else, whatever else there was to say: that would be something which the log does not know of.
impl From<NotWritten> for AgentError {
    fn from(_: NotWritten) -> Self {
        Reason::Stopped.into()
    }
}

/// When the interface is gone, and with it everything that an agent could see.
async fn is_over(shared: &mut watch::Receiver<Shared>) {
    while shared.borrow_and_update().is_some() {
        if shared.changed().await.is_err() {
            return;
        }
    }
}

fn asks_too_much(call: &Call) -> bool {
    let texts = texts(call);
    let length: usize = texts.iter().map(|text| length_in_json(text)).sum();
    texts.len() > MOST_NAMES || length > MOST_TEXT
}

/// What the agent has written itself.
fn texts(call: &Call) -> &[Hidden<String>] {
    match call {
        Call::SchemaSearch { text, .. } => std::slice::from_ref(text),
        Call::SchemaDescribe { names, .. } => names,
        Call::ResultRead { columns, .. } => columns,
        Call::WorkspaceContext | Call::SourcesList | Call::TabRead { .. } => &[],
    }
}

/// What the log says about a call before anything is done. Of a tab it has the name that the agent gets, if it may know of
/// the tab.
fn entry(client: &Client, call: &Call, snapshot: &Snapshot) -> AuditEntry {
    let noted = |texts: &[Hidden<String>], source: SourceId| {
        let source = snapshot.source(source);
        let names = source.map_or_else(NameRule::default, |source| source.masks().names().clone());
        let masked = texts.iter().map(|text| text_for_agent(text, &names));
        Noted::of(&masked.collect::<Vec<_>>())
    };
    let written = |source| match asks_too_much(call) {
        true => Noted::lengths(texts(call).iter().map(|text| text.as_str())),
        false => noted(texts(call), source),
    };
    let name = |tab: &SharedTab| {
        let name = tab.work.as_ref().ok()?.tab.whole_name()?;
        Some(noted(&[name], tab.source))
    };
    let (asked, source) = match call {
        Call::WorkspaceContext => (Request::WorkspaceContext, None),
        Call::SourcesList => (Request::SourcesList, None),
        Call::SchemaSearch { source, .. } => {
            let text = written(*source);
            (Request::SchemaSearch { text }, Some(*source))
        }
        Call::SchemaDescribe { source, .. } => {
            let names = written(*source);
            (Request::SchemaDescribe { names }, Some(*source))
        }
        Call::TabRead { tab, .. } => {
            let found = snapshot.tab(client.id, *tab).ok();
            let name = found.and_then(name);
            let asked = Request::TabRead { tab: *tab, name };
            (asked, found.map(|tab| tab.source))
        }
        Call::ResultRead { run, .. } => {
            let found = snapshot.run(client.id, *run).ok();
            let name = found.and_then(|(tab, _)| name(tab));
            let asked = Request::ResultRead { run: *run, name };
            (asked, found.map(|(_, run)| run.source()))
        }
    };
    AuditEntry {
        at: SystemTime::now().into(),
        client: client.id,
        name: client.name.clone(),
        asked,
        source,
        statement: None,
        class: None,
        decision: Decision::NotAnswered,
        took: Duration::ZERO,
    }
}

#[cfg(test)]
mod tests;
