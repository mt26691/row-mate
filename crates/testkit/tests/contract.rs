//! The fake connector keeps the contract, and the checks notice one that does not.
#![cfg(test)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Capabilities, CatalogPart, CatalogScope, CatalogSink, ColumnKind, ColumnMeta,
    ConnectError, Connector, Day, Days, Extent, Flow, FoundSources, Function, Index, Key, KeyKind,
    KeyPart, Language, LineState, NoAccess, Partition, PartitionColumn, Partitions, PostgresConfig,
    QuickLook, Relation, RelationRef, RowBatch, RowSink, RunError, RunLimits, RunSummary, Schema,
    SchemaList, Secret, Session, SourceConfig, SourceDraft, SourceReport, Statement, StatementSpan,
    StatementWish, Syntax, TextRange, TlsMode, TypeKind, UserType,
};
use tandem_testkit::contract::{self, Given, GivenCatalog};
use tandem_testkit::{
    FakeConnector, FakeLanguage, Login, column, database_error, schema_list, script, table,
};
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
            instance: None,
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

/// Everything that the checks want to see in an open schema, and a closed one.
fn catalog() -> (SchemaList, Schema) {
    let id = ("id", "int8");
    let key = |name: &str, column: &str, kind| Key {
        name: name.into(),
        columns: vec![column.into()],
        kind,
    };
    let customers = Relation {
        keys: vec![key("customers_pkey", "id", KeyKind::Primary)],
        ..table("public", "customers", &[id, ("email", "text")])
    };
    let items = Relation {
        keys: vec![key(
            "items_customer_fkey",
            "customer",
            KeyKind::Foreign {
                to: customers.relation.clone(),
                columns: vec!["id".into()],
            },
        )],
        indexes: vec![Index {
            name: "items_customer_idx".into(),
            parts: vec![
                KeyPart::Column("customer".into()),
                KeyPart::Expression("lower(note)".into()),
            ],
            unique: false,
            method: "btree".into(),
            condition: None,
            valid: true,
        }],
        ..table("public", "Order Items", &[id, ("customer", "int8")])
    };
    let part = |year, rows| Partition {
        relation: table("public", &format!("payments_{year}"), &[]).relation,
        bound: format!("IN ({year})").into(),
        rows,
        partitions: None,
    };
    let payments = Relation {
        rows: Some(30),
        partitions: Some(Partitions {
            by: vec![KeyPart::Column("year".into())],
            all: vec![part(2026, Some(20)), part(2027, Some(10))],
        }),
        ..table("public", "payments", &[id, ("year", "int4")])
    };
    let public = Schema {
        relations: [items, customers, payments].map(Arc::new).into(),
        functions: Ok(vec![Function {
            name: "refund".into(),
            arguments: "int8".into(),
            returns: None,
            comment: None,
            extension: None,
        }]),
        types: Ok(vec![UserType {
            name: "payment_status".into(),
            kind: TypeKind::Enum,
            comment: None,
            extension: None,
        }]),
        ..Schema::new("public")
    };
    let mut list = schema_list(&[Schema::new("audit"), public.clone()]);
    list.path = vec!["public".into()];
    list.schemas[0].no_access = Some(NoAccess {
        role: "reader".into(),
        owner: "owner".into(),
        remedy: "GRANT USAGE ON SCHEMA audit TO reader;".into(),
    });
    (list, public)
}

fn given_catalog() -> GivenCatalog {
    GivenCatalog {
        open: "public".into(),
        closed: "audit".into(),
        missing: "nowhere".into(),
    }
}

/// Like [`catalog`], with what only BigQuery has: nothing of its columns is known before it is read alone.
fn with_daily_tables() -> (SchemaList, Schema) {
    let (mut list, mut public) = catalog();
    let days = [(2027, 1, 2), (2027, 1, 1), (2026, 12, 30)];
    let days = days.map(|(year, month, day)| Day::new(year, month, day).unwrap());
    let daily = Relation {
        days: Some(Days {
            prefix: "events_".into(),
            all: days.into(),
        }),
        clustering: vec!["who".into()],
        partition_column: Some(PartitionColumn {
            name: "_PARTITIONTIME".into(),
            needs_filter: true,
        }),
        ..table("public", "events_*", &[("who", "text")])
    };
    public.relations.insert(2, daily.into());
    list.schemas[1].tables = list.schemas[1].tables.map(|all| all + 1);
    (list, public)
}

