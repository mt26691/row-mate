//! What the sources contain, as far as somebody has read it. The tree, the search, the completion and the agents all
//! look at this, and none of them asks a server itself.
//!
//! Two things are apart here. What is known and wanted is in [`State`], under a lock that is held for moments only, so
//! the interface gets its answers at once. Reading is the work of one [`Reader`] for each source, with a session of its
//! own.

mod names;
mod reader;
mod search;
mod state;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tandem_connector_api::{CatalogScope, CatalogView, Schema, StatementClass};
use tandem_core::{Command, Reason, Run, RunEnd, SharedSource, Source, SourceId, TextRange};
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{Notify, Semaphore};
use tokio::time::{Instant, sleep};

pub use self::names::{Missing, Sought};
pub(crate) use self::reader::{Order, Reader};
pub(crate) use self::search::FoundColumn;
pub use self::search::{Found, FoundIn, Hit, Thing, Unread, WhyNot};
pub(crate) use self::state::Wish;
use self::state::{State, Why};

use crate::Pending;
use crate::answers::Reply;
use crate::effects::Work;
use crate::guard::blocking;
use crate::run::BETWEEN_REPORTS;

/// Long enough for the interface to take the new view instead. To free thousands of tables takes longer than a frame, so
/// it must not be the last one who holds them.
const LET_GO_AFTER: Duration = Duration::from_secs(1);

/// What is known about every source, and the place to ask for more. Clones are the same one.
///
/// No method waits. Whatever changes is told as [`CatalogChanged`](tandem_core::Command::CatalogChanged), at most 30
/// times a second for each source, and then [`Self::view`] has it. A reading that was asked for shows there at once, so
/// "still being read" is true from the moment of the click.
///
/// Nothing is read by itself, and a run reads nothing. Somebody has to [open](Self::open) a source or a schema. From
/// then on, what a statement in Tandem changes is read again, and so is what a statement did not find.
#[derive(Clone)]
pub struct Catalogs(Arc<Shared>);

/// What an agent gets of a search.
pub(crate) struct FoundForAgent {
    pub found: Found,
    pub columns: Vec<FoundColumn>,
    /// How many words of its text did not count, because there were too many.
    pub words_left_out: usize,
}

struct Shared {
    state: Mutex<State>,
    /// There is something to tell, or the runtime closes.
    news: Notify,
    on: Handle,
    /// One search at a time. Of those that wait, only the newest is still wanted.
    searching: Arc<Semaphore>,
}

