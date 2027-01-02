//! No statement, value, name, password or message of a server gets into the log or into what a panic prints. In a
//! program of its own, because both belong to the whole process.
#![cfg(test)]

#[allow(dead_code)]
#[path = "runtime/odd.rs"]
mod odd;
#[allow(dead_code)]
#[path = "runtime/support.rs"]
mod support;

use std::io;
use std::panic;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use odd::{Odd, Way};
use support::{App, FakeStore, MARKER, Mood};
use tandem_core::{
    ClosedTab, Command, ConnectCause, ConnectError, DatabaseError, Effect, Environment, GroupName,
    KeepPassword, PasswordAnswer, PasswordChange, PasswordState, PostgresConfig, Secret, Source,
    SourceConfig, SourceId, StoredWorkspace, Tab, TabId, Timestamp, TlsMode,
};
use tandem_runtime::{Call, CatalogScope, Reading, new_token};
use tandem_testkit::connector_api::Schema;
use tandem_testkit::{
    FakeConnector, Script, connect_error, database_error, schema_list, script, table,
};
use tokio::time::timeout;
use tracing_subscriber::fmt::MakeWriter;

/// Everything that was logged, or printed by a panic.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<u8>>>);

impl io::Write for Seen {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Seen {
    type Writer = Self;

    fn make_writer(&self) -> Self {
        self.clone()
    }
}

fn source() -> Source {
    Source {
        id: SourceId::new(7),
        name: MARKER.into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(PostgresConfig {
            host: MARKER.into(),
            port: 5432,
            database: MARKER.into(),
            role: MARKER.into(),
            schema: Some(MARKER.into()),
            tls: TlsMode::VerifyFull,
            authority: Some(MARKER.into()),
            instance: None,
        }),
        password: PasswordState::InKeychain,
        group: GroupName::new(MARKER).ok(),
    }
}

/// With an open tab and a closed one.
fn tabs(app: &App) -> StoredWorkspace {
    let open = Arc::new(Tab {
        title: Some(MARKER.into()),
        from_text: Some(MARKER.into()),
        ..Tab::clone(&app.workspace.tabs()[0])
    });
    StoredWorkspace {
        closed: vec![ClosedTab {
            tab: open.clone(),
            closed_at: Timestamp::from_micros(1),
            index: 0,
        }],
        tabs: vec![open],
        ..StoredWorkspace::default()
    }
}

fn statement() -> String {
    format!("SELECT '{MARKER}'")
}

fn rows() -> Script {
    script().text([MARKER], &[[Some(MARKER)]])
}

fn refused() -> ConnectError {
    ConnectError {
        message: MARKER.into(),
        ..connect_error(ConnectCause::UntrustedCertificate)
    }
}

fn error() -> DatabaseError {
    DatabaseError {
        detail: Some(MARKER.into()),
        hint: Some(MARKER.into()),
        table: Some(MARKER.into()),
        column: Some(MARKER.into()),
        ..database_error("22012", MARKER)
    }
}

/// The same happens while the catalog is read.
fn that_does(what: Script) -> FakeConnector {
    let fake = FakeConnector::new();
    let mut schema = Schema::new(MARKER);
    let mut table = table(MARKER, MARKER, &[(MARKER, MARKER)]);
    table.comment = Some(MARKER.into());
    schema.relations = vec![table.into()];
    fake.set_catalog(schema_list(&[schema.clone()]), vec![schema]);
    fake.on_catalog(CatalogScope::Schema(MARKER.into()), what.clone());
    fake.on(&statement(), what);
    fake
}

async fn use_the_catalog(app: &mut App) {
    let source = app.workspace.sources().next().unwrap().clone();
    let catalogs = app.runtime().catalogs().clone();
    for scope in [
        CatalogScope::Schemas,
        CatalogScope::Schema(MARKER.into()),
        CatalogScope::Schema(format!("{MARKER} is not there")),
    ] {
        catalogs.open(&source, scope);
    }
    let is_over = || {
        let view = catalogs.view(&source);
        let mut all = view.contents.values().map(|one| &one.reading);
        all.all(|reading| !matches!(reading, Reading::UnderWay { .. }))
    };
    // Somebody may be asked for a password, and does not answer.
    let long = Duration::from_secs(300);
    let _ = timeout(long, app.until(|_| is_over())).await;
    let _ = catalogs.search(&[source], MARKER).await;
}

/// Runs the statement twice, cancels it if it takes too long, saves things, and uses all the forms.
async fn use_everything(fake: &FakeConnector, way: Option<Way>, mood: Mood) {
    let works = matches!(mood, Mood::Works);
    let store = Arc::new(FakeStore::holding(source()));
    *store.disk.lock().unwrap() = mood.clone();
    store.set_keychain(mood);
    let mut app = match way {
        Some(way) => App::with(Arc::new(Odd::new(fake, way)), store),
        None => App::with(Arc::new(fake.clone()), store),
    };
    let tab = app.tab(&statement());
    for _ in 0..2 {
        let run = app.run(tab);
        let long = Duration::from_secs(6);
        if timeout(long, app.until_over(run)).await.is_err() {
            app.cancel(run);
            app.until_over(run).await;
        }
    }
    use_the_catalog(&mut app).await;
    let password = || Secret::new(MARKER);
    app.press(Command::SetPassword {
        source: source().id,
        password: password(),
    });
    app.press(Command::AddSource {
        name: MARKER.into(),
        environment: Environment::Local,
        config: source().config,
        password: Some(password()),
        group: None,
    });
    let tabs = Effect::SaveWorkspace(tabs(&app).into());
    let several = Effect::SaveSources(vec![source()].into());
    use_agents(&mut app, tab, works).await;
    let runtime = app.runtime.as_mut().unwrap();
    runtime.carry_out(vec![tabs, several]);
    let _ = runtime.save_again().await;
    let (runtime, to) = (app.runtime(), source().config);
    let text = statement().as_str().into();
    let _ = runtime.statements(&to, &text).await;
    let _ = runtime.read_address(&format!("postgres://{MARKER}")).await;
    let _ = runtime.find_sources().await;
    let _ = runtime.test_source(to, Some(password())).await;
    runtime.closer().close().await;
    while app.hear().await.is_some() {}
}

/// Connects one, lets it see the source and the result of a run, and lets it ask for everything.
async fn use_agents(app: &mut App, tab: TabId, works: bool) {
    let (token, hash) = new_token().unwrap();
    app.press(Command::AddClient {
        name: MARKER.into(),
        token: hash,
    });
    app.show(source().id);
    let run = app.run(tab);
    let view = app.runtime().agent_view();
    let visitor = view.identify(&token).unwrap();
    for call in [
        Call::SourcesList,
        Call::WorkspaceContext,
        Call::TabRead { tab, from: 0 },
        Call::SchemaSearch {
            source: source().id,
            text: MARKER.into(),
        },
        Call::SchemaDescribe {
            source: source().id,
            names: vec![MARKER.into()],
        },
        Call::ResultRead {
            run,
            offset: 0,
            rows: None,
            columns: vec![MARKER.into()],
        },
    ] {
        tracing::trace!(?token, ?hash, ?call, "what a careless log would hold");
        // T317 builds these.
        let is_built = !matches!(call, Call::SchemaDescribe { .. } | Call::ResultRead { .. });
        let answer = view.call(&visitor, call).await;
        assert_eq!(answer.is_ok(), works && is_built, "{answer:?}");
        tracing::trace!(?answer, "and what came of it");
    }
    let bytes = format!("{:?}", hash.bytes());
    assert!(!format!("{:?} {hash:?}", app.workspace).contains(&bytes));
}

fn change(host: &str, password: PasswordChange) -> Command {
    let SourceConfig::Postgres(mut config) = source().config else {
        panic!("not PostgreSQL")
    };
    config.host = host.into();
    Command::ChangeSource {
        source: source().id,
        name: MARKER.into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config),
        password,
    }
}

