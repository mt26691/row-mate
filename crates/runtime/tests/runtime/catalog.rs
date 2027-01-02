//! What is known about a source, seen from where the tree stands.

use std::sync::Arc;
use std::time::Duration;

use tandem_core::{
    Command, ConnectCause, DatabaseCause, DatabaseError, Environment, KeepPassword, PasswordAnswer,
    PasswordChange, PasswordState, PostgresConfig, RunEnd, RunError, RunTarget, Secret, Source,
    SourceChange, SourceConfig, SourceId, TabId, TextEdit, TextRange, Timestamp,
};
use tandem_runtime::{
    Cached, CatalogScope, CatalogView, Catalogs, Reading, Relation, Sought, Thing, WhyNot,
};
use tandem_testkit::connector_api::{Connector, Schema, SchemaList};
use tandem_testkit::{
    FakeConnector, Gate, Script, Watch, connect_error, database_error, schema_list, script, table,
};
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep};

use crate::odd::{Odd, Way};
use crate::support::{App, FakeStore, Lock, Mood, config, limits, stored};

mod one_by_one;

const HOUR: Duration = Duration::from_secs(3600);

fn of(name: &str) -> CatalogScope {
    CatalogScope::Schema(name.into())
}

const SCHEMAS: CatalogScope = CatalogScope::Schemas;

fn schema(name: &str, tables: &[&str]) -> Schema {
    let mut schema = Schema::new(name);
    let relations = tables
        .iter()
        .map(|one| Arc::new(table(name, one, &[("id", "bigint")])));
    schema.relations = relations.collect();
    schema
}

/// With `public` as the path.
fn contains(fake: &FakeConnector, schemas: Vec<Schema>) {
    let list = SchemaList {
        path: vec!["public".into()],
        ..schema_list(&schemas)
    };
    fake.set_catalog(list, schemas);
}

/// Every statement succeeds.
fn shop() -> FakeConnector {
    let fake = FakeConnector::new();
    fake.on_any(|_| Some(script()));
    let public = schema("public", &["customers", "orders"]);
    contains(
        &fake,
        vec![
            schema("audit", &[]),
            schema("billing", &["invoices"]),
            public,
        ],
    );
    fake
}

trait Look {
    fn catalogs(&self) -> Catalogs;
    fn source(&self) -> Arc<Source>;
    fn view(&self) -> Arc<CatalogView> {
        self.catalogs().view(&self.source())
    }
    fn open(&self, scope: CatalogScope) {
        self.catalogs().open(&self.source(), scope);
    }
    fn read_again(&self, scope: CatalogScope) {
        self.catalogs().read_again(&self.source(), scope);
    }
}

impl Look for App {
    fn catalogs(&self) -> Catalogs {
        self.runtime().catalogs().clone()
    }

    fn source(&self) -> Arc<Source> {
        self.workspace.sources().next().unwrap().clone()
    }
}

fn is_quiet(view: &CatalogView) -> bool {
    fn quiet<T>(one: &Cached<T>) -> bool {
        !matches!(one.reading, Reading::UnderWay { .. })
    }
    let relations = view.relations.values().flat_map(|all| all.values());
    quiet(&view.schemas) && view.contents.values().all(quiet) && relations.into_iter().all(quiet)
}

/// Until nothing is read any more.
async fn settle(app: &mut App) -> Arc<CatalogView> {
    app.until(|app| is_quiet(&app.view())).await;
    app.view()
}

/// With everything in these schemas read, and that forgotten by the fake.
async fn opened(fake: &FakeConnector, schemas: &[&str]) -> App {
    let mut app = App::new(fake);
    open_all(&mut app, schemas).await;
    app
}

async fn open_all(app: &mut App, schemas: &[&str]) {
    app.open(SCHEMAS);
    for name in schemas {
        app.open(of(name));
    }
    let view = settle(app).await;
    for name in schemas {
        assert!(view.contents[*name].known.is_some(), "{name}");
    }
}

/// What was read after the first `count`.
fn read_since(fake: &FakeConnector, count: usize) -> Vec<CatalogScope> {
    fake.catalogs().split_off(count)
}

fn tables(view: &CatalogView, schema: &str) -> Vec<String> {
    let known = view.contents[schema].known.as_ref().unwrap();
    names(&known.content)
}

fn names(schema: &Schema) -> Vec<String> {
    let name = |one: &Arc<Relation>| one.relation.name.clone();
    schema.relations.iter().map(name).collect()
}

fn age<T>(cached: &Cached<T>) -> Timestamp {
    cached.known.as_ref().unwrap().at
}

/// Where a variable has the other name.
fn nothing_special() -> Script {
    script()
}

fn does_not_exist(at: Option<usize>) -> DatabaseError {
    DatabaseError {
        position: at,
        cause: Some(DatabaseCause::DoesNotExist),
        ran: false,
        ..database_error("42P01", "relation does not exist")
    }
}

/// In a tab of its own.
async fn run(app: &mut App, text: &str) -> RunEnd {
    let tab = app.tab(text);
    let run = app.run(tab);
    app.until_over(run).await
}

/// Statements of one tab.
struct InOneTab(TabId);