impl Catalogs {
    pub(crate) fn new(on: &Handle, work: UnboundedSender<Work>) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(State::new(work)),
            news: Notify::new(),
            on: on.clone(),
            searching: Arc::new(Semaphore::new(1)),
        }))
    }

    /// All that is known now. Empty if the source leads to another database than the one that was read.
    pub fn view(&self, source: &Source) -> Arc<CatalogView> {
        self.look(|state| state.view(source))
    }

    /// For somebody who wants to see this, such as by unfolding it in the tree. Reads only what was never read: an old
    /// answer stays, and after an error the human decides.
    ///
    /// To open a source is to open [`CatalogScope::Schemas`]. That connects, so the human can be asked for a password.
    pub fn open(&self, source: &Arc<Source>, scope: CatalogScope) {
        self.change(|state| state.want(source, &scope, Why::Opened));
    }

    /// For "Read again" and "Try again". What was read stays until the new answer is complete, and after an error too.
    /// If this is being read already, that reading answers both.
    pub fn read_again(&self, source: &Arc<Source>, scope: CatalogScope) {
        self.change(|state| state.want(source, &scope, Why::Asked));
    }

    /// The same for the list of schemas and everything that was ever opened.
    pub fn read_all_again(&self, source: &Arc<Source>) {
        self.change(|state| state.want_all(source));
    }

    /// Looks for a name in everything that was read of these sources, and reads nothing. So each answer also says where
    /// it did not look. A source without an answer was not looked at, because Tandem itself has a fault or ends.
    ///
    /// Finds tables, views, functions and types whose names have every word of the text, in any order and without
    /// regard to capitals. `doi soat` finds `Đối soát`, and `đối` does not find `doi`. A table is also found by its
    /// partitions. `sales.ord` finds `orders` in the schema `Sales`. Columns are not searched, so it does not
    /// matter whether they were read. A text without words finds nothing.
    ///
    /// Drop the last answer before you ask for another one.
    pub fn search(&self, sources: &[Arc<Source>], text: &str) -> Pending<Vec<Found>> {
        let views = self.look(|state| {
            let views = sources.iter().map(|source| (source.id, state.view(source)));
            views.collect::<Vec<_>>()
        });
        let (text, searching) = (text.to_owned(), self.0.searching.clone());
        Pending::start(&self.0.on, Vec::new, async move {
            let turn = searching.acquire_owned().await;
            let found = blocking(move || {
                // Until the end of the work, also if nobody waits for it any more.
                let _turn = turn;
                let wanted = search::Wanted::by_human(&text);
                let found = views
                    .iter()
                    .map(|(source, view)| search::search(*source, view, &wanted));
                found.collect()
            });
            found.await.unwrap_or_default()
        })
    }

    /// The same for an agent, and its columns too. What is masked in a name is not found. The thread of the caller does the
    /// work, and the human never waits for it: their searches take their turns among themselves. At `until` it is not worth
    /// anything any more, so it ends.
    pub(crate) fn search_for_agent(
        &self,
        source: &SharedSource,
        text: &str,
        until: Instant,
    ) -> Result<FoundForAgent, Reason> {
        let view = self.look(|state| state.view_for_agent(source));
        let (wanted, words_left_out) =
            search::Wanted::by_agent(text, source.masks().names(), until);
        let found = search::search(source.id(), &view, &wanted);
        let columns = search::columns(&found, &wanted);
        if Instant::now() >= until {
            return Err(Reason::TookTooLong);
        }
        Ok(FoundForAgent {
            found,
            columns,
            words_left_out,
        })
    }

    /// The name that stands at the place of an error in its statement, and where else something has this name. For the
    /// sentence below "does not exist", so ask when nothing in [`Self::view`] is under way any more. `None` if there is
    /// no name at this place. Columns are not looked for, so it is no help if the server misses one of those.
    pub fn missing(
        &self,
        source: &Source,
        sought: Sought,
        statement: &str,
        at: usize,
    ) -> Option<Missing> {
        let view = self.view(source);
        let list = view.schemas.known.as_ref();
        let path: Vec<_> = list.map_or_else(Vec::new, |list| names::path(&list.content).collect());
        let known = view.contents.values().filter_map(|one| one.known.as_ref());
        let known: Vec<&Schema> = known.map(|known| &*known.content).collect();
        names::missing(sought, statement, at, &path, &known)
    }

    /// The source is another one now, or its name is. What was read from another database goes, and so does the
    /// connection to it.
    pub(crate) fn source_is(&self, source: &Arc<Source>) {
        let old = self.change(|state| state.source_is(source));
        self.let_go(old);
    }

    /// The connection to this source is not wanted any more: the password is another one. What is read now is read to its
    /// end, and what is known stays.
    pub(crate) fn hang_up(&self, source: SourceId) {
        self.look(|state| state.hang_up(source));
    }

    /// The source is gone. So is everything that was read, and the connection for it. It never comes back.
    pub(crate) fn forget(&self, source: SourceId) {
        let old = self.change(|state| state.forget(source));
        self.let_go(old);
    }

    /// For every run that was sent to a server, before anyone hears of its end: whoever then sees that something does not
    /// exist also sees that it is being looked for.
    pub(crate) fn after_run(&self, run: &AfterRun<'_>) {
        self.change(|state| state.after_run(run));
    }

    /// Nothing is read any more, and every reader ends.
    pub(crate) fn close(&self) {
        self.change(State::close);
    }

    /// Tells what has changed. Ends after [`Self::close`].
    pub(crate) async fn report(self, reply: Reply) {
        loop {
            let (changed, closed) = self.look(State::take_changed);
            let is_quiet = changed.is_empty();
            for source in changed {
                reply.send(Command::CatalogChanged { source }).await;
            }
            if closed {
                return;
            }
            if is_quiet {
                self.0.news.notified().await;
            } else {
                sleep(BETWEEN_REPORTS).await;
            }
        }
    }

    fn let_go(&self, old: Option<Arc<CatalogView>>) {
        self.0.on.spawn(async move {
            sleep(LET_GO_AFTER).await;
            drop(old);
        });
    }

    fn look<T>(&self, look: impl FnOnce(&mut State) -> T) -> T {
        look(&mut self.lock())
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let done = change(&mut self.lock());
        self.0.news.notify_one();
        done
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a run may have changed.
pub(crate) struct AfterRun<'a> {
    pub source: &'a Source,
    pub run: &'a Run,
    /// Where its statement stands in its text.
    pub place: TextRange,
    pub class: StatementClass,
    pub end: &'a RunEnd,
}
