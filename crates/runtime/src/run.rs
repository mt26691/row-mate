//! One run, from its order to its end.
//!
//! The connector works in a task of its own and hands its rows to [`Sink`]. The task here listens to it, to the human,
//! and to the clock, and waits for none of them alone. So whatever a connector does, its run can be cancelled and ends.

use std::future::pending;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    ColumnMeta, Connector, Extent, Flow, RowBatch, RowSink, RunSummary, Statement, StatementClass,
};
use tandem_core::{
    CancelReason, Command, DatabaseCause, DatabaseError, Envelope, Progress, Run, RunEnd, RunError,
    RunId, Tally, TextRange,
};
use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep_until, timeout_at};

use crate::Pending;
use crate::answers::Reply;
use crate::catalog::{AfterRun, Catalogs};
use crate::guard::{Broke, blocking, guard};
use crate::passwords::{NotConnected, Ticket};
use crate::results::{Parcel, Rows, Store, Writer};
use crate::sessions::{InUse, Link, Seat};
use crate::statement;

/// For a connector that cannot cancel. Somebody can still close the tab, and then the run may end by itself so long.
const WITHOUT_A_CANCEL: Duration = Duration::from_secs(5);

/// A session that does not end its run in this time after it was asked to is given up (RUN-1). The connector says it, and
/// is tested for being faster, see `contract` in `testkit`.
pub(crate) fn cancel_patience(connector: &dyn Connector) -> Duration {
    connector.capabilities().cancel.unwrap_or(WITHOUT_A_CANCEL)
}

/// A cancel that reaches the server before the statement does nothing, so it is repeated.
const ASK_AGAIN: Duration = Duration::from_millis(500);

/// Lets 30 reports a second through. Nobody sees more.
pub(crate) const BETWEEN_REPORTS: Duration = Duration::from_nanos(33_333_334);

/// What the human wants of a run that was started.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Order {
    GoOn,
    EndPause,
    Cancel(CancelReason),
}

pub(crate) struct Job {
    pub run: Arc<Run>,
    pub rows: Arc<Rows>,
    pub results: Arc<Store>,
    pub connector: Arc<dyn Connector>,
    pub ticket: Ticket,
    pub seat: Arc<Seat>,
    /// See [`Seat::since`].
    pub since: u64,
    pub catalogs: Catalogs,
    pub reply: Reply,
    pub orders: UnboundedReceiver<Order>,
}

impl Job {
    /// Tells that the run is over exactly once, also if it never began and if something here is broken.
    pub async fn carry_out(self) {
        let (run, tab, reply) = (self.run.id, self.run.tab, self.reply.clone());
        let results = self.results.clone();
        let ended = guard(self.perform()).await;
        let Ended { end, tally, used } = ended.unwrap_or_else(|Broke| Ended::early(broken()));
        tracing::info!(%run, %tab, rows = tally.rows, took = ?tally.took, ?end, "a run ended");
        reply.send(Command::RunFinished { run, end, tally }).await;
        results.over(run);
        // The human does not wait for this, only the next run of the tab does.
        if let Some(used) = used {
            used.hand_back().await;
        }
    }

    async fn perform(mut self) -> Ended {
        let (id, orders) = (self.run.id, &mut self.orders);
        let report = |progress| self.reply.send(Command::RunProgress { run: id, progress });
        let prepare = async {
            let (place, statement) =
                statement::find(self.connector.clone(), self.run.clone()).await?;
            report(Progress::Found(place)).await;
            let seat = self.seat.take().await;
            let session = seat
                .connect(self.since, &self.ticket, &self.connector)
                .await?;
            report(Progress::Started).await;
            Ok::<_, NotConnected>((place, statement, session))
        };
        let prepared = tokio::select! {
            biased;
            reason = cancelled(orders) => return Ended::early(RunEnd::Cancelled(reason)),
            prepared = prepare => prepared,
        };
        let (place, statement, session) = match prepared {
            Ok(prepared) => prepared,
            Err(why) => return Ended::early(why.into()),
        };

        let patience = cancel_patience(&*self.connector);
        let class = class(self.connector, self.run.clone(), place);
        let (to_us, from_connector) = mpsc::channel(1);
        let work = work(
            session.link(),
            statement,
            self.run.clone(),
            Sink {
                rows: self.rows.clone(),
                to: to_us,
                broke: false,
            },
        );
        let mut live = Live {
            id,
            work: Pending::start(&Handle::current(), || Err(Broke), guard(work)),
            from_connector,
            link: session.link(),
            rows: Writer::new(self.results, self.rows),
            clock: Clock::started(),
            reply: self.reply,
            news: None,
            next_report: Instant::now(),
            question: None,
            arriving: None,
            stopped: None,
            reason: None,
            patience,
            give_up_at: None,
            ask_at: None,
            asking: None,
        };
        let (end, known) = live.watch(&mut self.orders).await;
        let (tally, asking) = (live.tally(), live.asking.take());
        // It uses the session too, and that is gone when somebody says so.
        drop(live);
        self.catalogs.after_run(&AfterRun {
            source: self.ticket.source(),
            run: &self.run,
            place,
            class: class.await,
            end: &end,
        });
        Ended {
            end,
            tally,
            used: known.then_some(Used {
                session,
                patience,
                asking,
                orders: self.orders,
            }),
        }
    }
}

