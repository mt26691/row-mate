//! The task that takes the effects, in their order. It waits for nothing but the next one: what takes time happens in
//! tasks of its own.

use std::collections::HashMap;
use std::sync::Arc;

use tandem_core::{
    CancelReason, Effect, RunId, Secret, Source, SourceConfig, StorageState, StoreError, TabId,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::answers::Reply;
use crate::connectors::Connectors;
use crate::disk::Disk;
use crate::news::News;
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
    /// For a test of a source that is being changed. In the order of the effects, because it must not bring back one that
    /// the human has just forgotten.
    FindPassword {
        of: Arc<Source>,
        to: SourceConfig,
        answer: oneshot::Sender<Result<Option<Secret>, StoreError>>,
    },
}

pub(crate) struct Effects {
    reply: Reply,
    connectors: Arc<Connectors>,
    passwords: Passwords,
    disk: Disk,
    workspaces: UnboundedSender<Ask>,
    /// They write sources and tabs and tell what happened, and end when nobody can send them any more.
    helpers: [JoinHandle<()>; 4],
    news: News,
    /// One for each tab that ever ran something.
    seats: HashMap<TabId, Arc<Seat>>,
    /// Sessions that nobody wants any more. They close once their run has ended.
    ending: JoinSet<()>,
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
    ) -> Self {
        let (workspaces, asked) = mpsc::unbounded_channel();
        let save_workspaces = tokio::spawn(Saving::new(store.clone()).work(asked, reply.clone()));
        let (disk, save_sources) = Disk::new(store.clone(), reply.clone());
        let (news, tell_news) = News::new(reply.clone());
        let (evicted, heard) = mpsc::unbounded_channel();
        let report_evictions = tokio::spawn(report(heard, reply.clone()));
        Self {
            reply,
            connectors,
            passwords: Passwords::new(store, disk.clone(), news.clone()),
            disk,
            workspaces,
            helpers: [save_sources, save_workspaces, tell_news, report_evictions],
            news,
            seats: HashMap::new(),
            ending: JoinSet::new(),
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
                    Some(Work::FindPassword { of, to, answer }) => {
                        self.passwords.find(&of, &to, answer);
                    }
                    None => break,
                },
                Some(ended) = self.at_work.join_next() => {
                    if let Ok(run) = ended {
                        self.runs.remove(&run);
                    }
                }
                Some(_) = self.ending.join_next() => {}
                _ = closing.wait_for(|closing| *closing), if !asked.is_closed() => asked.close(),
            }
        }
        self.close().await;
    }

    fn start(&mut self, effect: Effect, rows: Option<Arc<Rows>>) {
        match effect {
            Effect::SaveSource(source) => {
                self.passwords.source_is(&source);
                self.disk.save(source);
            }
            Effect::SaveSources(sources) => self.disk.save_all(sources),
            Effect::SaveWorkspace(now) => drop(self.workspaces.send(Ask::Save(now))),
            Effect::SavePassword { source, password } => self.passwords.save(source, password),
            Effect::StorePassword { source } => self.passwords.store_again(source),
            Effect::AnswerPassword { source, answer } => self.passwords.answer(source, answer),
            Effect::ForgetPassword {
                source,
                may_be_stored,
            } => self.passwords.forget(source, may_be_stored),
            Effect::RemoveSource {
                source,
                leave_password,
            } => self.passwords.remove_source(source, leave_password),
            Effect::StartRun { run, source } => {
                let (id, Some(rows)) = (run.id, rows) else {
                    return tracing::error!(run = %run.id, "a run came without a place for its rows");
                };
                let (orders, waiting) = mpsc::unbounded_channel();
                self.runs.insert(id, orders);
                self.results.keep(rows.clone());
                let seat = self.seat(run.tab);
                let job = Job {
                    connector: self.connectors.of(&source.config).connector.clone(),
                    ticket: self.passwords.ticket(source, Some(id)),
                    since: seat.since(),
                    seat,
                    reply: self.reply.clone(),
                    orders: waiting,
                    run,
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
            Effect::EndSession { tab } => {
                let end = self.seat(tab).end();
                self.ending.spawn(end);
            }
        }
    }

    fn seat(&mut self, tab: TabId) -> Arc<Seat> {
        let new = || Arc::new(Seat::new(tab, self.news.clone()));
        self.seats.entry(tab).or_insert_with(new).clone()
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
        for orders in self.runs.values() {
            let _ = orders.send(Order::Cancel(CancelReason::TabClosed));
        }
        while self.at_work.join_next().await.is_some() {}
        while self.ending.join_next().await.is_some() {}
        // The sessions close, and the helpers hear that nothing more will come.
        drop(self.seats);
        self.passwords.close().await;
        drop((self.disk, self.news, self.results));
        for helper in self.helpers {
            let _ = helper.await;
        }
    }
}
