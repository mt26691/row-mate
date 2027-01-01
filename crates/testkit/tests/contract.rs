//! The fake connector keeps the contract, and the checks notice one that does not.
#![cfg(test)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Capabilities, ColumnMeta, ConnectError, Connector, Extent, Flow, FoundSources,
    Language, PostgresConfig, RowBatch, RowSink, RunError, RunLimits, RunSummary, Secret, Session,
    SourceConfig, SourceDraft, SourceReport, Statement, TlsMode,
};
use tandem_testkit::contract::{self, Given};
use tandem_testkit::{FakeConnector, Login, database_error, script};
use tokio::sync::Mutex;

fn login(password: &str) -> Login {
    Login {
        config: SourceConfig::Postgres(PostgresConfig {
            host: "db.example.com".into(),
            port: 5432,
            database: "shop".into(),
            role: "reader".into(),
            schema: None,
            tls: TlsMode::VerifyFull,
            authority: None,
        }),
        password: Some(Secret::new(password)),
    }
}

fn fake_and_given() -> (FakeConnector, Given) {
    let fake = FakeConnector::new();
    fake.demand_password("right");
    fake.on_any(|text| {
        let (what, number) = text.split_once(' ')?;
        let rows = script().rows(number.parse().ok()?);
        match what {
            "count" => Some(rows),
            "fail" => Some(rows.fail(database_error("22012", "division by zero"))),
            "sleep" => Some(script().wait(Duration::from_secs(60))),
            _ => None,
        }
    });
    let given = Given {
        login: login("right"),
        impatient: login("right"),
        refused: login("wrong"),
        count: |rows| format!("count {rows}"),
        count_and_fail: |rows| format!("fail {rows}"),
        wrong: "no such thing".into(),
        slow: "sleep 60".into(),
    };
    (fake, given)
}

#[tokio::test(start_paused = true)]
async fn the_fake_connector_keeps_the_contract() {
    let (fake, given) = fake_and_given();
    contract::check(&fake, &given).await;
    assert_eq!(fake.open_sessions(), 0);
}

/// The fake connector with one fault, as somebody could build it into a real one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    NoColumnsWithoutRows,
    AsksAtTheLastRow,
    IgnoresStop,
    WaitsLongerThanItSays,
    DeafToCancel,
    KeepsACancelForLater,
    LosesRowsBeforeAnError,
    DeadAfterAnError,
    OneSessionAtATime,
    ConnectsToAnything,
}

#[tokio::test(start_paused = true)]
async fn every_fault_is_found_by_its_rule() {
    let cases = [
        (
            Fault::NoColumnsWithoutRows,
            "the columns come even if no row does: no columns",
        ),
        (
            Fault::AsksAtTheLastRow,
            "nobody is asked at the limit if no row is left: assertion `left == right` failed: questions",
        ),
        (
            Fault::IgnoresStop,
            "`Stop` for a batch ends the run because of the memory: rows came after `Stop`",
        ),
        (
            Fault::WaitsLongerThanItSays,
            "a read that nobody continues ends by itself: it never ended",
        ),
        (
            Fault::DeafToCancel,
            "a cancel ends a statement that is at work: the run did not end",
        ),
        (
            Fault::KeepsACancelForLater,
            "a cancel without a run does not hit the next one",
        ),
        (
            Fault::LosesRowsBeforeAnError,
            "rows that came before an error stay: assertion",
        ),
        (
            Fault::DeadAfterAnError,
            "a statement the server refuses is its error: assertion",
        ),
        (
            Fault::OneSessionAtATime,
            "one session does not wait for another: assertion",
        ),
        (
            Fault::ConnectsToAnything,
            "a refused login is an error of `connect` and of `test`: it connected",
        ),
    ];
    for (fault, rule) in cases {
        let (fake, given) = fake_and_given();
        if fault == Fault::WaitsLongerThanItSays {
            fake.wait_at_limit(Duration::from_secs(3_600));
        }
        let faulty = Faulty {
            fake,
            fault,
            one_at_a_time: Arc::default(),
        };
        let checks = tokio::spawn(async move { contract::check(&faulty, &given).await });
        let Err(error) = checks.await else {
            panic!("{fault:?} was not found");
        };
        let message = error.into_panic().downcast::<String>().unwrap();
        let expected = format!("The connector breaks its contract. {rule}");
        assert!(message.starts_with(&expected), "{fault:?}: {message}");
    }
}

