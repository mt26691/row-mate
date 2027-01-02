use std::future::{Future, pending};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Capabilities, CatalogPart, CatalogScope, CatalogSink, ConnectCause, ConnectError,
    Connector, DatabaseCause, DatabaseError, DatabaseReport, Extent, Findings, Flow, FoundSources,
    Language, Relation, RowSink, RunError, RunLimits, RunSummary, Schema, SchemaList, Secret,
    Session, SourceConfig, SourceDraft, SourceReport, Statement,
};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};

use crate::script::{Step, Table};
use crate::{FakeLanguage, Script, connect_error, database_error, listed, schema_list, script};

/// Rows in one batch, as `knowledge/ARCHITECTURE.md` has it for the real connector.
const BATCH: u64 = 500;

/// A connector without a server. The test says what each statement does:
///
/// ```
/// # use tandem_testkit::{FakeConnector, database_error, script};
/// let fake = FakeConnector::new();
/// fake.on("SELECT * FROM orders", script().rows(25_000));
/// fake.on("SELECT 1/0", script().fail(database_error("22012", "division by zero")));
/// ```
///
/// Clones are the same connector, so the test keeps one and hands on another. Everything can be changed while the
/// connector is in use, and counts for what starts afterwards.
///
/// It keeps to everything that is written at [`Connector`] and [`Session`], which [`crate::contract`] checks. It also
/// panics when its caller breaks those rules, such as with two statements at once in one session.
///
/// Waiting uses tokio's clock: with `#[tokio::test(start_paused = true)]` a minute takes no time. Outside tokio, for
/// example in a test of a screen, hold things back with a [`Gate`](crate::Gate) instead.
#[derive(Clone)]
pub struct FakeConnector(Arc<Mutex<Server>>);

struct Server {
    answers: Vec<Answers>,
    connecting: Script,
    password: Option<Secret>,
    wait_at_limit: Duration,
    capabilities: Capabilities,
    report: SourceReport,
    addresses: Vec<(String, SourceDraft)>,
    found: FoundSources,
    databases: Vec<String>,
    schemas: SchemaList,
    contents: Vec<Schema>,
    has_columns_later: bool,
    reading: Vec<(CatalogScope, Script)>,
    lines: Vec<Weak<Line>>,
    connections: usize,
    statements: Vec<String>,
    catalogs: Vec<CatalogScope>,
    cancels: usize,
}

type Answers = Arc<dyn Fn(&str) -> Option<Script> + Send + Sync>;

impl FakeConnector {
    /// Connects at once, without a password. Can cancel, as fast as PostgreSQL, and may need a password. It has no other
    /// capability. Contains an empty schema `public`.
    pub fn new() -> Self {
        let contents = vec![Schema::new("public")];
        Self(Arc::new(Mutex::new(Server {
            answers: Vec::new(),
            connecting: script(),
            password: None,
            wait_at_limit: Duration::from_secs(60),
            capabilities: Capabilities {
                transactions: false,
                cancel: Some(Duration::from_secs(5)),
                explain: false,
                time_range: false,
                follow: false,
                editable_rows: false,
                password: true,
                estimate: false,
                rows_later: false,
            },
            report: SourceReport {
                took: Duration::ZERO,
                found: Findings::Database(DatabaseReport {
                    server: "Fake server 1.0".into(),
                    tls: None,
                    role: "tester".into(),
                    readable_tables: 3,
                    writable_tables: 1,
                }),
            },
            addresses: Vec::new(),
            found: FoundSources {
                sources: Vec::new(),
                ignored: Vec::new(),
            },
            databases: vec!["test".into()],
            schemas: schema_list(&contents),
            contents,
            has_columns_later: false,
            reading: Vec::new(),
            lines: Vec::new(),
            connections: 0,
            statements: Vec::new(),
            catalogs: Vec::new(),
            cancels: 0,
        })))
    }

    /// What exactly this text does, from now on. A text that the test did not foresee is an error of the database.
    pub fn on(&self, statement: &str, script: Script) {
        let (expected, script) = (statement.to_owned(), script.for_statement());
        self.on_any(move |text| (text == expected).then(|| script.clone()));
    }

    /// What every text does for which `answer` has a script. The newest answer counts, also over [`Self::on`].
    pub fn on_any(&self, answer: impl Fn(&str) -> Option<Script> + Send + Sync + 'static) {
        self.server().answers.push(Arc::new(answer));
    }