/// Everything that can happen to a password: refused, typed, tried, stored, tested, forgotten and removed.
async fn use_passwords(keychain: Mood, broken: bool) {
    let fake = FakeConnector::new();
    fake.demand_password(&format!("{MARKER}-right"));
    fake.on(&statement(), rows());
    let store = Arc::new(FakeStore::holding(source()));
    store.put_password(source().id, MARKER);
    let mut app = App::with(Arc::new(fake.clone()), store.clone());
    let id = source().id;
    let tab = app.tab(&statement());
    let run = app.run(tab);
    app.until_asked(id).await;
    store.set_keychain(keychain);
    if broken {
        fake.on_connect(script().panic());
    }
    for (password, keep) in [
        ("wrong", KeepPassword::InKeychain),
        ("right", KeepPassword::ThisSession),
    ] {
        if app.end(run).is_none() && app.workspace.password_question(id).is_some() {
            let password = Secret::new(format!("{MARKER}-{password}"));
            app.answer(id, PasswordAnswer::Use { password, keep });
            app.listen_for(Duration::from_secs(1)).await;
        }
    }
    app.until_over(run).await;
    if app.password(id) != PasswordState::NotGiven {
        app.press(Command::StorePassword { source: id });
        app.listen_for(Duration::from_secs(1)).await;
    }
    for host in [MARKER, "elsewhere"] {
        let SourceConfig::Postgres(mut to) = source().config else {
            panic!("not PostgreSQL")
        };
        to.host = host.into();
        let of = app.workspace.source(id).unwrap().clone();
        let tested = app.runtime().test_change(of, SourceConfig::Postgres(to));
        let tested = format!("{:?}", tested.await);
        assert!(!tested.contains(MARKER), "{tested}");
    }
    let new = || PasswordChange::New(Secret::new(MARKER));
    app.press(change("elsewhere", PasswordChange::Keep));
    app.press(change("elsewhere", new()));
    app.press(change("elsewhere", PasswordChange::Forget));
    app.press(Command::RemoveSource {
        source: id,
        leave_password: false,
    });
    app.listen_for(Duration::from_secs(1)).await;
    app.press(Command::CloseTab { tab });
    app.runtime().closer().close().await;
    while app.hear().await.is_some() {}
    // A command can be logged by whoever gets it.
    let heard = format!("{:?}", app.heard);
    assert!(!heard.contains(MARKER), "{heard}");
}

