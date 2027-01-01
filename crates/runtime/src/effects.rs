//! The task that takes the effects, in their order. It waits for nothing but the next one: what takes time happens in
//! tasks of its own.

use std::collections::HashMap;
use std::sync::Arc;

use tandem_core::{CancelReason, Command, Effect, RunId, Source, SourceChange, SourceStore, TabId};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

use crate::answers::Reply;
use crate::connectors::Connectors;
use crate::guard::blocking;
use crate::passwords::Passwords;
use crate::results::{Memory, Rows, Store, report};
use crate::run::{Job, Order};
use crate::sessions::Seat;

/// An effect, and the place for the rows if it has some.
pub(crate) struct Work {
    pub effect: Effect,
    pub rows: Option<Arc<Rows>>,
}

pub(crate) struct Effects {
    reply: Reply,
    connectors: Arc<Connectors>,
    passwords: Arc<Passwords>,
    sources: UnboundedSender<Arc<Source>>,
    /// They write sources and passwords and report evictions, and end when nobody can send them any more.
    helpers: [JoinHandle<()>; 3],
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
        store: Arc<dyn SourceStore>,
        memory: Arc<Memory>,
    ) -> Self {
        let (sources, waiting) = mpsc::unbounded_channel();
        let save_sources = tokio::spawn(save_sources(store.clone(), waiting, reply.clone()));
        let (passwords, save_passwords) = Passwords::new(store, reply.clone());
        let (evicted, heard) = mpsc::unbounded_channel();
        let report_evictions = tokio::spawn(report(heard, reply.clone()));
        Self {
            reply,
            connectors,
            passwords: Arc::new(passwords),
            sources,
            helpers: [save_sources, save_passwords, report_evictions],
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
                    Some(work) => self.start(work),
                    None => break,
                },
                Some(ended) = self.at_work.join_next() => {
                    if let Ok(run) = ended {
                        self.runs.remove(&run);
                    }
                }
                _ = closing.wait_for(|closing| *closing), if !asked.is_closed() => asked.close(),
            }
        }
        self.close().await;
    }

    fn start(&mut self, Work { effect, rows }: Work) {
        match effect {
            // The helpers listen for as long as this exists.
            Effect::SaveSource(source) => drop(self.sources.send(source)),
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
            // T214 saves it. Until then, tabs end with the session. No error, because this comes after every key.
            Effect::SaveWorkspace(_) => tracing::debug!("tabs are not saved yet"),
            // T214 too. Nothing in the interface sends a command that leads to one of these.
            Effect::SaveSources(_)
            | Effect::StorePassword { .. }
            | Effect::AnswerPassword { .. }
            | Effect::ForgetPassword { .. }
            | Effect::RemoveSource { .. }
            | Effect::EndSession { .. } => {
                tracing::error!("asked for something that is not built");
            }
        }
    }

    /// A run that has just ended needs no orders any more.
    fn order(&self, run: RunId, order: Order) {
        if let Some(orders) = self.runs.get(&run) {
            let _ = orders.send(order);
        }
    }

    async fn close(mut self) {
        for orders in self.runs.values() {
            let _ = orders.send(Order::Cancel(CancelReason::TabClosed));
        }
        while self.at_work.join_next().await.is_some() {}
        // The sessions close, and the helpers hear that nothing more will come.
        drop((self.seats, self.sources, self.passwords, self.results));
        for helper in self.helpers {
            let _ = helper.await;
        }
    }
}

/// One after the other, because the last state of a source has to win.
async fn save_sources(
    store: Arc<dyn SourceStore>,
    mut waiting: UnboundedReceiver<Arc<Source>>,
    reply: Reply,
) {
    while let Some(source) = waiting.recv().await {
        let (id, store) = (source.id, store.clone());
        let saved = blocking(move || store.save_source(&source)).await;
        if let Ok(Err(error)) = &saved {
            tracing::warn!(source = %id, %error, "a source was not saved");
        }
        let change = SourceChange::Saved(matches!(saved, Ok(Ok(()))));
        reply
            .send(Command::SourceChanged { source: id, change })
            .await;
    }
}