    /// What happens before a connection stands, for `connect` and for `test`. It can wait, hold, hang, panic, or fail
    /// with a [`ConnectError`]:
    ///
    /// ```
    /// # use tandem_connector_api::ConnectCause;
    /// # use tandem_testkit::{FakeConnector, connect_error, script};
    /// # let fake = FakeConnector::new();
    /// fake.on_connect(script().fail(connect_error(ConnectCause::NoFreeSlot)));
    /// ```
    pub fn on_connect(&self, script: Script) {
        self.server().connecting = script.for_connecting();
    }

    /// Another password, or none, is [`ConnectCause::WrongPassword`].
    pub fn demand_password(&self, password: &str) {
        self.server().password = Some(Secret::new(password));
    }

    /// How long a run waits at its limit. 60 seconds unless told otherwise.
    pub fn wait_at_limit(&self, time: Duration) {
        self.server().wait_at_limit = time;
    }

    pub fn set_capabilities(&self, capabilities: Capabilities) {
        self.server().capabilities = capabilities;
    }

    /// What a successful `test` says. The time in it is always the measured one.
    pub fn set_report(&self, report: SourceReport) {
        self.server().report = report;
    }

    /// Reads this address as this draft. It understands no other.
    pub fn on_address(&self, address: &str, draft: SourceDraft) {
        self.server().addresses.push((address.to_owned(), draft));
    }

    pub fn set_found(&self, found: FoundSources) {
        self.server().found = found;
    }

    /// What the server contains. [`schema_list`] makes the list of it, and the test can change that, for example to
    /// close a schema. One that is listed and has no content is empty.
    ///
    /// ```
    /// # use tandem_testkit::{FakeConnector, schema_list, table};
    /// # use tandem_connector_api::Schema;
    /// let mut public = Schema::new("public");
    /// public.relations = vec![table("public", "orders", &[("id", "int8"), ("note", "text")]).into()];
    /// FakeConnector::new().set_catalog(schema_list(&[public.clone()]), vec![public]);
    /// ```
    pub fn set_catalog(&self, list: SchemaList, contents: Vec<Schema>) {
        let mut server = self.server();
        server.schemas = list;
        server.contents = contents;
    }

    /// From now on, a schema comes with the names of its relations only, and the rest with [`CatalogScope::Relation`].
    /// The list of schemas does not know how many tables they have. So it is in BigQuery.
    pub fn tell_columns_later(&self) {
        self.server().has_columns_later = true;
    }

    /// What the login may open, for [`Connector::databases`].
    pub fn set_databases(&self, databases: &[&str]) {
        let databases = databases.iter().map(|name| (*name).to_owned());
        self.server().databases = databases.collect();
    }

    /// What happens while this scope is read, from now on. `rows(100)` are its next 100 relations, and what is left
    /// comes at the end, unless the script fails.
    ///
    /// ```
    /// # use tandem_connector_api::CatalogScope;
    /// # use tandem_testkit::{FakeConnector, Gate, script};
    /// # let (fake, gate) = (FakeConnector::new(), Gate::new());
    /// // Half of the schema is there, and the rest waits for the test.
    /// fake.on_catalog(CatalogScope::Schema("public".into()), script().rows(600).hold(&gate));
    /// ```
    pub fn on_catalog(&self, scope: CatalogScope, script: Script) {
        self.server().reading.push((scope, script.for_statement()));
    }

    /// The network drops now, for every open session, whatever it is doing.
    pub fn lose_connections(&self) {
        for line in self.server().lines.drain(..) {
            if let Some(line) = line.upgrade() {
                line.0.send_modify(|state| state.lost = true);
            }
        }
    }

    /// Sessions that are connected now.
    pub fn open_sessions(&self) -> usize {
        let mut server = self.server();
        server
            .lines
            .retain(|line| line.upgrade().is_some_and(|line| !line.0.borrow().lost));
        server.lines.len()
    }

    /// Sessions that were ever opened.
    pub fn connections(&self) -> usize {
        self.server().connections
    }

    /// The text of every statement that was run, in the order of their starts.
    pub fn statements(&self) -> Vec<String> {
        self.server().statements.clone()
    }

    /// Every scope of the catalog that was read, in the order of their starts.
    pub fn catalogs(&self) -> Vec<CatalogScope> {
        self.server().catalogs.clone()
    }

    /// How often a session was asked to cancel, also when nothing ran.
    pub fn cancels(&self) -> usize {
        self.server().cancels
    }