/// Also lets every table of it be read.
fn contain(fake: &FakeConnector, list: SchemaList, contents: Vec<Schema>) {
    for one in contents.iter().flat_map(|schema| &schema.relations) {
        let text = FakeLanguage.build(&StatementWish::OpenTable(one.relation.clone()));
        let columns = one.known_columns().iter();
        let columns = columns.map(|one| column(&one.name, &one.type_name, ColumnKind::Integer));
        let rows = script().made(columns.collect(), 0, |_| unreachable!("there are no rows"));
        fake.on(text.trim_end_matches(';'), rows);
    }
    // Takes some time, so that a cancel can come in the middle.
    let slowly = script()
        .rows(1)
        .wait(Duration::from_millis(5))
        .rows(1)
        .wait(Duration::from_millis(5));
    for schema in &contents {
        fake.on_catalog(CatalogScope::Schema(schema.name.clone()), slowly.clone());
    }
    fake.set_catalog(list, contents);
}

#[tokio::test(start_paused = true)]
async fn the_fake_connector_keeps_the_contract_of_the_catalog() {
    let (fake, given) = fake_and_given();
    let (list, public) = catalog();
    contain(&fake, list, vec![public]);
    contract::check_catalog(&fake, &given, &given_catalog()).await;
    assert_eq!(fake.open_sessions(), 0);
}

#[tokio::test(start_paused = true)]
async fn the_contract_of_the_catalog_fits_a_server_that_tells_columns_later() {
    let (fake, given) = fake_and_given();
    let (list, public) = with_daily_tables();
    contain(&fake, list, vec![public]);
    fake.tell_columns_later();
    contract::check_catalog(&fake, &given, &given_catalog()).await;
}