struct Ended {
    end: RunEnd,
    tally: Tally,
    /// Only if it can be used again.
    used: Option<Used>,
}

impl Ended {
    fn early(end: RunEnd) -> Self {
        Self {
            end,
            tally: Tally::default(),
            used: None,
        }
    }
}

fn broken() -> RunEnd {
    RunEnd::Failed(RunError::Broken)
}

/// A session after its run.
struct Used {
    session: InUse,
    /// See [`cancel_patience`].
    patience: Duration,
    asking: Option<Asking>,
    orders: UnboundedReceiver<Order>,
}

impl Used {
    /// A cancel that is still on its way would hit the next statement, so the session is free only after it.
    async fn hand_back(mut self) {
        if let Some(asking) = self.asking {
            let arrived = tokio::select! {
                biased;
                // The app closes, because nobody can cancel a run that is over.
                _ = cancelled(&mut self.orders) => false,
                // Then there is no next statement, and nobody waits for a connection that has to go.
                () = self.session.is_unwanted() => false,
                arrived = timeout_at(Instant::now() + self.patience, asking) => arrived == Ok(Ok(())),
            };
            if !arrived {
                return;
            }
        }
        self.session.leave();
    }
}

/// Waits for a cancel, and ignores what makes no sense for a run that is not at work.
async fn cancelled(orders: &mut UnboundedReceiver<Order>) -> CancelReason {
    loop {
        match orders.recv().await {
            Some(Order::Cancel(reason)) => return reason,
            Some(Order::GoOn | Order::EndPause) => {}
            None => return CancelReason::TabClosed,
        }
    }
}

/// Worked out beside the run, so that it delays neither its begin nor its end.
fn class(
    connector: Arc<dyn Connector>,
    run: Arc<Run>,
    place: TextRange,
) -> Pending<StatementClass> {
    let look = move || {
        let statement = run.text.slice(place).to_string();
        connector.language().quick_look(&statement).class
    };
    let look = async { blocking(look).await.unwrap_or(StatementClass::Unknown) };
    Pending::start(&Handle::current(), || StatementClass::Unknown, look)
}

async fn work(
    link: Link,
    statement: Statement,
    run: Arc<Run>,
    mut sink: Sink,
) -> Result<RunSummary, RunError> {
    let end = link.run(&statement, run.limits, &mut sink).await;
    if sink.broke {
        return Err(RunError::Broken);
    }
    end
}

/// A cancel that has not returned.
type Asking = Pending<Result<(), Broke>>;

/// A run that is at work on the server.
struct Live {
    id: RunId,
    work: Pending<Result<Result<RunSummary, RunError>, Broke>>,
    from_connector: mpsc::Receiver<Happened>,
    link: Link,
    rows: Writer,
    clock: Clock,
    reply: Reply,

    /// The last thing that the interface does not know yet.
    news: Option<Envelope>,
    next_report: Instant,

    /// The run waits at its limit, and the connector for this answer.
    question: Option<oneshot::Sender<Flow>>,

    /// Rows that wait until there is room for them, and with them the connector.
    arriving: Option<(Parcel, oneshot::Sender<Flow>)>,
    /// There was no room for some rows, and this is how the run ends. What comes after them is left out too, because a
    /// result has no holes.
    stopped: Option<RunEnd>,

    /// Somebody cancelled the run.
    reason: Option<CancelReason>,
    /// See [`cancel_patience`].
    patience: Duration,
    /// It has to end, and nobody waits longer than this.
    give_up_at: Option<Instant>,
    ask_at: Option<Instant>,
    asking: Option<Asking>,
}

