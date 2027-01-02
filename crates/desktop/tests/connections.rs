//! What a server has to do with passwords and with connections that nobody wants any more, through everything but the
//! window: PostgreSQL itself says who came, and how many are still there.
#![cfg(test)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs, process};

use tandem_connector_postgres::PostgresConnector;
use tandem_connector_postgres::sources::Places;
use tandem_policy::Gate;
use tandem_runtime::{Answers, CatalogScope, CatalogView, Cell, Ids, Parts, Runtime, Sought};
use tandem_store::Store;
use tandem_testkit::connector_api::{PostgresConfig, Secret, SourceConfig, TlsMode};
use tandem_testkit::core::{
    Actor, AgentStore, AuditEntry, AuditLog, CallId, CancelReason, ClientId, Command, Conclusion,
    ConnectCause, Environment, Extent, KeepPassword, PasswordAnswer, PasswordChange, PasswordNeed,
    PasswordQuestion, PasswordState, Reply, RunEnd, RunError, RunId, RunLimits, RunState,
    RunTarget, Source, SourceId, SourceStore, StoreError, StoredAgents, StoredSources,
    StoredWorkspace, TabId, Timestamp, Workspace, WorkspaceId, WorkspaceStore,
};
use tandem_testkit::{Database, DifficultServer, Login, on_each_version};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const SECOND: Duration = Duration::from_secs(1);

/// The real file, and a keychain that is not the one of this machine.
struct Kept {
    store: Store,
    /// It tells whoever listens what it holds.
    keychain: watch::Sender<BTreeMap<SourceId, (SourceConfig, Secret)>>,
}

impl SourceStore for Kept {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        self.store.sources()
    }

    fn save_source(&self, source: &Source) -> Result<(), StoreError> {
        self.store.save_source(source)
    }

    fn save_sources(&self, sources: &StoredSources) -> Result<(), StoreError> {
        self.store.save_sources(sources)
    }

    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError> {
        self.keychain.send_modify(|all| {
            all.insert(source, (login.clone(), password.clone()));
        });
        Ok(())
    }

    fn password(
        &self,
        source: SourceId,
        login: &SourceConfig,
    ) -> Result<Option<Secret>, StoreError> {
        let found = self.keychain.borrow().get(&source).cloned();
        let found =
            found.filter(|(given_for, _)| given_for.password_login() == login.password_login());
        Ok(found.map(|(_, password)| password))
    }

    fn remove_password(&self, source: SourceId) -> Result<(), StoreError> {
        self.keychain.send_modify(|all| {
            all.remove(&source);
        });
        Ok(())
    }

    fn remove_source(&self, source: SourceId) -> Result<(), StoreError> {
        self.store.remove_source(source)
    }
}

impl WorkspaceStore for Kept {
    fn workspace(&self, id: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError> {
        self.store.workspace(id)
    }

    fn save_workspace(
        &self,
        now: &StoredWorkspace,
        before: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError> {
        self.store.save_workspace(now, before)
    }
}

impl AgentStore for Kept {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        self.store.agents()
    }

    fn save_agents(
        &self,
        now: &StoredAgents,
        before: Option<&StoredAgents>,
    ) -> Result<(), StoreError> {
        self.store.save_agents(now, before)
    }
}

impl AuditLog for Kept {
    fn record(&self, entry: &AuditEntry) -> Result<CallId, StoreError> {
        self.store.record(entry)
    }

    fn conclude(&self, call: CallId, conclusion: &Conclusion) -> Result<(), StoreError> {
        self.store.conclude(call, conclusion)
    }

    fn last_calls(&self, client: ClientId, most: usize) -> Result<Vec<AuditEntry>, StoreError> {
        self.store.last_calls(client, most)
    }