struct Faulty {
    fake: FakeConnector,
    fault: Fault,
    one_at_a_time: Arc<Mutex<()>>,
}

#[async_trait]
impl Connector for Faulty {
    fn capabilities(&self) -> Capabilities {
        self.fake.capabilities()
    }

    fn language(&self) -> Arc<dyn Language> {
        self.fake.language()
    }

    fn read_address(&self, address: &str) -> Result<SourceDraft, AddressError> {
        self.fake.read_address(address)
    }

    async fn find_sources(&self) -> FoundSources {
        self.fake.find_sources().await
    }

    async fn test(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError> {
        self.fake.test(to, password).await
    }

    async fn connect(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        let right = Secret::new("right");
        let anything = self.fault == Fault::ConnectsToAnything;
        let password = if anything { Some(&right) } else { password };
        Ok(Arc::new(FaultySession {
            inner: self.fake.connect(to, password).await?,
            fault: self.fault,
            one_at_a_time: self.one_at_a_time.clone(),
            running: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            dead: AtomicBool::new(false),
        }))
    }
}

struct FaultySession {
    inner: Arc<dyn Session>,
    fault: Fault,
    one_at_a_time: Arc<Mutex<()>>,
    running: AtomicBool,
    cancelled: AtomicBool,
    dead: AtomicBool,
}

#[async_trait]
impl Session for FaultySession {
    async fn run(
        &self,
        statement: &Statement,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        let _turn = match self.fault {
            Fault::OneSessionAtATime => Some(self.one_at_a_time.lock().await),
            _ => None,
        };
        if self.cancelled.load(Ordering::Relaxed) || self.dead.load(Ordering::Relaxed) {
            return Err(database_error("57014", "too late").into());
        }
        let mut between = FaultySink {
            inner: rows,
            fault: self.fault,
            columns: Vec::new(),
            held: None,
            rows: 0,
        };
        self.running.store(true, Ordering::Relaxed);
        let end = self.inner.run(statement, limits, &mut between).await;
        self.running.store(false, Ordering::Relaxed);
        if end.as_ref().is_ok_and(|end| end.extent == Extent::All) {
            if let Some(batch) = between.held.take() {
                let _ = between.inner.rows(batch).await;
            }
            if self.fault == Fault::AsksAtTheLastRow && between.rows == limits.max_rows() {
                let _ = between.inner.limit_reached(Duration::from_secs(60)).await;
            }
        }
        if end.is_err() && self.fault == Fault::DeadAfterAnError {
            self.dead.store(true, Ordering::Relaxed);
        }
        end
    }

    async fn cancel(&self) {
        match self.fault {
            Fault::DeafToCancel => {}
            Fault::KeepsACancelForLater if !self.running.load(Ordering::Relaxed) => {
                self.cancelled.store(true, Ordering::Relaxed);
            }
            _ => self.inner.cancel().await,
        }
    }
}

struct FaultySink<'a> {
    inner: &'a mut dyn RowSink,
    fault: Fault,
    columns: Vec<ColumnMeta>,
    held: Option<RowBatch>,
    rows: u64,
}

#[async_trait]
impl RowSink for FaultySink<'_> {
    fn columns(&mut self, columns: Vec<ColumnMeta>) {
        if self.fault == Fault::NoColumnsWithoutRows {
            self.columns = columns;
        } else {
            self.inner.columns(columns);
        }
    }

    async fn rows(&mut self, batch: RowBatch) -> Flow {
        self.rows += batch.rows() as u64;
        match self.fault {
            Fault::NoColumnsWithoutRows if !self.columns.is_empty() => {
                self.inner.columns(std::mem::take(&mut self.columns));
                self.inner.rows(batch).await
            }
            Fault::IgnoresStop => {
                let _ = self.inner.rows(batch).await;
                Flow::GoOn
            }
            Fault::LosesRowsBeforeAnError => match self.held.replace(batch) {
                Some(before) => self.inner.rows(before).await,
                None => Flow::GoOn,
            },
            _ => self.inner.rows(batch).await,
        }
    }

    async fn limit_reached(&mut self, left: Duration) -> Flow {
        if let Some(batch) = self.held.take()
            && self.inner.rows(batch).await == Flow::Stop
        {
            return Flow::Stop;
        }
        let said = match self.fault {
            Fault::WaitsLongerThanItSays => Duration::from_secs(1),
            _ => left,
        };
        self.inner.limit_reached(said).await
    }
}