impl Live {
    /// Returns how the run ended, and whether the session is in a state that we know.
    async fn watch(&mut self, orders: &mut UnboundedReceiver<Order>) -> (RunEnd, bool) {
        let reply = self.reply.clone();
        loop {
            let report_at = self.news.as_ref().map(|_| self.next_report);
            let report_is_due = report_at.is_some_and(|at| at <= Instant::now());
            tokio::select! {
                biased;
                Some(order) = orders.recv() => self.obey(order),
                end = &mut self.work => return self.ended(end),
                () = at(self.give_up_at) => return (self.given_up(), false),
                asked = answer(&mut self.asking) => {
                    self.asking = None;
                    // One that panics is not asked again.
                    self.ask_at = asked.ok().map(|()| Instant::now() + ASK_AGAIN);
                }
                () = at(self.ask_at) => self.ask(),
                room = reply.room(), if report_is_due => {
                    if let (Some(room), Some(news)) = (room, self.news.take()) {
                        room.send(news);
                    }
                    self.next_report = Instant::now() + BETWEEN_REPORTS;
                }
                there_is_room = room(&self.rows, &self.arriving) => self.take(there_is_room),
                () = at(report_at), if !report_is_due => {}
                // Not while the interface is behind: then the connector waits, and with it the server.
                Some(happened) = self.from_connector.recv(), if !report_is_due && self.arriving.is_none() => {
                    self.note(happened);
                }
            }
        }
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::GoOn => {
                // Too late if the connector no longer waits for the answer. Then the run is about to end.
                let answered = self
                    .question
                    .take()
                    .map(|question| question.send(Flow::GoOn));
                if answered == Some(Ok(())) {
                    self.clock.start();
                }
            }
            Order::EndPause => {
                self.stop();
            }
            Order::Cancel(reason) => {
                let paused = self.stop();
                if let Some((parcel, _)) = &mut self.arriving {
                    parcel.hurry();
                }
                if self.reason.is_none() {
                    self.reason = Some(reason);
                    // A paused run ends with the answer to its question. Only if it does not, the server is asked too.
                    let wait = if paused { ASK_AGAIN } else { Duration::ZERO };
                    self.ask_at = Some(Instant::now() + wait);
                }
            }
        }
    }

    /// Returns whether the run was waiting at its limit, and so ends by itself now.
    fn stop(&mut self) -> bool {
        self.give_up_at
            .get_or_insert_with(|| Instant::now() + self.patience);
        let question = self.question.take();
        question.is_some_and(|question| question.send(Flow::Stop).is_ok())
    }

    fn ask(&mut self) {
        self.ask_at = None;
        let link = self.link.clone();
        let asking = guard(async move { link.cancel().await });
        self.asking = Some(Pending::start(&Handle::current(), || Err(Broke), asking));
    }

    fn note(&mut self, happened: Happened) {
        match happened {
            Happened::Rows(_, answer) if self.stopped.is_some() => {
                let _ = answer.send(Flow::Stop);
            }
            Happened::Rows(batch, answer) => self.arriving = Some((self.rows.pack(batch), answer)),
            Happened::Limit(_, question) if self.give_up_at.is_some() => {
                let _ = question.send(Flow::Stop);
            }
            Happened::Limit(left, question) => {
                self.clock.stop();
                self.question = Some(question);
                self.tell(Progress::Paused {
                    tally: self.tally(),
                    left,
                });
            }
        }
    }

    fn take(&mut self, there_is_room: bool) {
        let Some((parcel, answer)) = self.arriving.take() else {
            return;
        };
        if there_is_room {
            self.rows.add(parcel);
            let _ = answer.send(Flow::GoOn);
            self.tell(Progress::Rows(self.tally()));
        } else {
            self.leave_out();
            let _ = answer.send(Flow::Stop);
            self.give_up_at
                .get_or_insert_with(|| Instant::now() + self.patience);
        }
    }

    /// From here on nothing is added.
    fn leave_out(&mut self) {
        self.stopped.get_or_insert(match self.reason {
            // The rows waited for room when the human did not want them any more.
            Some(reason) => RunEnd::Cancelled(reason),
            None => RunEnd::Succeeded(Extent::Memory),
        });
    }

    fn tell(&mut self, progress: Progress) {
        // With the time of now: the pause has begun, however long the report has to wait.
        self.news = Some(self.reply.envelope(Command::RunProgress {
            run: self.id,
            progress,
        }));
    }

    fn ended(&mut self, end: Result<Result<RunSummary, RunError>, Broke>) -> (RunEnd, bool) {
        // Rows that the connector did not see us take. They arrived, so they stay.
        while let Some(parcel) = self.next_left() {
            if self.stopped.is_none() && self.rows.has_room_for(&parcel) {
                self.rows.add(parcel);
            } else {
                self.leave_out();
            }
        }
        self.clock.stop();
        match (end, self.reason) {
            // A session may not return the first two.
            (Ok(Err(RunError::Connect(_) | RunError::Broken)) | Err(Broke), _) => (broken(), false),
            (Ok(Err(RunError::ConnectionLost)), _) => {
                (RunEnd::Failed(RunError::ConnectionLost), false)
            }
            (Ok(Err(RunError::Database(error))), Some(reason)) if is_our_cancel(&error) => {
                (RunEnd::Cancelled(reason), true)
            }
            (Ok(Err(error)), _) => (RunEnd::Failed(error), true),
            (Ok(Ok(RunSummary { extent })), reason) => {
                let end = match (self.stopped.take(), reason) {
                    (Some(stopped), _) => stopped,
                    (None, Some(reason)) if extent == Extent::Limit => RunEnd::Cancelled(reason),
                    // If it was cancelled, that was too late.
                    (None, _) => RunEnd::Succeeded(extent),
                };
                (end, true)
            }
        }
    }

    fn next_left(&mut self) -> Option<Parcel> {
        if let Some((parcel, _)) = self.arriving.take() {
            return Some(parcel);
        }
        loop {
            if let Happened::Rows(batch, _) = self.from_connector.try_recv().ok()? {
                return Some(self.rows.pack(batch));
            }
        }
    }

    fn given_up(&mut self) -> RunEnd {
        tracing::warn!(run = %self.id, "a session did not stop its run and is given up");
        self.clock.stop();
        RunEnd::Abandoned(self.reason)
    }

    fn tally(&self) -> Tally {
        Tally {
            rows: self.rows.count(),
            took: self.clock.took(),
        }
    }
}

