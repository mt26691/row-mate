use std::future::poll_fn;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::Poll;
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Capabilities, CatalogScope, CatalogSink, ColumnKind, ConnectError, Connector,
    Extent, Flow, FoundSources, Language, LineState, QuickLook, RelationRef, RowSink, RunError,
    RunLimits, RunSummary, Secret, Session, SourceConfig, SourceDraft, SourceReport, Statement,
    StatementSpan, StatementWish, Syntax, TextRange,
};
use tandem_testkit::arrow::array::{ArrayRef, Float64Array, Int64Array};
use tandem_testkit::{FakeConnector, FakeLanguage, column, records};
use tokio::sync::Semaphore;
use tokio::time::sleep;

use crate::support::{Lock, MARKER};

/// A fake connector with one fault that no connector may have.
#[derive(Clone)]
pub struct Odd {
    pub fake: FakeConnector,
    pub way: Way,
    /// Calls that are at work now.
    pub at_work: Arc<AtomicUsize>,
}

#[derive(Clone)]
pub enum Way {
    /// Keeps the thread, instead of waiting as others do.
    BlocksWhileConnecting(Arc<Lock>),
    BlocksWhileRunning(Arc<Lock>),
    BlocksInSplit(Arc<Lock>),
    PanicsInSplit,
    SplitsOutsideOfTheText,
    PanicsInEveryForm,
    HangsInEveryForm,
    PanicsInCancel,
    HangsInCancel,
    /// The run ends at once, and the cancel is on its way until there is a permit.
    CancelsLate(Arc<Semaphore>),
    PanicsWhenDropped,
    /// Takes its time to close a connection, and keeps the thread for that.
    ClosesSlowly,
    SendsRowsWithoutColumns,
    SendsColumnsTwice,
    SendsTooFewColumns,
    SendsAnUnknownType,
    SaysThatItIsBroken,
    /// The list of schemas instead of a schema, and the other way round. Instead of any table, `customers`.
    SendsTheWrongCatalog,
    SendsTheCatalogTwice,
    /// Says that this was all, and there was nothing.
    LeavesTheCatalogOut,
    /// Hands two rows over and does not wait for the answer. That is allowed.
    LeavesItsRows,
    /// Hands 1,000 rows over and then 1,000 more, without waiting for an answer, and ends a second later. Only for
    /// `SELECT 2`. That is allowed.
    HurriesOn,
    /// Sends the batches that this makes of a statement and a number, until it makes none or there is no room. That is
    /// allowed.
    Makes(fn(&str, usize) -> Option<Vec<ArrayRef>>),
    /// Sends 1,000 rows, then 10 more whatever it was told, and says that these were all.
    IgnoresStop,
    HangsAfterStop,
    /// Sends two rows and remembers them, but does not keep them in memory. That is allowed too.
    RemembersItsRows(Arc<Mutex<Vec<Weak<Int64Array>>>>),
}

impl Odd {
    pub fn new(fake: &FakeConnector, way: Way) -> Self {
        Self {
            fake: fake.clone(),
            way,
            at_work: Arc::default(),
        }
    }

    async fn form(&self) {
        match self.way {
            Way::PanicsInEveryForm => panic!("{MARKER}"),
            Way::HangsInEveryForm => {
                let _here = Counted::new(&self.at_work);
                std::future::pending().await
            }
            _ => {}
        }
    }
}

struct Counted(Arc<AtomicUsize>);

impl Counted {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count.clone())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl Connector for Odd {
    fn capabilities(&self) -> Capabilities {
        self.fake.capabilities()
    }

    fn language(&self) -> Arc<dyn Language> {
        Arc::new(OddLanguage(self.way.clone()))
    }

    fn read_address(&self, address: &str) -> Result<SourceDraft, AddressError> {
        if let Way::PanicsInEveryForm = self.way {
            panic!("{MARKER}");
        }
        self.fake.read_address(address)
    }

    async fn find_sources(&self) -> FoundSources {
        self.form().await;
        self.fake.find_sources().await
    }