impl InOneTab {
    async fn run(&self, app: &mut App, text: &str) -> RunEnd {
        let tab = app.workspace.tab(self.0).unwrap();
        let edit = TextEdit {
            range: TextRange::new(0, tab.text.len()),
            text: text.into(),
        };
        let (base_revision, edits) = (tab.revision, vec![edit]);
        app.press(Command::EditTab {
            tab: self.0,
            base_revision,
            edits,
        });
        let run = app.run(self.0);
        app.until_over(run).await
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_is_read_before_somebody_opens_it() {
    let fake = shop();
    let mut app = App::new(&fake);
    run(&mut app, "SELECT 1").await;
    sleep(HOUR).await;
    assert_eq!((fake.catalogs(), fake.connections()), (vec![], 1));
    assert_eq!(*app.view(), CatalogView::default());

    app.open(SCHEMAS);
    // From the moment of the click, and before anything was done.
    assert_eq!(
        app.view().schemas.reading,
        Reading::UnderWay { so_far: None }
    );
    let view = settle(&mut app).await;
    let list = &view.schemas.known.as_ref().unwrap().content;
    let found: Vec<_> = list.schemas.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(found, ["audit", "billing", "public"]);
    assert!(view.contents.is_empty());

    app.open(of("public"));
    let view = settle(&mut app).await;
    assert_eq!(tables(&view, "public"), ["customers", "orders"]);
    assert!(age(&view.contents["public"]) >= age(&view.schemas));
    assert_eq!(fake.catalogs(), [SCHEMAS, of("public")]);
    // The tab has one session, and the catalog another one for everything.
    assert_eq!(fake.connections(), 2);

    // What is known is not read again only because somebody looks.
    let heard = app.heard.len();
    app.open(SCHEMAS);
    app.open(of("public"));
    sleep(Duration::from_secs(60)).await;
    assert_eq!(fake.catalogs().len(), 2);
    assert_eq!(app.view(), view);
    assert!(app.answers.try_next().is_none() && app.heard.len() == heard);
}

#[tokio::test(start_paused = true)]
async fn tables_can_be_used_while_others_are_on_their_way() {
    let (fake, gate) = (shop(), Gate::new());
    fake.on_catalog(of("public"), script().rows(1).hold(&gate));
    let mut app = App::new(&fake);
    app.open(of("public"));
    let so_far = |app: &App| match &app.view().contents["public"].reading {
        Reading::UnderWay { so_far } => so_far.clone(),
        _ => None,
    };
    app.until(|app| so_far(app).is_some()).await;
    assert_eq!(names(&so_far(&app).unwrap()), ["customers"]);
    assert!(app.view().contents["public"].known.is_none());
    let found = app.catalogs().search(&[app.source()], "o").await;
    let found = &found[0];
    assert_eq!((found.schemas[0].at, found.schemas[0].count()), (None, 1));
    assert_eq!(found.not_listed, Some(WhyNot::NeverAsked));

    gate.open();
    let view = settle(&mut app).await;
    assert_eq!(tables(&view, "public"), ["customers", "orders"]);
    assert_eq!(view.contents["public"].reading, Reading::Idle);
}

#[tokio::test(start_paused = true)]
async fn what_was_read_stays_until_the_new_answer_is_complete() {
    let (fake, gate) = (shop(), Gate::new());
    let mut app = opened(&fake, &["public"]).await;
    let before = app.view();
    contains(
        &fake,
        vec![schema("public", &["customers", "invoices", "orders"])],
    );
    fake.on_catalog(of("public"), script().rows(1).hold(&gate));
    app.read_again(of("public"));
    gate.reached().await;
    app.until(|app| !is_quiet(&app.view())).await;
    sleep(Duration::from_secs(1)).await;
    let now = &app.view().contents["public"];
    assert_eq!(now.known, before.contents["public"].known);
    assert_eq!(now.reading, Reading::UnderWay { so_far: None });

    gate.open();
    let after = settle(&mut app).await;
    assert_eq!(
        tables(&after, "public"),
        ["customers", "invoices", "orders"]
    );
    assert!(age(&after.contents["public"]) > age(&before.contents["public"]));
    // Who has drawn a table sees that it is the same one.
    let content = |view: &CatalogView| view.contents["public"].known.clone().unwrap().content;
    let (old, new) = (content(&before), content(&after));
    assert!(Arc::ptr_eq(&old.relations[0], &new.relations[0]));
    assert!(Arc::ptr_eq(&old.relations[1], &new.relations[2]));

    app.read_again(of("public"));
    let same = settle(&mut app).await;
    assert!(Arc::ptr_eq(&content(&same), &new));
    assert!(age(&same.contents["public"]) > age(&after.contents["public"]));
}

#[tokio::test(start_paused = true)]
async fn an_error_takes_nothing_away_and_says_why() {
    let denied = || DatabaseError {
        cause: Some(DatabaseCause::MissingPrivilege),
        ..database_error("42501", "permission denied")
    };
    for (script, error) in [
        (script().rows(1).fail(denied()), RunError::from(denied())),
        (script().lose_connection(), RunError::ConnectionLost),
        (script().rows(1).panic(), RunError::Broken),
    ] {
        // For the first time.
        let fake = shop();
        fake.on_catalog(of("public"), script.clone());
        let mut app = App::new(&fake);
        app.open(of("public"));
        let view = settle(&mut app).await;
        let now = &view.contents["public"];
        assert_eq!(
            (&now.known, &now.reading),
            (&None, &Reading::Failed(error.clone()))
        );
        let tried = fake.catalogs().len();
        // The human decides about another try.
        app.open(of("public"));
        sleep(HOUR).await;
        assert_eq!(fake.catalogs().len(), tried, "{error}");
        fake.on_catalog(of("public"), nothing_special());
        app.read_again(of("public"));
        let view = settle(&mut app).await;
        assert_eq!(tables(&view, "public"), ["customers", "orders"], "{error}");

        // And again.
        fake.on_catalog(of("public"), script);
        app.read_again(of("public"));
        let after = settle(&mut app).await;
        let now = &after.contents["public"];
        assert_eq!(now.known, view.contents["public"].known);
        assert_eq!(now.reading, Reading::Failed(error.clone()));
        // The session is used again only if it is in a state that we know.
        if matches!(error, RunError::Database(_)) {
            // The first one was closed in the hour in which nobody asked.
            assert_eq!((fake.connections(), fake.open_sessions()), (2, 1));
        } else {
            assert_eq!(fake.open_sessions(), 0, "{error}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn no_connection_is_an_error_too() {
    let fake = shop();
    fake.on_connect(script().fail(connect_error(ConnectCause::ClosedPort)));
    let mut app = App::new(&fake);
    app.open(SCHEMAS);
    app.open(of("public"));
    let view = settle(&mut app).await;
    let closed = RunError::Connect(connect_error(ConnectCause::ClosedPort));
    assert_eq!(view.schemas.reading, Reading::Failed(closed.clone()));
    assert_eq!(view.contents["public"].reading, Reading::Failed(closed));
}

fn typed(password: &str) -> PasswordAnswer {
    PasswordAnswer::Use {
        password: Secret::new(password),
        keep: KeepPassword::ThisSession,
    }
}

fn times_asked(app: &App) -> usize {
    let asked = |command: &Command| {
        matches!(
            command,
            Command::SourceChanged {
                change: SourceChange::Question(Some(question)),
                ..
            } if !question.answered
        )
    };
    let heard = app.heard.iter();
    heard.filter(|(_, command)| asked(command)).count()
}

#[tokio::test(start_paused = true)]
async fn the_tree_and_the_runs_share_one_question() {
    let fake = shop();
    fake.demand_password("right");
    let mut app = App::new(&fake);
    let source = app.source().id;
    app.open(SCHEMAS);
    app.open(of("public"));
    let question = app.until_asked(source).await;
    assert_eq!(question.run, None, "it stands in no tab");
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.listen_for(HOUR).await;
    assert!(
        !is_quiet(&app.view()),
        "somebody is asked, for as long as it takes"
    );
    assert_eq!((times_asked(&app), fake.connections()), (1, 0));
    app.answer(source, typed("right"));
    assert!(matches!(app.until_over(run).await, RunEnd::Succeeded(_)));
    let view = settle(&mut app).await;
    assert_eq!(tables(&view, "public"), ["customers", "orders"]);
    assert_eq!((times_asked(&app), fake.connections()), (1, 2));
}

#[tokio::test(start_paused = true)]
async fn who_does_not_want_to_connect_is_not_asked_again_by_itself() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    let (source, before) = (app.source().id, app.view());
    fake.lose_connections();
    fake.demand_password("right");
    app.read_again(of("public"));
    app.open(of("billing"));
    app.until_asked(source).await;
    app.answer(source, PasswordAnswer::DoNotConnect);
    let view = settle(&mut app).await;
    assert_eq!(view.contents["public"], before.contents["public"]);
    assert_eq!(view.contents["billing"], Cached::default());
    app.listen_for(HOUR).await;
    assert_eq!(times_asked(&app), 1);

    app.open(of("billing"));
    app.until_asked(source).await;
    app.answer(source, typed("right"));
    let view = settle(&mut app).await;
    assert_eq!(tables(&view, "billing"), ["invoices"]);
}

/// The server could take away what the old one was good for, and the human wants to know that the new one works.
#[tokio::test(start_paused = true)]
async fn another_password_needs_another_connection() {
    let set = |source| Command::SetPassword {
        source,
        password: Secret::new("new"),
    };
    let forget = |source| Command::ChangeSource {
        source,
        name: "stored".into(),
        environment: Environment::Local,
        config: config(),
        password: PasswordChange::Forget,
    };
    for command in [set as fn(SourceId) -> Command, forget] {
        let (fake, gate) = (shop(), Gate::new());
        let mut app = opened(&fake, &["public"]).await;
        let (source, before) = (app.source().id, app.view());
        app.press(command(source));
        app.listen_for(Duration::from_secs(1)).await;
        assert_eq!((fake.connections(), fake.open_sessions()), (1, 0));
        assert_eq!(app.view(), before, "it is the same database");

        // What is being read is read to its end, and what waits behind it comes with the new one.
        fake.on_catalog(of("public"), script().rows(1).hold(&gate));
        app.read_again(of("public"));
        app.open(of("billing"));
        gate.reached().await;
        app.press(command(source));
        app.listen_for(Duration::from_secs(1)).await;
        assert_eq!((fake.connections(), fake.open_sessions()), (2, 1));
        gate.open();
        let view = settle(&mut app).await;
        assert!(age(&view.contents["public"]) > age(&before.contents["public"]));
        assert_eq!(tables(&view, "billing"), ["invoices"]);
        assert_eq!((fake.connections(), fake.open_sessions()), (3, 1));
    }
}

#[tokio::test(start_paused = true)]
async fn whoever_comes_second_waits_for_the_first() {
    let (fake, gate) = (shop(), Gate::new());
    fake.on_catalog(SCHEMAS, script().hold(&gate));
    let mut app = App::new(&fake);
    for _ in 0..3 {
        app.open(SCHEMAS);
        app.open(of("public"));
        app.read_again(SCHEMAS);
        app.read_again(of("public"));
        app.catalogs().read_all_again(&app.source());
    }
    gate.reached().await;
    for _ in 0..3 {
        app.read_again(SCHEMAS);
        app.read_again(of("public"));
    }
    gate.open();
    settle(&mut app).await;
    sleep(HOUR).await;
    assert_eq!(fake.catalogs(), [SCHEMAS, of("public")]);
}

#[tokio::test(start_paused = true)]
async fn a_dead_session_is_noticed_by_the_next_question() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    let before = app.view();
    fake.lose_connections();
    sleep(Duration::from_secs(60)).await;
    assert_eq!(app.view(), before);
    let found = app.catalogs().search(&[app.source()], "orders").await;
    assert_eq!(
        found[0].schemas[0].at,
        Some(age(&before.contents["public"]))
    );
    assert_eq!(found[0].schemas[0].own[0].thing, Thing::Relation(1));

    app.read_again(of("public"));
    let after = settle(&mut app).await;
    assert!(age(&after.contents["public"]) > age(&before.contents["public"]));
    assert_eq!(after.contents["public"].reading, Reading::Idle);
    assert_eq!(fake.connections(), 2);

    // And if nobody is there any more.
    fake.lose_connections();
    fake.on_connect(script().fail(connect_error(ConnectCause::ClosedPort)));
    app.read_again(of("public"));
    let last = settle(&mut app).await;
    assert_eq!(
        last.contents["public"].known,
        after.contents["public"].known
    );
    let error = RunError::Connect(connect_error(ConnectCause::ClosedPort));
    assert_eq!(last.contents["public"].reading, Reading::Failed(error));
}

#[tokio::test(start_paused = true)]
async fn a_session_that_dies_each_time_is_not_tried_for_ever() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    fake.on_catalog(of("public"), script().rows(1).lose_connection());
    app.read_again(of("public"));
    let view = settle(&mut app).await;
    let lost = Reading::Failed(RunError::ConnectionLost);
    assert_eq!(view.contents["public"].reading, lost);
    // In the old session and in a new one.
    assert_eq!(read_since(&fake, 2), [of("public"), of("public")]);
    assert_eq!(fake.connections(), 2);
}

#[tokio::test(start_paused = true)]
async fn what_does_not_exist_is_looked_for_once() {
    for (text, at, expected) in [
        ("SELECT * FROM order_notes", Some(14), &["public"][..]),
        // Nobody had opened this one.
        ("SELECT * FROM billing.order_notes", Some(14), &["billing"]),
        // The server gave no place.
        ("SELECT * FROM billing.f", None, &["billing", "public"]),
        // Another schema that is not there.
        ("SELECT * FROM shop.orders", Some(14), &["public"]),
    ] {
        let fake = shop();
        fake.on(text, script().fail(does_not_exist(at)));
        let mut app = opened(&fake, &["public", "audit"]).await;
        let before = fake.catalogs().len();
        contains(
            &fake,
            vec![
                schema("billing", &["invoices"]),
                schema("public", &["customers", "order_notes", "orders"]),
            ],
        );
        let gate = Gate::new();
        fake.on_catalog(SCHEMAS, script().hold(&gate));
        run(&mut app, text).await;
        // Whoever sees the error sees at once that somebody looks.
        assert!(!is_quiet(&app.view()), "{text}");
        gate.open();
        let view = settle(&mut app).await;
        if expected.contains(&"public") {
            assert!(tables(&view, "public").contains(&"order_notes".into()));
        }
        // It is gone from the list.
        assert!(!view.contents.contains_key("audit"));
        sleep(HOUR).await;
        let mut read = vec![SCHEMAS];
        read.extend(expected.iter().map(|name| of(name)));
        assert_eq!(read_since(&fake, before), read, "{text}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_source_that_nobody_opened_stays_closed_after_an_error() {
    let fake = shop();
    fake.on("SELECT 1", script().fail(does_not_exist(None)));
    let mut app = App::new(&fake);
    run(&mut app, "SELECT 1").await;
    sleep(HOUR).await;
    assert_eq!(fake.catalogs(), []);
}

#[tokio::test(start_paused = true)]
async fn what_a_statement_changes_is_read_again() {
    let denied = || database_error("42501", "must be owner of table orders");
    for (text, script, is_read) in [
        ("CREATE TABLE x ()", script(), true),
        ("SELECT 1", script(), false),
        ("DELETE FROM x", script(), false),
        ("DROP TABLE x", script().fail(denied()), false),
        // It may have happened.
        ("DROP TABLE x", script().lose_connection(), true),
    ] {
        let fake = shop();
        fake.on(text, script);
        let mut app = opened(&fake, &["public", "billing"]).await;
        // That one failed, and what it lacks is not what somebody has changed.
        fake.on_catalog(of("audit"), nothing_special().fail(denied()));
        app.open(of("audit"));
        settle(&mut app).await;
        let before = fake.catalogs().len();
        run(&mut app, text).await;
        settle(&mut app).await;
        sleep(HOUR).await;
        let expected = if is_read {
            vec![SCHEMAS, of("billing"), of("public")]
        } else {
            vec![]
        };
        assert_eq!(read_since(&fake, before), expected, "{text}");
    }
}

/// They change only with the version of the server, and some hold hundreds of views.
#[tokio::test(start_paused = true)]
async fn after_a_change_the_schemas_of_the_server_come_last() {
    let (fake, names) = with_those_of_the_server(&["public"]);
    let mut app = opened(&fake, &names).await;
    let before = fake.catalogs().len();
    run(&mut app, "CREATE TABLE b ()").await;
    settle(&mut app).await;
    let expected = ["public", "zoo", "information_schema", "pg_catalog"];
    assert_eq!(read_since(&fake, before)[1..], expected.map(of));
}

/// Whoever reads that `pg_catalog` has no `order_notes` looks for a mistake in the wrong place.
#[tokio::test(start_paused = true)]
async fn nobody_is_told_that_the_server_itself_has_no_such_table() {
    let (fake, names) = with_those_of_the_server(&["pg_catalog", "public"]);
    let mut app = opened(&fake, &names).await;
    let source = app.source();
    for (statement, expected) in [
        ("SELECT * FROM order_notes", "public"),
        ("SELECT * FROM pg_catalog.pg_clas", "pg_catalog"),
    ] {
        let found = app
            .catalogs()
            .missing(&source, Sought::Relation, statement, 14);
        assert_eq!(found.unwrap().not_in, [expected]);
        let before = fake.catalogs().len();
        fake.on(statement, script().fail(does_not_exist(Some(14))));
        run(&mut app, statement).await;
        settle(&mut app).await;
        assert_eq!(read_since(&fake, before), [SCHEMAS, of(expected)]);
    }
}

fn with_those_of_the_server(path: &[&str]) -> (FakeConnector, [&'static str; 4]) {
    let fake = shop();
    let names = ["information_schema", "pg_catalog", "public", "zoo"];
    let schemas = names.map(|name| schema(name, &["columns"]));
    let mut list = schema_list(&schemas);
    for one in &mut list.schemas[..2] {
        one.is_system = true;
    }
    list.path = path.iter().map(|one| (*one).to_owned()).collect();
    fake.set_catalog(list, schemas.into());
    (fake, names)
}

#[tokio::test(start_paused = true)]
async fn a_transaction_counts_when_it_ends() {
    let all = || vec![SCHEMAS, of("public")];
    for (end, expected) in [("COMMIT", all()), ("ROLLBACK", vec![])] {
        let fake = shop();
        let mut app = opened(&fake, &["public"]).await;
        let before = fake.catalogs().len();
        let tab = InOneTab(app.tab("x"));
        for text in ["BEGIN", "CREATE TABLE x ()", "SELECT 1"] {
            tab.run(&mut app, text).await;
        }
        // Another tab has its own.
        let other = InOneTab(app.tab("x"));
        for text in ["BEGIN", "COMMIT"] {
            other.run(&mut app, text).await;
        }
        sleep(HOUR).await;
        assert_eq!(read_since(&fake, before), []);
        tab.run(&mut app, end).await;
        settle(&mut app).await;
        sleep(HOUR).await;
        assert_eq!(read_since(&fake, before), expected, "{end}");
        // That transaction is over, so this one has changed nothing.
        for text in ["BEGIN", "COMMIT"] {
            tab.run(&mut app, text).await;
        }
        sleep(HOUR).await;
        assert_eq!(read_since(&fake, before), expected, "{end}");
        tab.run(&mut app, "CREATE TABLE y ()").await;
        settle(&mut app).await;
        assert_eq!(read_since(&fake, before).len(), expected.len() + 2, "{end}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_transaction_that_was_refused_has_changed_nothing() {
    let fake = shop();
    let refused = database_error("23503", "violates foreign key constraint");
    fake.on("COMMIT", script().fail(refused));
    let mut app = opened(&fake, &["public"]).await;
    let tab = InOneTab(app.tab("x"));
    for text in ["BEGIN", "CREATE TABLE x ()", "COMMIT"] {
        tab.run(&mut app, text).await;
    }
    sleep(HOUR).await;
    assert_eq!(fake.catalogs().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_transaction_of_the_old_host_is_over() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    let tab = InOneTab(app.tab("x"));
    tab.run(&mut app, "BEGIN").await;
    change(&mut app, "stored", "db.example.com");
    open_all(&mut app, &["public"]).await;
    let before = fake.catalogs().len();
    tab.run(&mut app, "CREATE TABLE x ()").await;
    settle(&mut app).await;
    assert_eq!(read_since(&fake, before), [SCHEMAS, of("public")]);
}

#[tokio::test(start_paused = true)]
async fn only_the_statement_that_ran_counts() {
    let text = "CREATE TABLE billing.a ();\nSELECT * FROM audit.b";
    let (create, select) = (0, text.len());
    let missing = script().fail(does_not_exist(Some(14)));
    for (cursor, script, expected) in [
        (create, script(), vec![SCHEMAS, of("public")]),
        (select, script(), vec![]),
        // The place is counted from the start of this statement.
        (select, missing, vec![SCHEMAS, of("audit")]),
    ] {
        let fake = shop();
        fake.on_any(move |_| Some(script.clone()));
        let mut app = opened(&fake, &["public"]).await;
        let before = fake.catalogs().len();
        let tab = app.tab(text);
        let run = app.run_this(tab, RunTarget::AtCursor(cursor), limits());
        app.until_over(run).await;
        settle(&mut app).await;
        sleep(HOUR).await;
        assert_eq!(read_since(&fake, before), expected, "{cursor}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_change_during_a_reading_is_not_missed() {
    let (fake, gate) = (shop(), Gate::new());
    let mut app = opened(&fake, &["public"]).await;
    let before = fake.catalogs().len();
    fake.on_catalog(of("public"), script().rows(1).hold(&gate));
    app.read_again(of("public"));
    gate.reached().await;
    for text in [
        "CREATE TABLE a ()",
        "CREATE TABLE b ()",
        "CREATE TABLE c ()",
    ] {
        run(&mut app, text).await;
    }
    gate.open();
    settle(&mut app).await;
    sleep(HOUR).await;
    // Once more, however many they were.
    assert_eq!(
        read_since(&fake, before),
        [of("public"), SCHEMAS, of("public")]
    );
}

#[tokio::test(start_paused = true)]
async fn a_schema_that_has_gone_leaves_the_tree() {
    let fake = shop();
    let mut app = opened(&fake, &["public", "billing"]).await;
    let before = fake.catalogs().len();
    contains(&fake, vec![schema("public", &[])]);
    app.read_again(of("billing"));
    let view = settle(&mut app).await;
    assert_eq!(view.contents.keys().collect::<Vec<_>>(), ["public"]);
    assert_eq!(
        view.schemas.known.as_ref().unwrap().content.schemas.len(),
        1
    );
    sleep(HOUR).await;
    assert_eq!(read_since(&fake, before), [of("billing"), SCHEMAS]);

    // The list knows it first. Whoever waits for the schema still hears from the server what became of it.
    let (fake, gate) = (shop(), Gate::new());
    let mut app = opened(&fake, &["audit", "billing"]).await;
    let before = fake.catalogs().len();
    contains(&fake, vec![schema("audit", &[])]);
    fake.on_catalog(of("audit"), script().hold(&gate));
    app.catalogs().read_all_again(&app.source());
    gate.reached().await;
    let now = app.view();
    assert_eq!(now.schemas.reading, Reading::Idle);
    assert_eq!(tables(&now, "billing"), ["invoices"]);
    assert!(!is_quiet_in(&now, "billing"));
    gate.open();
    let view = settle(&mut app).await;
    assert_eq!(view.contents.keys().collect::<Vec<_>>(), ["audit"]);
    sleep(HOUR).await;
    let all = [SCHEMAS, of("audit"), of("billing")];
    assert_eq!(read_since(&fake, before), all);

    // A list that is wrong each time leads to no circle.
    let fake = shop();
    let gone = || does_not_exist(None);
    let mut app = opened(&fake, &["public"]).await;
    fake.on_catalog(of("public"), script().fail(gone()));
    app.read_again(of("public"));
    let view = settle(&mut app).await;
    sleep(HOUR).await;
    assert_eq!(fake.catalogs().len(), 4);
    assert_eq!(
        view.contents["public"].reading,
        Reading::Failed(gone().into())
    );
    assert!(view.contents["public"].known.is_some());
}

#[tokio::test(start_paused = true)]
async fn the_interface_is_never_the_last_who_holds_a_catalog() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    let content = |app: &App| {
        let view = app.view();
        Arc::downgrade(&view.contents["public"].known.as_ref().unwrap().content)
    };
    let first = content(&app);
    contains(&fake, vec![schema("public", &[])]);
    app.read_again(of("public"));
    settle(&mut app).await;
    let second = content(&app);
    sleep(Duration::from_millis(500)).await;
    change(&mut app, "stored", "db.example.com");
    assert!(first.upgrade().is_some() && second.upgrade().is_some());
    sleep(Duration::from_secs(5)).await;
    assert!(first.upgrade().is_none() && second.upgrade().is_none());
}

fn change(app: &mut App, name: &str, host: &str) {
    let SourceConfig::Postgres(other) = config() else {
        panic!("not PostgreSQL")
    };
    app.press(Command::ChangeSource {
        source: app.source().id,
        name: name.to_owned().into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(PostgresConfig {
            host: host.into(),
            ..other
        }),
        password: PasswordChange::Keep,
    });
}

#[tokio::test(start_paused = true)]
async fn another_host_has_another_catalog() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    let (old, known) = (app.source(), app.view());
    change(&mut app, "renamed", "localhost");
    assert_eq!(app.view(), known);
    sleep(Duration::from_secs(1)).await;
    assert_eq!(fake.open_sessions(), 1);

    contains(&fake, vec![schema("other", &["things"])]);
    // Also for somebody who asks before we have heard of the change.
    let SourceConfig::Postgres(other) = config() else {
        panic!("not PostgreSQL")
    };
    let host = "db.example.com".into();
    let moved = Source {
        config: SourceConfig::Postgres(PostgresConfig { host, ..other }),
        ..Source::clone(&old)
    };
    assert_eq!(*app.catalogs().view(&moved), CatalogView::default());
    change(&mut app, "renamed", "db.example.com");
    // At once.
    assert_eq!(*app.view(), CatalogView::default());
    assert_eq!(*app.catalogs().view(&old), CatalogView::default());
    sleep(Duration::from_secs(1)).await;
    assert_eq!(fake.open_sessions(), 0);
    app.open(SCHEMAS);
    app.open(of("other"));
    let view = settle(&mut app).await;
    assert_eq!(tables(&view, "other"), ["things"]);
    assert_eq!(view.contents.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn what_the_old_host_still_sends_never_arrives() {
    let (fake, gate) = (shop(), Gate::new());
    fake.on_catalog(of("public"), script().rows(1).hold(&gate));
    let mut app = App::new(&fake);
    app.open(of("public"));
    app.open(SCHEMAS);
    gate.reached().await;
    change(&mut app, "stored", "db.example.com");
    app.open(of("billing"));
    gate.open();
    let view = settle(&mut app).await;
    assert_eq!(view.contents.keys().collect::<Vec<_>>(), ["billing"]);
    assert_eq!(view.schemas, Cached::default());
    // The list was wanted of the old host only.
    assert_eq!(fake.catalogs(), [of("public"), of("billing")]);
    assert_eq!(fake.open_sessions(), 1);
}

/// Such as an agent, which has looked at the sources a moment ago and works on another thread.
#[tokio::test(start_paused = true)]
async fn nobody_brings_back_the_old_host() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    let old = app.source();
    change(&mut app, "stored", "db.example.com");
    open_all(&mut app, &["public"]).await;
    let (known, count) = (app.view(), fake.catalogs().len());
    app.catalogs().open(&old, of("billing"));
    app.catalogs().read_again(&old, of("public"));
    app.catalogs().read_all_again(&old);
    app.listen_for(HOUR).await;
    assert_eq!(fake.catalogs().len(), count);
    assert_eq!(app.view(), known);
    assert_eq!(*app.catalogs().view(&old), CatalogView::default());
}

#[tokio::test(start_paused = true)]
async fn a_source_that_goes_takes_everything_with_it() {
    let (fake, gate) = (shop(), Gate::new());
    let store = Arc::new(FakeStore::holding(stored(1, PasswordState::NotGiven)));
    let mut app = App::with(Arc::new(fake.clone()), store.clone());
    open_all(&mut app, &["public"]).await;
    let (source, known) = (app.source(), app.view());
    let remove = Command::RemoveSource {
        source: source.id,
        leave_password: false,
    };
    // The keychain or the disk does not let go of it, so the source stays, and what is known of it.
    for (keychain, disk) in [(Mood::Refuses, Mood::Works), (Mood::Works, Mood::Refuses)] {
        store.set_keychain(keychain);
        *store.disk.lock().unwrap() = disk;
        app.press(remove.clone());
        app.listen_for(Duration::from_secs(1)).await;
        assert!(app.workspace.source(source.id).is_some());
        assert_eq!((app.view(), fake.open_sessions()), (known.clone(), 0));
    }

    *store.disk.lock().unwrap() = Mood::Works;
    fake.on_catalog(of("billing"), script().hold(&gate));
    app.open(of("billing"));
    gate.reached().await;
    app.press(remove);
    app.until(|app| app.workspace.source(source.id).is_none())
        .await;
    app.listen_for(Duration::from_secs(1)).await;
    assert_eq!(*app.catalogs().view(&source), CatalogView::default());
    assert_eq!(fake.open_sessions(), 0);
    // Somebody had it in his hands still.
    let count = fake.connections();
    app.catalogs().open(&source, SCHEMAS);
    app.listen_for(HOUR).await;
    assert_eq!(fake.connections(), count);
    assert_eq!(*app.catalogs().view(&source), CatalogView::default());
}

#[tokio::test(start_paused = true)]
async fn each_source_has_its_own() {
    let fake = shop();
    let store = Arc::new(FakeStore::default());
    for number in [1, 2] {
        let source = stored(number, PasswordState::NotGiven);
        store.sources.lock().unwrap().insert(source.id, source);
    }
    let mut app = App::with(Arc::new(fake.clone()), store);
    let second = app.workspace.source(SourceId::new(2)).unwrap().clone();
    let gate = Gate::new();
    fake.on_catalog(of("public"), script().hold(&gate));
    app.open(of("public"));
    gate.reached().await;
    // One that hangs holds up nobody else.
    app.catalogs().open(&second, of("billing"));
    app.until(|app| {
        let view = app.catalogs().view(&second);
        view.contents["billing"].known.is_some()
    })
    .await;
    assert!(app.view().contents["public"].known.is_none());
    let found = app
        .catalogs()
        .search(&[second.clone(), app.source()], "i")
        .await;
    let counts: Vec<_> = found
        .iter()
        .map(|one| (one.source, one.schemas.len(), one.not_read.len()))
        .collect();
    assert_eq!(counts, [(second.id, 1, 0), (app.source().id, 0, 1)]);
}

#[tokio::test(start_paused = true)]
async fn a_change_is_told_at_most_30_times_a_second() {
    let fake = shop();
    let tables: Vec<_> = (0..1_000).map(|n| format!("t_{n:04}")).collect();
    let names: Vec<_> = tables.iter().map(String::as_str).collect();
    contains(&fake, vec![schema("public", &names)]);
    let piece = Duration::from_millis(1);
    let pieces = (0..1_000).fold(script(), |script, _| script.rows(1).wait(piece));
    fake.on_catalog(of("public"), pieces);
    let mut app = App::new(&fake);
    let began = Instant::now();
    app.open(of("public"));
    let view = settle(&mut app).await;
    assert_eq!(self::tables(&view, "public").len(), 1_000);
    assert!(began.elapsed() >= Duration::from_secs(1));
    let told = app.heard.iter().map(|(at, _)| *at).collect::<Vec<_>>();
    assert!((25..=40).contains(&told.len()), "{}", told.len());
    for two in told.windows(2) {
        assert!(two[1] - two[0] >= Duration::from_millis(33));
    }
}

#[tokio::test(start_paused = true)]
async fn a_server_that_does_not_answer_is_given_up() {
    let fake = shop();
    fake.on_catalog(
        of("public"),
        script()
            .rows(1)
            .wait(Duration::from_secs(59))
            .rows(1)
            .hang(),
    );
    let mut app = App::new(&fake);
    let began = Instant::now();
    app.open(of("public"));
    app.open(of("billing"));
    app.until(|app| is_quiet_in(&app.view(), "public")).await;
    let took = began.elapsed();
    assert!((119..=121).contains(&took.as_secs()), "{took:?}");
    let Reading::Failed(RunError::Connect(error)) = &app.view().contents["public"].reading else {
        panic!("{:?}", app.view());
    };
    assert_eq!(error.message, "No answer within a minute.");
    assert_eq!(fake.cancels(), 1);
    // In a session of its own, because the other one is at work.
    let view = settle(&mut app).await;
    assert_eq!(tables(&view, "billing"), ["invoices"]);
    assert_eq!((fake.connections(), fake.open_sessions()), (2, 1));
}

fn is_quiet_in(view: &CatalogView, schema: &str) -> bool {
    !matches!(view.contents[schema].reading, Reading::UnderWay { .. })
}

#[tokio::test(start_paused = true)]
async fn a_session_that_nobody_needs_is_closed() {
    let fake = shop();
    let mut app = opened(&fake, &["public"]).await;
    let known = app.view();
    sleep(Duration::from_secs(590)).await;
    app.read_again(SCHEMAS);
    settle(&mut app).await;
    assert_eq!(fake.connections(), 1);
    sleep(Duration::from_secs(590)).await;
    assert_eq!(fake.open_sessions(), 1);
    sleep(Duration::from_secs(20)).await;
    assert_eq!(fake.open_sessions(), 0);
    assert_eq!(app.view().contents, known.contents);
    app.open(of("billing"));
    settle(&mut app).await;
    assert_eq!(fake.connections(), 2);
}

#[tokio::test(start_paused = true)]
async fn the_end_waits_for_no_server() {
    let hangs = || script().rows(1).hang();
    for connecting in [script(), script().hang()] {
        let fake = shop();
        fake.on_connect(connecting);
        fake.on_catalog(of("public"), hangs());
        let mut app = App::new(&fake);
        app.open(of("public"));
        app.open(of("billing"));
        sleep(Duration::from_secs(1)).await;
        let (catalogs, source) = (app.catalogs(), app.source());
        let began = Instant::now();
        app.runtime().closer().close().await;
        assert!(
            began.elapsed() < Duration::from_millis(100),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(fake.open_sessions(), 0);
        // Somebody who still holds it cannot start anything.
        catalogs.open(&source, SCHEMAS);
        assert_eq!(catalogs.view(&source).schemas, Cached::default());
        app.runtime = None;
        while app.hear().await.is_some() {}
    }
}

#[tokio::test(start_paused = true)]
async fn a_connector_that_sends_something_else_is_not_believed() {
    for way in [
        Way::SendsTheWrongCatalog,
        Way::SendsTheCatalogTwice,
        Way::LeavesTheCatalogOut,
        Way::SaysThatItIsBroken,
    ] {
        let odd = Odd::new(&shop(), way);
        let mut app = App::with(Arc::new(odd), Arc::default());
        app.open(SCHEMAS);
        app.open(of("public"));
        let view = settle(&mut app).await;
        assert_eq!(view.schemas.reading, Reading::Failed(RunError::Broken));
        assert_eq!(
            view.contents["public"].reading,
            Reading::Failed(RunError::Broken)
        );
        assert!(view.schemas.known.is_none() && view.contents["public"].known.is_none());
    }
}

/// On threads of its own, because this connector keeps the one that it gets.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn nobody_waits_for_a_connector_that_keeps_its_thread() {
    let lock = Arc::new(Lock::default());
    let odd = Odd::new(&shop(), Way::BlocksWhileConnecting(lock.clone()));
    let connector: Arc<dyn Connector> = Arc::new(odd);
    let app = App::with(connector, Arc::default());
    app.open(SCHEMAS);
    tokio::task::spawn_blocking({
        let lock = lock.clone();
        move || lock.wait_until_reached()
    })
    .await
    .unwrap();
    assert_eq!(
        app.view().schemas.reading,
        Reading::UnderWay { so_far: None }
    );
    app.open(of("public"));
    app.runtime().closer().close().await;
    lock.open();
}

#[tokio::test(start_paused = true)]
async fn the_sentence_below_an_error_can_be_written() {
    let fake = shop();
    let mut app = opened(&fake, &["public", "billing"]).await;
    let source = app.source();
    let missing = |at, text: &str| app.catalogs().missing(&source, Sought::Relation, text, at);
    let found = missing(14, "SELECT * FROM invoices").unwrap();
    assert_eq!((found.name.as_str(), &found.schema), ("invoices", &None));
    assert_eq!(
        (found.not_in, found.is_in),
        (vec!["public".into()], vec!["billing".into()])
    );
    assert_eq!(missing(0, "1"), None);
    change(&mut app, "stored", "db.example.com");
    let found = app
        .catalogs()
        .missing(&app.source(), Sought::Relation, "invoices", 0)
        .unwrap();
    assert!(found.not_in.is_empty() && found.is_in.is_empty());
}

/// The list and the content as PostgreSQL would send them.
fn large() -> (SchemaList, Vec<Schema>) {
    let mut public = Schema::new("public");
    let columns: Vec<_> = (0..20).map(|n| format!("column_{n}")).collect();
    let columns: Vec<_> = columns
        .iter()
        .map(|name| (name.as_str(), "timestamp with time zone"))
        .collect();
    let name = |n: usize| ["orders", "payments", "Đơn hàng", "audit"][n % 4];
    let tables =
        (0..5_000).map(|n| Arc::new(table("public", &format!("{}_{n:04}", name(n)), &columns)));
    public.relations = tables.collect();
    public
        .relations
        .sort_by(|a, b| a.relation.name.cmp(&b.relation.name));
    (schema_list(std::slice::from_ref(&public)), vec![public])
}

/// The promise of SCH-1, for a build that is not optimized. The work can be on the thread that asks and on the only one
/// beside it, and what these two compute is the time.
#[test]
fn filtering_5_000_tables_takes_under_100_ms() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let fake = FakeConnector::new();
        let (list, contents) = large();
        fake.set_catalog(list, contents);
        let app = opened(&fake, &["public"]).await;
        let mut times = Vec::new();
        for (text, count) in [
            ("o", 2_500),
            ("PAY", 1_250),
            ("hàng 9", 260),
            ("paymet", 0),
            ("public.t_1", 250),
        ] {
            let there = spawn_blocking(Watch::start).await.unwrap();
            let here = Watch::start();
            let found = app.catalogs().search(&[app.source()], text).await;
            let here = here.worked();
            let there = spawn_blocking(move || there.worked()).await.unwrap();
            times.push(here + there);
            assert_eq!(found[0].schemas[0].count(), count, "{text}");
        }
        let slowest = times.iter().max().unwrap();
        assert!(*slowest < Duration::from_millis(100), "{times:?}");
    });
}