/// A connector that says something about the schemas that cannot be true.
#[tokio::test(start_paused = true)]
async fn a_catalog_that_contradicts_itself_is_found() {
    type Break = fn(&mut SchemaList, &mut Schema, &mut Vec<Schema>);
    fn relation(schema: &mut Schema, at: usize) -> &mut Relation {
        Arc::make_mut(&mut schema.relations[at])
    }
    let cases: [(Break, &str); 17] = [
        (
            |list, _, _| list.schemas.reverse(),
            "the schemas come once, with those that are closed: schemas out of order",
        ),
        (
            |list, _, _| list.path.insert(0, "audit".into()),
            "the schemas come once, with those that are closed: the path leads to audit",
        ),
        (
            |list, _, _| list.schemas[0].no_access = None,
            "the schemas come once, with those that are closed: the closed schema does not say so",
        ),
        (
            |list, _, _| {
                let closed = list.schemas[0].no_access.as_mut();
                closed.unwrap().remedy = "".into();
            },
            "the schemas come once, with those that are closed: the closed schema has no remedy",
        ),
        (
            |list, _, _| list.schemas[1].tables = Some(5),
            "a schema is complete and agrees with itself: assertion `left == right` failed: the number",
        ),
        (
            |_, public, _| public.relations.reverse(),
            "a schema is complete and agrees with itself: relations out of order",
        ),
        (
            |_, public, _| relation(public, 1).keys[0].columns = vec!["gone".into()],
            "a schema is complete and agrees with itself: customers has no column gone",
        ),
        (
            |_, public, _| {
                let KeyKind::Foreign { columns, .. } = &mut relation(public, 0).keys[0].kind else {
                    unreachable!()
                };
                columns.push("email".into());
            },
            "a schema is complete and agrees with itself: assertion `left == right` failed: Order Items: the two sides",
        ),
        (
            |_, public, _| {
                let key = relation(public, 0).keys[0].name.clone();
                relation(public, 0).indexes[0].name = key;
            },
            "a schema is complete and agrees with itself: Order Items: an index of a key is listed twice",
        ),
        (
            |list, public, _| {
                list.schemas[1].tables = Some(4);
                let part = table("public", "payments_2026", &[("id", "int8")]);
                public.relations.push(part.into());
            },
            "a schema is complete and agrees with itself: the partition payments_2026 stands beside",
        ),
        (
            |_, public, _| {
                let partitions = relation(public, 2).partitions.as_mut();
                partitions.unwrap().all[0].rows = None;
            },
            "a schema is complete and agrees with itself: assertion `left == right` failed: the rows of payments",
        ),
        (
            |_, public, _| public.types = Ok(Vec::new()),
            "a schema is complete and agrees with itself: a type is missing",
        ),
        (
            |_, _, others| others.push(Schema::new("nowhere")),
            "a schema that does not exist is an error: expected an error of the server",
        ),
        (
            |_, public, _| relation(public, 1).clustering = vec!["gone".into()],
            "a schema is complete and agrees with itself: customers has no column gone",
        ),
        (
            |list, public, _| {
                (*list, *public) = with_daily_tables();
                let days = relation(public, 2).days.as_mut();
                days.unwrap().all.reverse();
            },
            "a schema is complete and agrees with itself: events_*: days out of order",
        ),
        (
            |list, public, _| {
                (*list, *public) = with_daily_tables();
                relation(public, 2).relation.name = "events_".into();
            },
            "a schema is complete and agrees with itself: assertion `left == right` failed: the name of daily",
        ),
        (
            |_, public, _| relation(public, 1).columns = None,
            "a schema is complete and agrees with itself: customers alone has no columns either",
        ),
    ];
    for (break_it, rule) in cases {
        let (fake, given) = fake_and_given();
        let ((mut list, mut public), mut others) = (catalog(), Vec::new());
        break_it(&mut list, &mut public, &mut others);
        others.push(public);
        contain(&fake, list, others);
        expect_found(fake, given, rule).await;
    }
}