    async fn test(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError> {
        self.form().await;
        self.fake.test(to, password).await
    }

    async fn connect(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        if let Way::BlocksWhileConnecting(lock) = &self.way {
            lock.pass();
        }
        Ok(Arc::new(OddSession {
            inner: self.fake.connect(to, password).await?,
            way: self.way.clone(),
        }))
    }
}

struct OddSession {
    inner: Arc<dyn Session>,
    way: Way,
}

#[async_trait]
impl Session for OddSession {
    async fn run(
        &self,
        statement: &Statement,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        let id = || column("id", "bigint", ColumnKind::Integer);
        let numbers = || Arc::new(Int64Array::from(vec![1, 2])) as ArrayRef;
        match &self.way {
            Way::BlocksWhileRunning(lock) => {
                rows.columns(vec![id()]);
                lock.pass();
            }
            Way::SendsRowsWithoutColumns => {
                let _ = rows.rows(records(vec![numbers()]).into()).await;
            }
            Way::SendsColumnsTwice => {
                rows.columns(vec![id()]);
                rows.columns(vec![id(), id()]);
                let _ = rows.rows(records(vec![numbers(), numbers()]).into()).await;
            }
            Way::SendsTooFewColumns => {
                rows.columns(vec![id(), id()]);
                let _ = rows.rows(records(vec![numbers()]).into()).await;
            }
            Way::SendsAnUnknownType => {
                rows.columns(vec![id()]);
                let values = Arc::new(Float64Array::from(vec![1.5]));
                let _ = rows.rows(records(vec![values]).into()).await;
            }
            Way::SaysThatItIsBroken => return Err(RunError::Broken),
            Way::LeavesItsRows => {
                rows.columns(vec![id()]);
                hand_over(rows, numbers()).await;
            }
            Way::HurriesOn if &*statement.text == "SELECT 2" => {
                rows.columns(vec![id()]);
                for number in [1, 2] {
                    hand_over(rows, Arc::new(Int64Array::from(vec![number; 1_000]))).await;
                    sleep(Duration::from_millis(100)).await;
                }
                sleep(Duration::from_secs(1)).await;
            }
            Way::Makes(make) => {
                for (number, batch) in (0..).map_while(|n| make(&statement.text, n)).enumerate() {
                    if number == 0 {
                        rows.columns(batch.iter().map(|_| id()).collect());
                    }
                    if rows.rows(records(batch).into()).await == Flow::Stop {
                        return Ok(RunSummary {
                            extent: Extent::Memory,
                        });
                    }
                }
            }
            Way::IgnoresStop | Way::HangsAfterStop => {
                rows.columns(vec![id()]);
                for count in [1_000, 10] {
                    let numbers = Arc::new(Int64Array::from(vec![count; count as usize]));
                    let flow = rows.rows(records(vec![numbers]).into()).await;
                    if flow == Flow::Stop && matches!(self.way, Way::HangsAfterStop) {
                        std::future::pending().await
                    }
                }
            }
            Way::RemembersItsRows(all) => {
                rows.columns(vec![id()]);
                let numbers = Arc::new(Int64Array::from(vec![1, 2]));
                all.lock().unwrap().push(Arc::downgrade(&numbers));
                let _ = rows.rows(records(vec![numbers]).into()).await;
            }
            _ => return self.inner.run(statement, limits, rows).await,
        }
        Ok(RunSummary {
            extent: Extent::All,
        })
    }

    async fn catalog(
        &self,
        scope: &CatalogScope,
        found: &mut dyn CatalogSink,
    ) -> Result<(), RunError> {
        match &self.way {
            Way::SendsTheWrongCatalog => {
                let other = match scope {
                    CatalogScope::Schemas => CatalogScope::Schema("public".into()),
                    CatalogScope::Schema(_) => CatalogScope::Schemas,
                    CatalogScope::Relation { schema, .. } => CatalogScope::Relation {
                        schema: schema.clone(),
                        name: "customers".into(),
                    },
                };
                self.inner.catalog(&other, found).await
            }
            Way::SendsTheCatalogTwice => {
                self.inner.catalog(scope, found).await?;
                self.inner.catalog(scope, found).await
            }
            Way::LeavesTheCatalogOut => Ok(()),
            Way::SaysThatItIsBroken => Err(RunError::Broken),
            _ => self.inner.catalog(scope, found).await,
        }
    }

    async fn cancel(&self) {
        match &self.way {
            Way::PanicsInCancel => panic!("{MARKER}"),
            Way::HangsInCancel => std::future::pending().await,
            Way::CancelsLate(permits) => {
                self.inner.cancel().await;
                drop(permits.acquire().await);
            }
            _ => self.inner.cancel().await,
        }
    }
}

/// Does not wait for the answer.
async fn hand_over(rows: &mut dyn RowSink, values: ArrayRef) {
    let mut handing_over = rows.rows(records(vec![values]).into());
    poll_fn(|context| Poll::Ready(handing_over.as_mut().poll(context).is_ready())).await;
}

impl Drop for OddSession {
    fn drop(&mut self) {
        match self.way {
            Way::PanicsWhenDropped => panic!("{MARKER}"),
            Way::ClosesSlowly => std::thread::sleep(Duration::from_millis(5)),
            _ => {}
        }
    }
}

struct OddLanguage(Way);

impl Language for OddLanguage {
    fn split(&self, text: &str) -> Vec<StatementSpan> {
        match &self.0 {
            Way::BlocksInSplit(lock) => lock.pass(),
            Way::PanicsInSplit => panic!("{MARKER} in {text}"),
            Way::SplitsOutsideOfTheText => {
                let range = TextRange::new(1, text.len() + 1);
                return vec![StatementSpan {
                    range,
                    reach: range,
                }];
            }
            _ => {}
        }
        FakeLanguage.split(text)
    }

    fn quick_look(&self, statement: &str) -> QuickLook {
        FakeLanguage.quick_look(statement)
    }

    fn build(&self, wish: &StatementWish) -> String {
        FakeLanguage.build(wish)
    }

    fn name(&self, name: &RelationRef) -> String {
        FakeLanguage.name(name)
    }

    fn color(
        &self,
        line: &str,
        above: &LineState,
        found: &mut Vec<(TextRange, Syntax)>,
    ) -> LineState {
        FakeLanguage.color(line, above, found)
    }
}
