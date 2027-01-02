//! A source follows its instance to another address (GCP-5), and one without a password runs as far as this version can.

use std::sync::Arc;
use std::time::Duration;

use tandem_connector_api::CatalogScope;
use tandem_core::{
    BigQueryConfig, CancelReason, Command, ConnectCause, CostLimits, Extent, InstanceAddress,
    InstanceLink, InstanceName, KeepPassword, PasswordAnswer, PasswordState, PostgresConfig,
    RunEnd, RunError, Secret, Source, SourceConfig, SourceId, TextRange, Way,
};
use tandem_testkit::{FakeConnector, script};

use crate::door::Door;
use crate::support::{App, FakeStore, config, stored};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const ID: SourceId = SourceId::new(7);
const OLD: &str = "10.20.0.5";
const NEW: &str = "10.20.0.9";

fn link() -> InstanceLink {
    InstanceLink {
        name: InstanceName::CloudSql {
            project: "shop-dev".into(),
            region: "asia-southeast1".into(),
            instance: "billing-db".into(),
        },
        id: Some("2026-11-03T09:00:00Z".into()),
        way: Way::Private,
        certificate: None,
    }
}

fn at(host: &str) -> SourceConfig {
    let SourceConfig::Postgres(config) = config() else {
        panic!("not PostgreSQL")
    };
    SourceConfig::Postgres(PostgresConfig {
        host: host.into(),
        instance: Some(link().into()),
        ..config
    })
}

fn follow() -> Command {
    Command::FollowInstances(vec![InstanceAddress {
        source: ID,
        host: NEW.into(),
        port: 5432,
        instance: link(),
    }])
}

/// One server at two addresses, and a source that knows the old one. Connecting takes a moment.
fn world(password: PasswordState) -> (Door, Arc<FakeStore>, App) {
    let door = Door::default();
    for host in [OLD, NEW] {
        door.demand(host, "right");
    }
    door.fake
        .on_connect(script().wait(Duration::from_millis(50)));
    door.fake.on("SELECT 1", script().rows(1));
    let store = Arc::new(FakeStore::holding(Source {
        config: at(OLD),
        ..stored(ID.number(), password)
    }));
    if password == PasswordState::InKeychain {
        store.put_password(ID, "right");
    }
    let app = App::with(Arc::new(door.clone()), store.clone());
    (door, store, app)
}

fn some(password: &str) -> Option<String> {
    Some(password.to_owned())
}

#[tokio::test(start_paused = true)]
async fn the_new_address_gets_the_password_that_we_hold() {
    let (door, _, mut app) = world(PasswordState::InKeychain);
    let first = app.tab("SELECT 1");
    let first = app.run(first);
    assert_eq!(app.until_over(first).await, ALL);
    app.press(follow());
    let second = app.tab("SELECT 1");
    let second = app.run(second);
    assert_eq!(app.until_over(second).await, ALL);
    assert_eq!(door.passwords(OLD), [some("right")]);
    assert_eq!(door.passwords(NEW), [some("right")]);
    assert_eq!(app.workspace.password_question(ID), None);
}

/// Until the entry is taken along (T2012). The keychain knows only the old address, and that can be anybody's by now.
#[tokio::test(start_paused = true)]
async fn what_only_the_keychain_has_is_asked_for_once() {
    let (door, store, mut app) = world(PasswordState::InKeychain);
    app.press(follow());
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.until_asked(ID).await;
    assert_eq!(door.passwords(NEW), [None]);
    app.answer(
        ID,
        PasswordAnswer::Use {
            password: Secret::new("right"),
            keep: KeepPassword::InKeychain,
        },
    );
    assert_eq!(app.until_over(run).await, ALL);
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    app.listen_for(Duration::from_secs(1)).await;
    assert!(door.passwords(OLD).is_empty());
    // And the next start finds it.
    let on_disk = store.stored(ID).unwrap();
    assert_eq!(on_disk.config, at(NEW));
    let mut app = App::with(Arc::new(door.clone()), store);
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, ALL);
    assert_eq!(app.workspace.password_question(ID), None);
}