async fn expect_found(connector: impl Connector + 'static, given: Given, rule: &str) {
    let checks = tokio::spawn(async move {
        contract::check_catalog(&connector, &given, &given_catalog()).await;
    });
    let Err(error) = checks.await else {
        panic!("nobody noticed what belongs to {rule:?}");
    };
    let message = error.into_panic().downcast::<String>().unwrap();
    let expected = format!("The connector breaks its contract. {rule}");
    assert!(
        message.starts_with(&expected),
        "not {rule:?} but {message:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn every_fault_in_reading_the_catalog_is_found_by_its_rule() {
    let cases = [
        (
            Fault::ForgetsTheFunctions,
            "a schema is complete and agrees with itself: the functions never came",
        ),
        (
            Fault::SendsTypesTwice,
            "a schema is complete and agrees with itself: a list came twice",
        ),
        (
            Fault::ClosedLooksEmpty,
            "a closed schema is an error and not an empty one: expected an error of the server",
        ),
        (
            Fault::DeadAfterAnError,
            "a schema that does not exist is an error: assertion `left == right` failed: the next statement",
        ),
        (
            Fault::QuotesNothing,
            "every table can be opened under its name: SELECT * FROM public.Order Items",
        ),
        (
            Fault::OtherNamesOfTypes,
            "every table can be opened under its name: assertion `left == right` failed: SELECT * FROM public.\"Order Items\": the type of id",
        ),
        (
            Fault::ACancelledReadingLooksWhole,
            "a reading that was cancelled is never a whole one: assertion `left == right` failed: it ended well",
        ),
        (
            Fault::DeadAfterACancel,
            "a reading that was cancelled is never a whole one: assertion `left == right` failed: the next statement",
        ),
        (
            Fault::HidesTheCancel,
            "a reading that was cancelled is never a whole one: expected what the server said",
        ),
        (
            Fault::AlwaysTheSameTable,
            "one relation is the same alone as in its schema: assertion `left == right` failed: another one came for customers",
        ),
        (
            Fault::NoTableIsNothing,
            "a relation that does not exist is an error: expected an error of the server",
        ),
    ];
    for (fault, rule) in cases {
        let (fake, given) = fake_and_given();
        let (list, public) = catalog();
        contain(&fake, list, vec![public]);
        let faulty = Faulty {
            fake,
            fault,
            one_at_a_time: Arc::default(),
        };
        expect_found(faulty, given, rule).await;
    }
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
    ForgetsTheFunctions,
    SendsTypesTwice,
    ClosedLooksEmpty,
    QuotesNothing,
    OtherNamesOfTypes,
    ACancelledReadingLooksWhole,
    DeadAfterACancel,
    HidesTheCancel,
    AlwaysTheSameTable,
    NoTableIsNothing,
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
            Fault::HidesTheCancel,
            "a cancel ends a statement that is at work: assertion `left == right` failed: nobody can tell",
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
        match self.fault {
            Fault::QuotesNothing => Arc::new(Unquoted),
            _ => self.fake.language(),
        }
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

struct Unquoted;

impl Language for Unquoted {
    fn split(&self, text: &str) -> Vec<StatementSpan> {
        FakeLanguage.split(text)
    }

    fn quick_look(&self, statement: &str) -> QuickLook {
        FakeLanguage.quick_look(statement)
    }

    fn build(&self, wish: &StatementWish) -> String {
        FakeLanguage.build(wish).replace('"', "")
    }

    fn name(&self, name: &RelationRef) -> String {
        FakeLanguage.name(name).replace('"', "")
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
        self.hidden(end)
    }

    async fn catalog(
        &self,
        scope: &CatalogScope,
        found: &mut dyn CatalogSink,
    ) -> Result<(), RunError> {
        let fault = self.fault;
        let mut between = FaultyCatalog { found, fault };
        let first = CatalogScope::Relation {
            schema: "public".into(),
            name: "Order Items".into(),
        };
        let scope = match scope {
            CatalogScope::Relation { .. } if fault == Fault::AlwaysTheSameTable => &first,
            scope => scope,
        };
        let end = self.inner.catalog(scope, &mut between).await;
        let was_cancelled = matches!(&end, Err(RunError::Database(error)) if error.code == "57014");
        if end.is_err() && fault == Fault::DeadAfterAnError
            || was_cancelled && fault == Fault::DeadAfterACancel
        {
            self.dead.store(true, Ordering::Relaxed);
        }
        if was_cancelled && fault == Fault::ACancelledReadingLooksWhole {
            between.take(CatalogPart::Functions(Ok(Vec::new())));
            between.take(CatalogPart::Types(Ok(Vec::new())));
            return Ok(());
        }
        match scope {
            CatalogScope::Schema(name) if name == "audit" && fault == Fault::ClosedLooksEmpty => {
                Ok(())
            }
            CatalogScope::Relation { .. } if fault == Fault::NoTableIsNothing => Ok(()),
            _ => self.hidden(end),
        }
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

impl FaultySession {
    /// As if the code of PostgreSQL were enough.
    fn hidden<T>(&self, mut end: Result<T, RunError>) -> Result<T, RunError> {
        if let (Fault::HidesTheCancel, Err(RunError::Database(error))) = (self.fault, &mut end)
            && error.code == "57014"
        {
            error.cause = None;
        }
        end
    }
}

struct FaultyCatalog<'a> {
    found: &'a mut dyn CatalogSink,
    fault: Fault,
}

impl CatalogSink for FaultyCatalog<'_> {
    fn take(&mut self, mut part: CatalogPart) {
        match (self.fault, &mut part) {
            (Fault::OtherNamesOfTypes, CatalogPart::Relations(some)) => {
                let columns = some.iter_mut().flat_map(|one| &mut one.columns).flatten();
                columns.for_each(|one| one.type_name += " (our name)");
            }
            (Fault::ForgetsTheFunctions, CatalogPart::Functions(_)) => return,
            (Fault::SendsTypesTwice, CatalogPart::Types(_)) => self.found.take(part.clone()),
            _ => {}
        }
        self.found.take(part);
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