#[tokio::test(start_paused = true)]
async fn nothing_leaks_into_the_log_or_a_panic() {
    let seen = Seen::default();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(seen.clone())
        .init();
    let (usual, printed) = (panic::take_hook(), seen.clone());
    panic::set_hook(Box::new(move |panic| {
        printed.0.lock().unwrap().extend(panic.to_string().bytes());
        usual(panic);
    }));

    for what in [
        rows(),
        rows().fail(error()),
        rows().panic(),
        rows().lose_connection(),
        rows().hang(),
    ] {
        use_everything(&that_does(what), None, Mood::Works).await;
    }
    let fake = FakeConnector::new();
    fake.on_connect(script().fail(refused()));
    use_everything(&fake, None, Mood::Works).await;
    for mood in [Mood::Refuses, Mood::Panics] {
        use_everything(&FakeConnector::new(), None, mood).await;
    }
    for way in [
        Way::PanicsInSplit,
        Way::PanicsInEveryForm,
        Way::PanicsInCancel,
        Way::PanicsWhenDropped,
        Way::SendsAnUnknownType,
    ] {
        use_everything(&that_does(rows().hang()), Some(way), Mood::Works).await;
    }

    for keychain in [Mood::Works, Mood::Refuses, Mood::Panics] {
        use_passwords(keychain.clone(), false).await;
        use_passwords(keychain, true).await;
    }

    let seen = String::from_utf8(seen.0.lock().unwrap().clone()).unwrap();
    for expected in [
        "a run ended",
        "connected",
        "a panic was stopped",
        "sources were not saved",
        "the tabs were not saved",
        "the last changes of the tabs were not saved",
        "the rules for agents were not saved",
        "what a careless log would hold",
        "the keychain did not do what it was asked for",
        "is given up",
        "read a part of the catalog",
        "could not read the catalog",
        "a server did not answer a question about its catalog",
    ] {
        assert!(seen.contains(expected), "the log does not say {expected:?}");
    }
    let is_bad = |line: &&str| line.contains(MARKER) || line.contains("tdm_");
    let bad: Vec<&str> = seen.lines().filter(is_bad).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
