//! The task that takes the effects, in their order. It waits for nothing but the next one: what takes time happens in
//! tasks of its own.

use std::collections::HashMap;
use std::sync::Arc;

use tandem_core::{
    CancelReason, Command, Effect, ResultCheck, Run, RunError, RunId, Secret, Source, SourceChange,
    SourceConfig, SourceId, StorageState, StoreError, StoredAgents, StoredWorkspace, TabId,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::agent::Journal;
use crate::answers::Reply;
use crate::catalog::{self, Catalogs, Reader, Wish};
use crate::connectors::Connectors;
use crate::disk::Disk;
use crate::news::News;
use crate::passwords::Passwords;
use crate::results::{Memory, Rows, Store, report};
use crate::run::{Job, Order};
use crate::runtime::{DataStore, no_answer};
use crate::saving::{Ask, OnDisk, Saving};
use crate::sessions::Seat;

pub(crate) enum Work {
    /// With the place for the rows if it has some.
    Effect(Effect, Option<Arc<Rows>>),
    SaveAgain(oneshot::Sender<StorageState>),
    StoreRefusedPassword(SourceId, oneshot::Sender<bool>),
    SaveAgentsAgain(oneshot::Sender<StorageState>),
    /// A part of the catalog of a source.
    Read(Wish),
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
    journal: Journal,
    passwords: Passwords,
    disk: Disk,
    workspaces: UnboundedSender<Ask<StoredWorkspace>>,
    agents: UnboundedSender<Ask<StoredAgents>>,
    /// They write what has changed and tell what happened, and end when nobody can send them any more.
    helpers: [JoinHandle<()>; 6],
    catalogs: Catalogs,
    /// One for each source whose catalog somebody has opened.
    readers: JoinSet<()>,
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
        catalogs: Catalogs,
        on_disk: watch::Sender<OnDisk<StoredWorkspace>>,
        journal: Journal,
    ) -> Self {
        let (workspaces, asked) = mpsc::unbounded_channel();
        let saving = Saving::new(store.clone(), Some(on_disk), None);
        let save_workspaces = tokio::spawn(saving.work(asked, reply.clone()));
        let (agents, asked) = mpsc::unbounded_channel();
        // The workspace itself knows what the disk has of these.
        let saving = Saving::new(store.clone(), None, Some(journal.state()));
        let save_agents = tokio::spawn(saving.work(asked, reply.clone()));
        let (disk, save_sources) = Disk::new(store.clone(), reply.clone());
        let (news, tell_news) = News::new(reply.clone());
        let (evicted, heard) = mpsc::unbounded_channel();
        let report_evictions = tokio::spawn(report(heard, reply.clone()));
        let report_catalogs = tokio::spawn(catalogs.clone().report(reply.clone()));
        Self {
            reply,
            connectors,
            journal,
            passwords: Passwords::new(store, disk.clone(), news.clone(), catalogs.clone()),
            disk,
            workspaces,
            agents,
            helpers: [
                save_sources,
                save_workspaces,
                save_agents,
                tell_news,
                report_evictions,
                report_catalogs,
            ],
            catalogs,
            readers: JoinSet::new(),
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
                    Some(Work::StoreRefusedPassword(source, answer)) => {
                        self.passwords.store_refused(source, answer);
                    }
                    Some(Work::SaveAgentsAgain(answer)) => {
                        let _ = self.agents.send(Ask::TryAgain(answer));
                    }
                    Some(Work::Read(wish)) => self.read(wish),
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
                Some(_) = self.readers.join_next() => {}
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
            Effect::SaveSources(sources) => {
                for source in &sources.readable {
                    self.passwords.source_is(source);
                }
                self.disk.save_all(sources);
            }
            Effect::SaveWorkspace(now) => drop(self.workspaces.send(Ask::Save(now))),
            Effect::SaveAgents(now) => drop(self.agents.send(Ask::Save(now))),
            // T314 finds them.
            Effect::FindMasked { source, order } => {
                let not_yet = "This version cannot find the masked columns of a source yet.";
                let change = SourceChange::MaskedColumns {
                    order: order.number,
                    found: Err(RunError::Connect(no_answer(not_yet))),
                };
                self.news.about(source.id, change);
            }
            Effect::CheckResult { run, .. } => self.cannot_check(&run),
            Effect::SavePassword {
                source,
                password,
                may_be_stored,
            } => {
                self.passwords.save(source, password, may_be_stored);
                self.catalogs.hang_up(source);
            }
            Effect::StorePassword { source } => self.passwords.store_again(source),
            Effect::AnswerPassword { source, answer } => self.passwords.answer(source, answer),
            Effect::ForgetPassword {
                source,
                may_be_stored,
                when,
            } => {
                self.passwords.forget(source, may_be_stored, when);
                self.catalogs.hang_up(source);
            }
            Effect::RemoveSource {
                source,
                leave_password,
            } => {
                // What is known stays until the source is gone, because the keychain can still refuse.
                self.catalogs.hang_up(source);
                self.passwords.remove_source(source, leave_password);
            }
            Effect::StartRun { run, source } => {
                self.cannot_check(&run);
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
                    catalogs: self.catalogs.clone(),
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

    /// T315 checks it. Until then agents hear that nobody could, and get nothing of the result.
    fn cannot_check(&self, run: &Run) {
        if let ResultCheck::UnderWay(order) = &run.check {
            self.news.tell(Command::ResultChecked {
                run: run.id,
                order: order.number,
                facts: None,
            });
        }
    }

    fn read(&mut self, wish: Wish) {
        if let Some((of, waiting)) = wish.reader {
            let reader = Reader {
                of,
                catalogs: self.catalogs.clone(),
                connector: self.connectors.of(&wish.source.config).connector.clone(),
            };
            self.readers.spawn(reader.work(waiting));
        }
        // Nobody listens if the source has changed meanwhile.
        let _ = wish.to.send(catalog::Order::Read {
            ticket: self.passwords.ticket(wish.source, None),
            scope: wish.scope,
        });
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
        drop((self.workspaces, self.agents));
        self.catalogs.close();
        for orders in self.runs.values() {
            let _ = orders.send(Order::Cancel(CancelReason::TabClosed));
        }
        while self.at_work.join_next().await.is_some() {}
        while self.ending.join_next().await.is_some() {}
        while self.readers.join_next().await.is_some() {}
        // The sessions close, and the helpers hear that nothing more will come.
        drop(self.seats);
        self.passwords.close().await;
        drop((self.disk, self.news, self.results));
        for helper in self.helpers {
            let _ = helper.await;
        }
        self.journal.close().await;
    }
}