/// Whoever waits for a connection has the old address in his hands.
#[tokio::test(start_paused = true)]
async fn a_run_on_its_way_to_the_old_address_ends() {
    let (door, _, mut app) = world(PasswordState::InKeychain);
    door.fake.on_connect(script().hang());
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.listen_for(Duration::from_millis(1)).await;
    app.press(follow());
    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Cancelled(CancelReason::SourceChanged));
    door.fake.on_connect(script());
    let run = app.run(tab);
    app.until_asked(ID).await;
    app.cancel(run);
    app.until_over(run).await;
    assert_eq!(door.passwords(OLD).len(), 1);
}

/// It is the same instance as far as anybody knows, and what is there is still read where it leads now.
#[tokio::test(start_paused = true)]
async fn the_schemas_are_read_again_at_the_new_address() {
    let (door, _, mut app) = world(PasswordState::InKeychain);
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.until_over(run).await;
    let catalogs = app.runtime().catalogs().clone();
    let old = app.workspace.source(ID).unwrap().clone();
    catalogs.open(&old, CatalogScope::Schemas);
    app.listen_for(Duration::from_secs(1)).await;
    assert!(catalogs.view(&old).schemas.known.is_some());
    app.press(follow());
    let new = app.workspace.source(ID).unwrap().clone();
    assert!(catalogs.view(&old).schemas.known.is_none());
    assert!(catalogs.view(&new).schemas.known.is_none());
    catalogs.open(&new, CatalogScope::Schemas);
    app.listen_for(Duration::from_secs(1)).await;
    assert!(catalogs.view(&new).schemas.known.is_some());
    assert_eq!(door.passwords(NEW), [some("right")]);
}

/// A form can hold what the source says about Google, and the human has typed another host next to it.
#[tokio::test(start_paused = true)]
async fn a_form_gets_no_password_for_another_host_by_naming_the_instance() {
    let (door, _, mut app) = world(PasswordState::InKeychain);
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.until_over(run).await;
    let source = app.workspace.source(ID).unwrap().clone();
    let tested = app.runtime().test_change(source.clone(), at(NEW)).await;
    assert_eq!(tested.unwrap_err().cause, ConnectCause::WrongPassword);
    assert_eq!(door.passwords(NEW), [None]);
    let tested = app.runtime().test_change(source, at(OLD)).await;
    assert!(tested.is_ok());
}

/// Google can have given the old address to somebody else.
#[tokio::test(start_paused = true)]
async fn an_older_copy_of_the_source_takes_no_password_to_the_address_it_has_left() {
    let (door, _, mut app) = world(PasswordState::InKeychain);
    let older = app.workspace.source(ID).unwrap().clone();
    app.press(follow());
    app.press(Command::SetPassword {
        source: ID,
        password: Secret::new("only for the new one"),
    });
    let tested = app.runtime().test_change(older, at(OLD)).await;
    assert_eq!(tested.unwrap_err().cause, ConnectCause::WrongPassword);
    assert_eq!(door.passwords(OLD), [None]);
}

/// Nobody can add one yet. If one gets here, it says why it does nothing, and nobody is asked for a password.
#[tokio::test(start_paused = true)]
async fn a_source_of_big_query_says_that_this_version_cannot_open_it() {
    let config = SourceConfig::BigQuery(BigQueryConfig {
        account: "linh@example.com".into(),
        project: "shop-events".into(),
        shown: vec![],
        dataset: None,
        limits: CostLimits {
            ask_above: 1,
            refuse_above: 2,
            cents_per_tib: None,
        },
    });
    let fake = FakeConnector::new();
    let store = Arc::new(FakeStore::holding(Source {
        config: config.clone(),
        ..stored(ID.number(), PasswordState::NotNeeded)
    }));
    let mut app = App::with(Arc::new(fake.clone()), store.clone());
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    let RunEnd::Failed(RunError::Connect(error)) = app.until_over(run).await else {
        panic!("it cannot be opened")
    };
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(error.message.contains("cannot open"), "{}", error.message);
    assert_eq!(app.workspace.password_question(ID), None);
    assert_eq!(app.password(ID), PasswordState::NotNeeded);
    assert_eq!((*store.asked.lock().unwrap(), fake.connections()), (0, 0));

    let runtime = app.runtime();
    assert!(runtime.test_source(config.clone(), None).await.is_err());
    assert!(!runtime.capabilities(&config).transactions);
    let text = "SELECT 1; SELECT 2";
    let found = runtime.statements(&config, &text.into()).await;
    let all: Vec<_> = found.iter().map(|one| one.range).collect();
    assert_eq!(all, [TextRange::new(0, text.len())]);
}