    fn server(&self) -> MutexGuard<'_, Server> {
        // A panic in a test must not become a second one here.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn script_for(&self, statement: &str) -> Script {
        // Called without the lock, so that an answer may use the connector itself.
        let answers = self.server().answers.clone();
        answers
            .iter()
            .rev()
            .find_map(|answer| answer(statement))
            .map(Script::for_statement)
            // In the code, because nothing else of an error shows in `Debug`.
            .unwrap_or_else(|| {
                script().fail(database_error(
                    "FakeConnector: no script for this statement",
                    &format!("the test did not say what this does: {statement}"),
                ))
            })
    }

    async fn reach(&self, password: Option<&Secret>) -> Result<(), ConnectError> {
        let connecting = self.server().connecting.clone();
        for step in connecting.steps {
            match step {
                Step::Wait(time) => sleep(time).await,
                Step::Hold(gate) => gate.pass().await,
                Step::Hang => pending().await,
                Step::Fail(RunError::Connect(error)) => return Err(error),
                _ => panic!("the fake connector panics, as the test asked"),
            }
        }
        let server = self.server();
        if server.password.is_some() && server.password.as_ref() != password {
            return Err(connect_error(ConnectCause::WrongPassword));
        }
        Ok(())
    }
}

impl Default for FakeConnector {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Connector for FakeConnector {
    fn capabilities(&self) -> Capabilities {
        self.server().capabilities
    }

    fn language(&self) -> Arc<dyn Language> {
        Arc::new(FakeLanguage)
    }

    fn read_address(&self, address: &str) -> Result<SourceDraft, AddressError> {
        let server = self.server();
        let known = server
            .addresses
            .iter()
            .rev()
            .find(|(known, _)| known == address);
        known
            .map(|(_, draft)| draft.clone())
            .ok_or(AddressError::NotUnderstood)
    }

    async fn find_sources(&self) -> FoundSources {
        self.server().found.clone()
    }

    async fn test(
        &self,
        _to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError> {
        let start = Instant::now();
        self.reach(password).await?;
        Ok(SourceReport {
            took: start.elapsed(),
            ..self.server().report.clone()
        })
    }

    async fn connect(
        &self,
        _to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        self.reach(password).await?;
        let line = Arc::new(Line(watch::Sender::new(LineState::default())));
        let mut server = self.server();
        server.connections += 1;
        server.lines.push(Arc::downgrade(&line));
        Ok(Arc::new(FakeSession {
            connector: self.clone(),
            line,
        }))
    }

    async fn databases(
        &self,
        _to: &SourceConfig,
        password: Option<&Secret>,
        reach: Duration,
    ) -> Result<Vec<String>, ConnectError> {
        let reached = timeout(reach, self.reach(password)).await;
        reached.unwrap_or_else(|_| Err(connect_error(ConnectCause::NoAnswer)))?;
        Ok(self.server().databases.clone())
    }
}

struct FakeSession {
    connector: FakeConnector,
    line: Arc<Line>,
}

#[async_trait]
impl Session for FakeSession {
    async fn run(
        &self,
        statement: &Statement,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        let turn = self.line.begin()?;
        self.connector
            .server()
            .statements
            .push(statement.text.to_string());
        let script = self.connector.script_for(&statement.text);
        let end = self.play(script, limits, rows).await;
        turn.finish();
        end
    }

    async fn catalog(
        &self,
        scope: &CatalogScope,
        found: &mut dyn CatalogSink,
    ) -> Result<(), RunError> {
        let turn = self.line.begin()?;
        self.connector.server().catalogs.push(scope.clone());
        let end = self.look(scope, found).await;
        turn.finish();
        end
    }