/// Any other error came before the cancel did, and is worth knowing.
fn is_our_cancel(error: &DatabaseError) -> bool {
    error.cause == Some(DatabaseCause::Cancelled)
}

/// Never, if there is no time.
async fn at(time: Option<Instant>) {
    match time {
        Some(time) => sleep_until(time).await,
        None => pending().await,
    }
}

/// Never, if nothing arrives.
async fn room(rows: &Writer, arriving: &Option<(Parcel, oneshot::Sender<Flow>)>) -> bool {
    match arriving {
        Some((parcel, _)) => rows.room_for(parcel).await,
        None => pending().await,
    }
}

async fn answer<T: Send + 'static>(waiting: &mut Option<Pending<T>>) -> T {
    match waiting {
        Some(waiting) => waiting.await,
        None => pending().await,
    }
}

/// The time spent working, without the pauses.
struct Clock {
    before: Duration,
    running_since: Option<Instant>,
}

impl Clock {
    fn started() -> Self {
        Self {
            before: Duration::ZERO,
            running_since: Some(Instant::now()),
        }
    }

    fn start(&mut self) {
        self.running_since.get_or_insert_with(Instant::now);
    }

    fn stop(&mut self) {
        self.before = self.took();
        self.running_since = None;
    }

    fn took(&self) -> Duration {
        self.before
            + self
                .running_since
                .map_or(Duration::ZERO, |since| since.elapsed())
    }
}

/// What the connector tells, and it waits for the answer.
enum Happened {
    Rows(RowBatch, oneshot::Sender<Flow>),
    Limit(Duration, oneshot::Sender<Flow>),
}

/// The connector's side of a run.
struct Sink {
    rows: Arc<Rows>,
    to: mpsc::Sender<Happened>,
    /// The connector sent something that no interface could show.
    broke: bool,
}

impl Sink {
    async fn ask(&self, question: impl FnOnce(oneshot::Sender<Flow>) -> Happened) -> Flow {
        let (answer, answered) = oneshot::channel();
        // Nobody listens once the run was given up.
        if self.to.send(question(answer)).await.is_err() {
            return Flow::Stop;
        }
        answered.await.unwrap_or(Flow::Stop)
    }
}

#[async_trait]
impl RowSink for Sink {
    fn columns(&mut self, columns: Vec<ColumnMeta>) {
        self.broke |= self.rows.describe(columns).is_err();
    }

    async fn rows(&mut self, batch: RowBatch) -> Flow {
        self.broke |= !self.rows.accept(&batch);
        if self.broke {
            return Flow::Stop;
        }
        self.ask(|answer| Happened::Rows(batch, answer)).await
    }

    async fn limit_reached(&mut self, left: Duration) -> Flow {
        self.ask(|answer| Happened::Limit(left, answer)).await
    }
}
