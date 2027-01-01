use std::future::poll_fn;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::Poll;

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Capabilities, ColumnKind, ConnectError, Connector, Extent, FoundSources,
    Language, QuickLook, RowSink, RunError, RunLimits, RunSummary, Secret, Session, SourceConfig,
    SourceDraft, SourceReport, Statement, StatementSpan, TextRange,
};
use tandem_testkit::arrow::array::{ArrayRef, Float64Array, Int64Array};
use tandem_testkit::{FakeConnector, FakeLanguage, column, records};
use tokio::sync::Semaphore;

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
    PanicsInSplit,
    SplitsOutsideOfTheText,
    PanicsInEveryForm,
    HangsInEveryForm,
    PanicsInCancel,
    HangsInCancel,
    /// The run ends at once, and the cancel is on its way until there is a permit.
    CancelsLate(Arc<Semaphore>),
    PanicsWhenDropped,
    SendsRowsWithoutColumns,
    SendsColumnsTwice,
    SendsTooFewColumns,
    SendsAnUnknownType,
    SaysThatItIsBroken,
    /// Hands two rows over and does not wait for the answer. That is allowed.
    LeavesItsRows,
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
                let mut handing_over = rows.rows(records(vec![numbers()]).into());
                poll_fn(|context| Poll::Ready(handing_over.as_mut().poll(context).is_ready()))
                    .await;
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

impl Drop for OddSession {
    fn drop(&mut self) {
        if let Way::PanicsWhenDropped = self.way {
            panic!("{MARKER}");
        }
    }
}

struct OddLanguage(Way);

impl Language for OddLanguage {
    fn split(&self, text: &str) -> Vec<StatementSpan> {
        match self.0 {
            Way::PanicsInSplit => panic!("{MARKER} in {text}"),
            Way::SplitsOutsideOfTheText => {
                let range = TextRange::new(1, text.len() + 1);
                vec![StatementSpan {
                    range,
                    reach: range,
                }]
            }
            _ => FakeLanguage.split(text),
        }
    }

    fn quick_look(&self, statement: &str) -> QuickLook {
        FakeLanguage.quick_look(statement)
    }
}