    async fn cancel(&self) {
        self.connector.server().cancels += 1;
        self.line.0.send_if_modified(|state| {
            let running = state.doing == Doing::Running;
            state.cancelled |= running;
            running
        });
    }
}

impl FakeSession {
    async fn look(
        &self,
        scope: &CatalogScope,
        found: &mut dyn CatalogSink,
    ) -> Result<(), RunError> {
        let (script, mut schemas, contents, has_columns_later) = {
            let server = self.connector.server();
            let answer = server.reading.iter().rev().find(|(of, _)| of == scope);
            (
                answer.map_or_else(script, |(_, script)| script.clone()),
                server.schemas.clone(),
                server.contents.clone(),
                server.has_columns_later,
            )
        };
        let (schema, relations) = match scope {
            CatalogScope::Schemas => (None, Vec::new()),
            CatalogScope::Schema(name) => {
                let schema = open_schema(name, &schemas, contents)?;
                let relations = schema.relations.iter().map(|one| match has_columns_later {
                    true => listed(one),
                    false => Relation::clone(one),
                });
                let relations = relations.collect();
                (Some(schema), relations)
            }
            CatalogScope::Relation { schema, name } => {
                let schema = open_schema(schema, &schemas, contents)?;
                (None, vec![find_relation(&schema, name)?])
            }
        };
        let mut relations = relations.into_iter();
        let mut deaf = false;
        for step in script.steps {
            match step {
                Step::Wait(time) => self.line.unless_ended(deaf, sleep(time)).await?,
                Step::Hold(gate) => self.line.unless_ended(deaf, gate.pass()).await?,
                Step::Deaf => deaf = true,
                Step::Hang => return Err(self.line.lost().await),
                Step::Fail(error) => return Err(error),
                Step::LoseConnection => {
                    self.line.0.send_modify(|state| state.lost = true);
                    return Err(RunError::ConnectionLost);
                }
                Step::Panic => panic!("the fake connector panics, as the test asked"),
                Step::Table(table) => {
                    let next = relations.by_ref().take(table.count as usize).collect();
                    found.take(CatalogPart::Relations(next));
                }
            }
        }
        if *scope == CatalogScope::Schemas {
            if has_columns_later {
                schemas.schemas.iter_mut().for_each(|one| one.tables = None);
            }
            found.take(CatalogPart::Schemas(schemas));
        }
        let rest: Vec<_> = relations.collect();
        if !rest.is_empty() {
            found.take(CatalogPart::Relations(rest));
        }
        if let Some(schema) = schema {
            found.take(CatalogPart::Functions(schema.functions));
            found.take(CatalogPart::Types(schema.types));
        }
        Ok(())
    }

    async fn play(
        &self,
        script: Script,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        let mut progress = Progress {
            loaded: 0,
            limit: limits.max_rows(),
            has_columns: false,
            deaf: false,
        };
        for step in script.steps {
            match step {
                Step::Wait(time) => self.line.unless_ended(progress.deaf, sleep(time)).await?,
                Step::Hold(gate) => self.line.unless_ended(progress.deaf, gate.pass()).await?,
                Step::Deaf => progress.deaf = true,
                Step::Hang => return Err(self.line.lost().await),
                Step::Fail(error) => return Err(error),
                Step::LoseConnection => {
                    self.line.0.send_modify(|state| state.lost = true);
                    return Err(RunError::ConnectionLost);
                }
                Step::Panic => panic!("the fake connector panics, as the test asked"),
                Step::Table(table) => {
                    if let Some(extent) = self.send(&table, limits, &mut progress, rows).await? {
                        return Ok(RunSummary { extent });
                    }
                }
            }
        }
        if !progress.has_columns {
            rows.columns(Vec::new());
        }
        Ok(RunSummary {
            extent: Extent::All,
        })
    }