    fn calls_since(&self, client: ClientId, since: Timestamp) -> Result<u64, StoreError> {
        self.store.calls_since(client, since)
    }
}

/// What the window does: it applies commands, hands on the effects, and listens.
struct App {
    workspace: Workspace,
    runtime: Runtime,
    answers: Answers,
    ids: Ids,
    kept: Arc<Kept>,
    folder: PathBuf,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl App {
    fn start() -> Self {
        static COUNT: Mutex<u32> = Mutex::new(0);
        let number = {
            let mut count = COUNT.lock().unwrap();
            *count += 1;
            *count
        };
        let name = format!("tandem-connections-{}-{number}", process::id());
        let folder = env::temp_dir().join(name);
        let kept = Arc::new(Kept {
            store: Store::open(&folder).unwrap(),
            keychain: watch::Sender::default(),
        });
        let ids = Ids::open(&folder, &kept.store.stored().unwrap()).unwrap();
        let parts = Parts {
            postgres: Arc::new(PostgresConnector::new(Places::of_this_machine())),
            store: kept.clone(),
            ids: ids.clone(),
        };
        let (runtime, answers) = Runtime::start(&Handle::current(), parts);
        Self {
            workspace: Workspace::new(Vec::new()),
            runtime,
            answers,
            ids,
            kept,
            folder,
        }
    }

    fn press(&mut self, command: Command) -> Reply {
        let envelope = self.ids.envelope(Actor::Human, command);
        let applied = self.workspace.apply(envelope, &Gate).unwrap();
        self.runtime.carry_out(applied.effects);
        applied.reply
    }

    fn add(&mut self, login: Login) -> SourceId {
        let add = Command::AddSource {
            name: "a server".into(),
            environment: Environment::Local,
            config: login.config,
            password: login.password,
            group: None,
        };
        match self.press(add) {
            Reply::SourceAdded(source) => source,
            other => panic!("{other:?}"),
        }
    }

    fn change(&mut self, source: SourceId, config: SourceConfig) {
        self.press(Command::ChangeSource {
            source,
            name: "a server".into(),
            environment: Environment::Local,
            config,
            password: PasswordChange::Keep,
        });
    }

    fn tab(&mut self, source: SourceId, text: &str) -> TabId {
        let open = Command::OpenTab {
            source,
            title: None,
            text: text.into(),
        };
        match self.press(open) {
            Reply::TabOpened { tab, .. } => tab,
            other => panic!("{other:?}"),
        }
    }

    fn run(&mut self, tab: TabId) -> RunId {
        let revision = self.workspace.tab(tab).unwrap().revision;
        let run = Command::RunTab {
            tab,
            revision,
            target: RunTarget::All,
            limits: RunLimits::rows(1_000),
            reason: None,
        };
        match self.press(run) {
            Reply::RunStarted(run) => run,
            other => panic!("{other:?}"),
        }
    }

    async fn hear(&mut self) {
        let envelope = self.answers.next().await.unwrap();
        // One that passed a command of ours is refused, and that is no fault.
        if let Ok(applied) = self.workspace.apply(envelope, &Gate) {
            self.runtime.carry_out(applied.effects);
        }
    }

    async fn until<T>(&mut self, met: impl Fn(&Self) -> Option<T>) -> T {
        let met = timeout(30 * SECOND, async {
            loop {
                if let Some(met) = met(self) {
                    return met;
                }
                self.hear().await;
            }
        });
        met.await.expect("it takes half a minute")
    }

    async fn until_over(&mut self, run: RunId) -> RunEnd {
        self.until(|app| match &app.workspace.run(run)?.state {
            RunState::Finished(end) => Some(end.clone()),
            _ => None,
        })
        .await
    }

    async fn until_asked(&mut self, source: SourceId) -> PasswordQuestion {
        self.until(|app| {
            let question = app.workspace.password_question(source).cloned();
            question.filter(|question| !question.answered)
        })
        .await
    }

    async fn until_stored(&mut self, source: SourceId) {
        self.until(|app| {
            let state = app.workspace.source(source)?.password;
            (state == PasswordState::InKeychain).then_some(())
        })
        .await;
    }

    async fn listen_for(&mut self, time: Duration) {
        let listen = async {
            loop {
                self.hear().await;
            }
        };
        let _ = timeout(time, listen).await;
    }

    fn answer(&mut self, source: SourceId, password: &Option<Secret>) {
        let answer = PasswordAnswer::Use {
            password: password.clone().unwrap(),
            keep: KeepPassword::InKeychain,
        };
        self.press(Command::AnswerPassword { source, answer });
    }

    fn in_keychain(&self, source: SourceId) -> Option<Secret> {
        let keychain = self.kept.keychain.borrow();
        keychain.get(&source).map(|(_, password)| password.clone())
    }

    /// Nobody waits for the keychain: it can ask the human before it lets go of a password.
    async fn until_out_of_the_keychain(&self, source: SourceId) {
        let mut keychain = self.kept.keychain.subscribe();
        let gone = keychain.wait_for(|all| !all.contains_key(&source));
        let gone = timeout(30 * SECOND, gone).await;
        drop(gone.expect("it stays for half a minute").unwrap());
    }

    /// The only cell of a run that is over.
    fn cell(&self, run: RunId) -> String {
        let rows = self.runtime.results().rows(run).unwrap();
        match rows.cell(0, 0) {
            Some(Cell::Text(text)) => text.to_owned(),
            other => panic!("{other:?}"),
        }
    }

    async fn ask(&mut self, source: SourceId, text: &str) -> String {
        let tab = self.tab(source, text);
        let run = self.run(tab);
        assert_eq!(self.until_over(run).await, ALL);
        let cell = self.cell(run);
        self.press(Command::CloseTab { tab });
        cell
    }

    /// As many connections as this, and the tabs say the same. A server needs a moment to notice that one is gone.
    async fn until_connected(&mut self, db: &Database, wanted: usize) {
        let start = Instant::now();
        loop {
            self.listen_for(SECOND / 50).await;
            let tabs = self.workspace.tabs().iter();
            let told = tabs.filter(|tab| self.workspace.session(tab.id).is_some());
            let seen = (told.count(), roles(db).await.len());
            if seen == (wanted, wanted) {
                return;
            }
            assert!(
                start.elapsed() < 10 * SECOND,
                "{seen:?} are connected, and not {wanted}"
            );
        }
    }
}

/// Who is connected, from us.
async fn roles(db: &Database) -> Vec<String> {
    let roles = db
        .value(
            "SELECT coalesce(string_agg(usename, ' ' ORDER BY usename), '') FROM pg_stat_activity
             WHERE application_name = 'Tandem' AND datname = current_database()",
        )
        .await;
    roles.split_whitespace().map(str::to_owned).collect()
}

fn postgres(login: Login) -> PostgresConfig {
    let SourceConfig::Postgres(config) = login.config else {
        panic!("not PostgreSQL")
    };
    config
}

/// One that is done, one that waits at its limit in an open transaction, and one that the server still works on.
const STATEMENTS: [&str; 3] = [
    "SELECT 1",
    "SELECT * FROM generate_series(1, 1000000)",
    "SELECT 1, pg_sleep(600)",
];

async fn at_work(app: &mut App, run: RunId, text: &str) {
    if text == STATEMENTS[2] {
        app.until(|app| {
            let state = &app.workspace.run(run)?.state;
            (*state != RunState::Queued).then_some(())
        })
        .await;
        return;
    }
    app.until(|app| {
        let state = &app.workspace.run(run)?.state;
        matches!(state, RunState::Finished(_) | RunState::Paused { .. }).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_moving_and_ending_leave_no_connection_on_the_server() {
    on_each_version(async |db| {
        let mut app = App::start();
        let source = app.add(db.login());
        let other = app.add(db.login());
        let close = |tab| Command::CloseTab { tab };
        let elsewhere = |tab| Command::SetTabSource { tab, source: other };
        let end = |tab| Command::EndSession { tab };
        let ways: [&dyn Fn(TabId) -> Command; 3] = [&close, &elsewhere, &end];
        for (number, way) in ways.into_iter().enumerate() {
            for text in STATEMENTS {
                let tab = app.tab(source, text);
                let run = app.run(tab);
                at_work(&mut app, run, text).await;
                app.until_connected(&db, 1).await;
                app.press(way(tab));
                if number == 2 && text != STATEMENTS[0] {
                    // "A run that is still on it ends first."
                    app.listen_for(SECOND / 4).await;
                    assert_eq!(roles(&db).await.len(), 1, "{text}");
                    app.press(Command::CancelRun { run });
                }
                app.until_connected(&db, 0).await;
                app.until_over(run).await;
                if app.workspace.tab(tab).is_some() {
                    app.press(Command::CloseTab { tab });
                }
            }
        }
    })
    .await;
}

/// The human closes tabs while they connect, at any moment of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connection_that_comes_too_late_is_not_left_on_the_server() {
    on_each_version(async |db| {
        let mut app = App::start();
        let source = app.add(db.login());
        for step in 0..40_u32 {
            let tab = app.tab(source, "SELECT 1");
            app.run(tab);
            app.listen_for(Duration::from_micros(250) * step).await;
            app.press(Command::CloseTab { tab });
        }
        app.until_connected(&db, 0).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_removed_source_leaves_no_connection_and_does_not_come_back() {
    on_each_version(async |db| {
        let mut app = App::start();
        let mut login = db.login();
        login.password = Some(Secret::new("not asked for"));
        let source = app.add(login);
        app.until_stored(source).await;
        let mut runs = Vec::new();
        for text in STATEMENTS {
            let tab = app.tab(source, text);
            runs.push(app.run(tab));
            at_work(&mut app, runs[runs.len() - 1], text).await;
        }
        app.until_connected(&db, 3).await;
        app.press(Command::RemoveSource {
            source,
            leave_password: false,
        });
        app.until(|app| app.workspace.source(source).is_none().then_some(()))
            .await;
        assert_eq!(app.in_keychain(source), None);
        assert!(app.kept.sources().unwrap().readable.is_empty());
        app.until_connected(&db, 0).await;
        assert_eq!(app.until_over(runs[0]).await, ALL);
        assert_eq!(
            app.until_over(runs[1]).await,
            RunEnd::Succeeded(Extent::Limit),
            "its rows stay"
        );
        let end = app.until_over(runs[2]).await;
        assert_eq!(end, RunEnd::Cancelled(CancelReason::SourceChanged));
        assert_eq!(app.workspace.tabs().len(), 3);
    })
    .await;
}

impl App {
    /// As somebody does who unfolds the source and this schema in the tree.
    async fn unfold(&mut self, source: SourceId, schema: &str) -> Arc<CatalogView> {
        let (of, catalogs) = (self.source(source), self.runtime.catalogs().clone());
        catalogs.open(&of, CatalogScope::Schemas);
        catalogs.open(&of, CatalogScope::Schema(schema.into()));
        self.until(|_| {
            let view = catalogs.view(&of);
            let is_read = view.contents.get(schema)?.known.is_some();
            (is_read && view.schemas.known.is_some()).then_some(view)
        })
        .await
    }

    fn source(&self, source: SourceId) -> Arc<Source> {
        self.workspace.source(source).unwrap().clone()
    }

    /// The same for the connection of the catalog, which belongs to no tab.
    async fn until_the_catalog_is_connected(&mut self, db: &Database, wanted: &[&str]) {
        let start = Instant::now();
        loop {
            self.listen_for(SECOND / 50).await;
            let seen = roles(db).await;
            if seen == wanted {
                return;
            }
            let waited = start.elapsed();
            assert!(waited < 10 * SECOND, "{seen:?}, and not {wanted:?}");
        }
    }
}

/// Nobody sees this connection, so nobody else would miss that it stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_catalog_leaves_when_its_source_changes_or_goes() {
    on_each_version(async |db| {
        db.execute("CREATE TABLE orders (id int)").await;
        let (one, two) = (db.role("one").await, db.role("two").await);
        let mut app = App::start();
        let source = app.add(db.login_as(&one));
        let known = app.unfold(source, "public").await;
        app.until_the_catalog_is_connected(&db, &[&one]).await;

        // Another password, which this server does not ask for. What is known stays.
        app.press(Command::SetPassword {
            source,
            password: Secret::new("another one"),
        });
        app.until_the_catalog_is_connected(&db, &[]).await;
        let of = app.source(source);
        assert_eq!(app.runtime.catalogs().view(&of), known);
        let scope = CatalogScope::Schema("public".into());
        app.runtime.catalogs().read_again(&of, scope);
        app.until_the_catalog_is_connected(&db, &[&one]).await;

        let role = postgres(db.login_as(&two));
        let host = PostgresConfig {
            host: "localhost".into(),
            ..role.clone()
        };
        let database = PostgresConfig {
            database: "postgres".into(),
            ..role.clone()
        };
        for config in [role, host, database] {
            app.change(source, SourceConfig::Postgres(config.clone()));
            let view = app.runtime.catalogs().view(&app.source(source));
            assert_eq!(*view, CatalogView::default(), "it is of another place");
            app.until_the_catalog_is_connected(&db, &[]).await;
            let view = app.unfold(source, "public").await;
            let tables = &view.contents["public"].known.as_ref().unwrap().content;
            let is_here = config.database == db.name();
            let mut tables = tables.relations.iter();
            let orders = tables.find(|one| one.relation.name == "orders");
            assert_eq!(orders.is_some(), is_here);
            let expected: &[&str] = if is_here { &[&two] } else { &[] };
            app.until_the_catalog_is_connected(&db, expected).await;
        }

        app.change(source, db.login_as(&one).config);
        app.unfold(source, "public").await;
        app.until_the_catalog_is_connected(&db, &[&one]).await;
        app.press(Command::RemoveSource {
            source,
            leave_password: false,
        });
        app.until(|app| app.workspace.source(source).is_none().then_some(()))
            .await;
        app.until_the_catalog_is_connected(&db, &[]).await;
    })
    .await;
}

/// The server ends the connection itself, as it does when it starts again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_catalog_whose_connection_was_cut_still_answers_and_reads_again() {
    on_each_version(async |db| {
        db.execute("CREATE TABLE orders (id int)").await;
        let mut app = App::start();
        let source = app.add(db.login());
        let known = app.unfold(source, "public").await;
        let cut = "SELECT count(pg_terminate_backend(pid))::text FROM pg_stat_activity
                   WHERE application_name = 'Tandem' AND datname = current_database()";
        assert_eq!(db.value(cut).await, "1");
        db.execute("ALTER TABLE orders RENAME TO order_notes").await;
        let (of, catalogs) = (app.source(source), app.runtime.catalogs().clone());
        assert_eq!(catalogs.view(&of), known, "with its age");

        // And here somebody runs into it. One reading is enough to know better.
        let tab = app.tab(source, "SELECT * FROM public.orders");
        let run = app.run(tab);
        let RunEnd::Failed(RunError::Database(error)) = app.until_over(run).await else {
            panic!("the table is there");
        };
        let name = |view: &CatalogView| {
            let content = view.contents["public"].known.clone().unwrap().content;
            content.relations[0].relation.name.clone()
        };
        app.until(|_| (name(&catalogs.view(&of)) == "order_notes").then_some(()))
            .await;
        let text = "SELECT * FROM public.orders";
        let missing = catalogs.missing(&of, Sought::Relation, text, error.position.unwrap());
        let missing = missing.unwrap();
        assert_eq!(
            (missing.name.as_str(), missing.not_in),
            ("orders", vec!["public".into()])
        );
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_a_change_the_next_run_comes_as_the_other_role() {
    on_each_version(async |db| {
        let (one, two) = (db.role("one").await, db.role("two").await);
        let mut app = App::start();
        let source = app.add(db.login_as(&one));
        let tab = app.tab(source, "SELECT current_user");
        let run = app.run(tab);
        assert_eq!(app.until_over(run).await, ALL);
        assert_eq!(app.cell(run), one);

        app.change(source, db.login_as(&two).config);
        app.listen_for(SECOND / 4).await;
        assert_eq!(roles(&db).await, [one], "the human can still decide");
        let run = app.run(tab);
        assert_eq!(app.until_over(run).await, ALL);
        assert_eq!(app.cell(run), two);
        app.until_connected(&db, 1).await;
        assert_eq!(roles(&db).await, [two]);
    })
    .await;
}

/// All that needs a server with a password, in one test, because only one at a time has that server. It has five
/// connections for everybody.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_wants_a_password_gets_what_was_typed_for_it_and_nothing_else() {
    let server = DifficultServer::take().await;
    let right = server.login().password;
    let mut app = App::start();
    let source = app.add(Login {
        password: None,
        ..server.login()
    });
    let tabs: Vec<_> = (0..4).map(|_| app.tab(source, "SELECT 1")).collect();
    let runs: Vec<_> = tabs.iter().map(|tab| app.run(*tab)).collect();
    let question = app.until_asked(source).await;
    assert!(
        matches!(&question.why, PasswordNeed::Missing(error) if error.cause == ConnectCause::WrongPassword),
        "{question:?}"
    );
    app.answer(source, &server.wrong_password().password);
    let question = app.until_asked(source).await;
    let PasswordNeed::Refused(error) = &question.why else {
        panic!("{question:?}");
    };
    assert_eq!(error.code.as_ref().unwrap().as_str(), "28P01");
    assert_eq!(app.in_keychain(source), None);
    app.answer(source, &right);
    for run in &runs {
        assert_eq!(app.until_over(*run).await, ALL);
    }
    app.until_stored(source).await;
    assert_eq!(app.in_keychain(source), right);

    // All four go, or the next ones would find no free slot.
    for tab in tabs {
        app.press(Command::CloseTab { tab });
    }
    let count = "SELECT count(*)::text FROM pg_stat_activity WHERE usename = 'shop'";
    let start = Instant::now();
    while app.ask(source, count).await != "1" {
        assert!(start.elapsed() < 10 * SECOND, "they are still connected");
        sleep(SECOND / 20).await;
    }

    // A change is tested with the password that is there, as long as it goes to where it was given for.
    let of = app.workspace.source(source).unwrap().clone();
    let tested = app.runtime.test_change(of.clone(), of.config.clone()).await;
    assert!(tested.is_ok(), "{tested:?}");
    let mut elsewhere = postgres(server.login());
    // The same server, and by its name nobody knows that.
    elsewhere.host = "127.0.0.1".into();
    elsewhere.tls = TlsMode::VerifyAuthority;
    let tested = app
        .runtime
        .test_change(of, SourceConfig::Postgres(elsewhere.clone()))
        .await;
    let error = tested.unwrap_err();
    let (cause, code) = (error.cause, error.code);
    assert_eq!((cause, code), (ConnectCause::WrongPassword, None));

    app.change(source, SourceConfig::Postgres(elsewhere));
    let tab = app.tab(source, "SELECT 1");
    let run = app.run(tab);
    let question = app.until_asked(source).await;
    assert!(
        matches!(question.why, PasswordNeed::Missing(_)),
        "it would have been taken, and nobody gave it for this host: {question:?}"
    );
    app.until_out_of_the_keychain(source).await;
    app.press(Command::AnswerPassword {
        source,
        answer: PasswordAnswer::DoNotConnect,
    });
    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Cancelled(CancelReason::NoPassword));

    let run = app.run(tab);
    app.until_asked(source).await;
    app.answer(source, &right);
    assert_eq!(app.until_over(run).await, ALL);
    app.until_stored(source).await;
    let said = format!("{:?}", (app.workspace.source(source), question));
    assert!(!said.contains(right.unwrap().expose()), "{said}");
}
