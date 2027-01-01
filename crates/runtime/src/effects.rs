//! The task that takes the effects, in their order. It waits for nothing but the next one: what takes time happens in
//! tasks of its own.

use std::collections::HashMap;
use std::sync::Arc;

use tandem_core::{
    CancelReason, Command, Effect, RunId, Source, SourceChange, SourceId, SourceStore,
    StorageState, StoredSources, TabId,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::answers::Reply;
use crate::catalog::{Catalogs, Order as ReadingOrder, Reader, Wish};
use crate::connectors::Connectors;
use crate::guard::blocking;
use crate::passwords::Passwords;
use crate::results::{Memory, Rows, Store, report};
use crate::run::{Job, Order};
use crate::runtime::DataStore;
use crate::saving::{Ask, Saving};
use crate::sessions::Seat;

pub(crate) enum Work {
    /// With the place for the rows if it has some.
    Effect(Effect, Option<Arc<Rows>>),
    SaveAgain(oneshot::Sender<StorageState>),
    /// A part of the catalog of a source.
    Read(Wish),
}

pub(crate) struct Effects {
    reply: Reply,
    connectors: Arc<Connectors>,
    passwords: Arc<Passwords>,
    sources: UnboundedSender<Sources>,
    workspaces: UnboundedSender<Ask>,
    /// They write sources, passwords and tabs, report evictions and changes of the catalog, and end when nobody can send
    /// them any more.
    helpers: [JoinHandle<()>; 5],
    catalogs: Catalogs,
    /// One for each source whose catalog somebody has opened.
    readers: JoinSet<()>,
    /// One for each tab that ever ran something.
    seats: HashMap<TabId, Seat>,
    runs: HashMap<RunId, UnboundedSender<Order>>,
    at_work: JoinSet<RunId>,
    results: Arc<Store>,
}

impl Effects {
    pub fn new(
        reply: Reply,
        connectors: Arc<Connectors>,
        store: Arc<dyn DataStore>,
        memory: Arc<Memory>,
        catalogs: Catalogs,
    ) -> Self {
        let (workspaces, asked) = mpsc::unbounded_channel();
        let save_workspaces = tokio::spawn(Saving::new(store.clone()).work(asked, reply.clone()));
        let (sources, waiting) = mpsc::unbounded_channel();
        let save_sources = tokio::spawn(save_sources(store.clone(), waiting, reply.clone()));
        let (passwords, save_passwords) = Passwords::new(store, reply.clone());
        let (evicted, heard) = mpsc::unbounded_channel();
        let report_evictions = tokio::spawn(report(heard, reply.clone()));
        let report_catalogs = tokio::spawn(catalogs.clone().report(reply.clone()));
        Self {
            reply,
            connectors,
            passwords: Arc::new(passwords),
            sources,
            workspaces,
            helpers: [
                save_sources,
                save_passwords,
                save_workspaces,
                report_evictions,
                report_catalogs,
            ],
            catalogs,
            readers: JoinSet::new(),
            seats: HashMap::new(),
            runs: HashMap::new(),
            at_work: JoinSet::new(),
            results: Arc::new(Store::new(memory, evicted)),
        }
    }

    /// Returns when it was told to close and everything is done that was asked for until then.
    pub async fn carry_out(
        mut self,
        mut asked: UnboundedReceiver<Work>,
        mut closing: watch::Receiver<bool>,
    ) {
        loop {
            tokio::select! {
                work = asked.recv() => match work {
                    Some(Work::Effect(effect, rows)) => self.start(effect, rows),
                    // The helpers listen for as long as this exists.
                    Some(Work::SaveAgain(answer)) => {
                        let _ = self.workspaces.send(Ask::TryAgain(answer));
                    }
                    Some(Work::Read(wish)) => self.read(wish),
                    None => break,
                },
                Some(ended) = self.at_work.join_next() => {
                    if let Ok(run) = ended {
                        self.runs.remove(&run);
                    }
                }
                Some(_) = self.readers.join_next() => {}
                _ = closing.wait_for(|closing| *closing), if !asked.is_closed() => asked.close(),
            }
        }
        self.close().await;
    }

    fn start(&mut self, effect: Effect, rows: Option<Arc<Rows>>) {
        match effect {
            Effect::SaveSource(source) => drop(self.sources.send(Sources::One(source))),
            Effect::SaveSources(sources) => drop(self.sources.send(Sources::Several(sources))),
            Effect::SaveWorkspace(now) => drop(self.workspaces.send(Ask::Save(now))),
            Effect::SavePassword { source, password } => self.passwords.save(source, password),
            Effect::StartRun { run, source } => {
                let (id, Some(rows)) = (run.id, rows) else {
                    return tracing::error!(run = %run.id, "a run came without a place for its rows");
                };
                let (orders, waiting) = mpsc::unbounded_channel();
                self.runs.insert(id, orders);
                self.results.keep(rows.clone());
                let job = Job {
                    connector: self.connectors.of(&source.config).connector.clone(),
                    passwords: self.passwords.clone(),
                    seat: self.seats.entry(run.tab).or_default().clone(),
                    reply: self.reply.clone(),
                    orders: waiting,
                    run,
                    source,
                    rows,
                    results: self.results.clone(),
                    catalogs: self.catalogs.clone(),
                };
                self.at_work.spawn(async move {
                    job.carry_out().await;
                    id
                });
            }
            Effect::ContinueRun { run } => self.order(run, Order::GoOn),
            Effect::EndPause { run } => self.order(run, Order::EndPause),
            Effect::CancelRun { run, reason } => self.order(run, Order::Cancel(reason)),
            Effect::DropResult { run } => self.results.drop_result(run),
            // T214. Nothing in the interface sends a command that leads to one of these.
            Effect::RemoveSource { source, .. } => {
                self.catalogs.forget(source);
                tracing::error!("asked for something that is not built");
            }
            Effect::StorePassword { .. }
            | Effect::AnswerPassword { .. }
            | Effect::ForgetPassword { .. }
            | Effect::EndSession { .. } => {
                tracing::error!("asked for something that is not built");
            }
        }
    }

    fn read(&mut self, wish: Wish) {
        if let Some((of, waiting)) = wish.reader {
            let reader = Reader {
                of,
                catalogs: self.catalogs.clone(),
                connector: self.connectors.of(&wish.source.config).connector.clone(),
                passwords: self.passwords.clone(),
            };
            self.readers.spawn(reader.work(waiting));
        }
        // Nobody listens if the source has changed meanwhile.
        let _ = wish.to.send(ReadingOrder {
            source: wish.source,
            scope: wish.scope,
        });
    }

    /// A run that has just ended needs no orders any more.
    fn order(&self, run: RunId, order: Order) {
        if let Some(orders) = self.runs.get(&run) {
            let _ = orders.send(order);
        }
    }

    async fn close(mut self) {
        // First, because a server that does not answer can use up all the time that the end of the program has.
        drop(self.workspaces);
        self.catalogs.close();
        for orders in self.runs.values() {
            let _ = orders.send(Order::Cancel(CancelReason::TabClosed));
        }
        while self.at_work.join_next().await.is_some() {}
        while self.readers.join_next().await.is_some() {}
        // The sessions close, and the helpers hear that nothing more will come.
        drop((self.seats, self.sources, self.passwords, self.results));
        for helper in self.helpers {
            let _ = helper.await;
        }
    }
}

enum Sources {
    One(Arc<Source>),
    /// All or none of them, and only their group has changed.
    Several(StoredSources),
}

impl Sources {
    fn ids(&self) -> Vec<SourceId> {
        match self {
            Self::One(source) => vec![source.id],
            Self::Several(StoredSources {
                readable,
                unreadable,
            }) => {
                let readable = readable.iter().map(|source| source.id);
                readable
                    .chain(unreadable.iter().map(|source| source.id))
                    .collect()
            }
        }
    }
}

/// One after the other, because the last state of a source has to win.
async fn save_sources(
    store: Arc<dyn SourceStore>,
    mut waiting: UnboundedReceiver<Sources>,
    reply: Reply,
) {
    while let Some(sources) = waiting.recv().await {
        let (ids, store) = (sources.ids(), store.clone());
        let save = move || match sources {
            Sources::One(source) => store.save_source(&source),
            Sources::Several(sources) => store.save_sources(&sources),
        };
        let saved = blocking(save).await;
        if let Ok(Err(error)) = &saved {
            tracing::warn!(sources = ids.len(), %error, "sources were not saved");
        }
        for source in ids {
            let change = SourceChange::Saved(matches!(saved, Ok(Ok(()))));
            reply.send(Command::SourceChanged { source, change }).await;
        }
    }
}