    /// `Some` if the run ends here, because nobody wants more.
    async fn send(
        &self,
        table: &Table,
        limits: RunLimits,
        progress: &mut Progress,
        rows: &mut dyn RowSink,
    ) -> Result<Option<Extent>, RunError> {
        if !progress.has_columns {
            rows.columns(table.columns.to_vec());
            progress.has_columns = true;
        }
        let mut sent = 0;
        while sent < table.count {
            if progress.loaded == progress.limit {
                let left = self.connector.server().wait_at_limit;
                let asked = timeout(left, rows.limit_reached(left));
                match self.line.unless_ended(false, asked).await {
                    Ok(Ok(Flow::GoOn)) => progress.limit += limits.page(),
                    Ok(Ok(Flow::Stop) | Err(_)) => return Ok(Some(Extent::Limit)),
                    Err(RunError::Database(_)) if progress.deaf => return Ok(Some(Extent::Limit)),
                    Err(error) => return Err(error),
                }
            }
            let count = BATCH
                .min(table.count - sent)
                .min(progress.limit - progress.loaded);
            let batch = table.records(sent..sent + count);
            // Not given up when the run is cancelled: only for `limit_reached` does the contract say that it is.
            if rows.rows(batch.into()).await == Flow::Stop {
                return Ok(Some(Extent::Memory));
            }
            sent += count;
            progress.loaded += count;
            // A sink that is always ready would otherwise keep a million rows in one turn of the executor.
            let others = tokio::task::yield_now();
            self.line.unless_ended(progress.deaf, others).await?;
        }
        Ok(None)
    }
}

fn open_schema(
    name: &str,
    schemas: &SchemaList,
    contents: Vec<Schema>,
) -> Result<Schema, RunError> {
    let listed = schemas.schemas.iter().find(|schema| schema.name == name);
    let content = contents.into_iter().find(|schema| schema.name == name);
    match (listed, content) {
        (Some(listed), _) if listed.no_access.is_some() => Err(said(
            "42501",
            &format!("permission denied for schema {name}"),
            DatabaseCause::MissingPrivilege,
        )),
        (None, None) => Err(said(
            "3F000",
            &format!("schema \"{name}\" does not exist"),
            DatabaseCause::DoesNotExist,
        )),
        (_, content) => Ok(content.unwrap_or_else(|| Schema::new(name))),
    }
}

fn find_relation(schema: &Schema, name: &str) -> Result<Relation, RunError> {
    let mut relations = schema.relations.iter();
    let found = relations.find(|one| one.relation.name == name);
    found.map(|one| Relation::clone(one)).ok_or_else(|| {
        said(
            "42P01",
            &format!("relation \"{}.{name}\" does not exist", schema.name),
            DatabaseCause::DoesNotExist,
        )
    })
}

/// What PostgreSQL says before anything has run.
fn said(code: &str, message: &str, cause: DatabaseCause) -> RunError {
    RunError::from(DatabaseError {
        cause: Some(cause),
        ran: false,
        ..database_error(code, message)
    })
}

struct Progress {
    loaded: u64,
    limit: u64,
    has_columns: bool,
    deaf: bool,
}

/// The connection of one session.
struct Line(watch::Sender<LineState>);

#[derive(Clone, Copy, Default)]
struct LineState {
    doing: Doing,
    cancelled: bool,
    lost: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Doing {
    #[default]
    Nothing,
    Running,
    /// A run was dropped or panicked.
    Unknown,
}

impl Line {
    fn begin(&self) -> Result<Turn<'_>, RunError> {
        let mut before = LineState::default();
        self.0.send_if_modified(|state| {
            before = *state;
            let free = state.doing == Doing::Nothing && !state.lost;
            if free {
                state.doing = Doing::Running;
                state.cancelled = false;
            }
            free
        });
        match before.doing {
            _ if before.lost => Err(RunError::ConnectionLost),
            Doing::Nothing => Ok(Turn(self)),
            Doing::Running => panic!("two statements at once in one session, see `Session`"),
            Doing::Unknown => panic!(
                "a run was dropped or panicked, so its session must be dropped too, see `Session::run`"
            ),
        }
    }

    /// Does `work`, or gives it up when the connection is lost, or the run cancelled and not `deaf`.
    async fn unless_ended<T>(
        &self,
        deaf: bool,
        work: impl Future<Output = T>,
    ) -> Result<T, RunError> {
        tokio::select! {
            biased;
            state = self.until(|state| state.lost || state.cancelled && !deaf) => Err(if state.lost {
                RunError::ConnectionLost
            } else {
                // What PostgreSQL says.
                RunError::from(DatabaseError {
                    cause: Some(DatabaseCause::Cancelled),
                    ..database_error("57014", "canceling statement due to user request")
                })
            }),
            done = work => Ok(done),
        }
    }

    async fn lost(&self) -> RunError {
        self.until(|state| state.lost).await;
        RunError::ConnectionLost
    }

    async fn until(&self, condition: impl Fn(&LineState) -> bool) -> LineState {
        let mut state = self.0.subscribe();
        let met = state.wait_for(|state| condition(state)).await;
        match met.map(|state| *state) {
            Ok(state) => state,
            // Only if the sender is gone, and that is `self`.
            Err(_) => pending().await,
        }
    }
}

/// One run. Dropped without [`Self::finish`], nobody knows what the session was in the middle of.
struct Turn<'a>(&'a Line);

impl Turn<'_> {
    fn finish(self) {
        self.0.0.send_modify(|state| state.doing = Doing::Nothing);
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.0.send_if_modified(|state| {
            let unfinished = state.doing == Doing::Running;
            if unfinished {
                state.doing = Doing::Unknown;
            }
            unfinished
        });
    }
}
