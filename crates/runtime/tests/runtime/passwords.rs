use std::sync::Arc;

use tandem_core::{
    Command, ConnectCause, Environment, Extent, PasswordState, Reply, RunEnd, RunError, Secret,
    SourceChange, SourceId,
};
use tandem_testkit::{FakeConnector, connect_error, script};

use crate::support::{App, FakeStore, Lock, Mood, config, stored};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);

fn demanding() -> FakeConnector {
    let fake = FakeConnector::new();
    fake.demand_password("right");
    fake.on("SELECT 1", script().rows(1));
    fake
}

fn app(fake: &FakeConnector, store: &Arc<FakeStore>) -> App {
    App::with(Arc::new(fake.clone()), store.clone())
}

fn add(app: &mut App, password: Option<&str>) -> SourceId {
    let add = Command::AddSource {
        name: "new".into(),
        environment: Environment::Local,
        config: config(),
        password: password.map(Secret::new),
        group: None,
    };
    match app.press(add) {
        Reply::SourceAdded(source) => source,
        other => panic!("{other:?}"),
    }
}

fn password_of(app: &App, source: SourceId) -> PasswordState {
    app.workspace.source(source).unwrap().password
}

async fn run_in(app: &mut App, source: SourceId) -> RunEnd {
    let tab = app.tab_of(source, "SELECT 1");
    let run = app.run(tab);
    app.until_over(run).await
}

#[tokio::test(start_paused = true)]
async fn a_password_goes_to_the_keychain_and_the_source_says_so() {
    let (fake, store) = (demanding(), Arc::new(FakeStore::default()));
    let mut app = app(&fake, &store);
    let source = add(&mut app, Some("right"));
    assert_eq!(password_of(&app, source), PasswordState::Saving);
    app.until(|app| password_of(app, source) == PasswordState::InKeychain)
        .await;
    assert_eq!(store.stored_password(source), Some(Secret::new("right")));
    assert_eq!(run_in(&mut app, source).await, ALL);

    app.runtime().closer().close().await;
    let stored = store.stored(source).unwrap();
    assert_eq!(stored.password, PasswordState::InKeychain);
}

#[tokio::test(start_paused = true)]
async fn a_password_that_the_keychain_refuses_works_until_the_end() {
    for mood in [Mood::Refuses, Mood::Panics] {
        let (fake, store) = (demanding(), Arc::new(FakeStore::default()));
        store.set_keychain(mood);
        let mut app = app(&fake, &store);
        let source = add(&mut app, Some("right"));
        app.until(|app| password_of(app, source) == PasswordState::OnlyThisSession)
            .await;
        for _ in 0..2 {
            assert_eq!(run_in(&mut app, source).await, ALL);
        }
        assert_eq!(*store.asked.lock().unwrap(), 0);
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_waits_while_the_keychain_asks_the_human() {
    let (fake, store) = (demanding(), Arc::new(FakeStore::default()));
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    let mut app = app(&fake, &store);
    let source = add(&mut app, Some("right"));
    let other = add(&mut app, None);
    assert_eq!(run_in(&mut app, source).await, ALL, "we hold the password");
    let wrong = connect_error(ConnectCause::WrongPassword);
    let refused = RunEnd::Failed(RunError::Connect(wrong));
    assert_eq!(
        run_in(&mut app, other).await,
        refused,
        "its run came through"
    );
    assert_eq!(password_of(&app, source), PasswordState::Saving);
    assert!(app.workspace.is_saved(source));
    human.open();
    app.until(|app| password_of(app, source) == PasswordState::InKeychain)
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_stored_password_is_taken_from_the_keychain() {
    let (fake, source) = (demanding(), stored(7, PasswordState::InKeychain));
    let store = Arc::new(FakeStore::holding(source.clone()));
    store
        .passwords
        .lock()
        .unwrap()
        .insert(source.id, Secret::new("right"));
    let mut app = app(&fake, &store);
    assert_eq!(run_in(&mut app, source.id).await, ALL);
    assert_eq!(*store.asked.lock().unwrap(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_keychain_that_refuses_is_named_and_the_human_can_help() {
    let (fake, source) = (demanding(), stored(7, PasswordState::InKeychain));
    let store = Arc::new(FakeStore::holding(source.clone()));
    store.set_keychain(Mood::Refuses);
    let mut app = app(&fake, &store);
    match run_in(&mut app, source.id).await {
        RunEnd::Failed(RunError::Connect(error)) => {
            assert_eq!(error.cause, ConnectCause::Other);
            assert!(error.message.contains("keychain"), "{}", error.message);
        }
        other => panic!("{other:?}"),
    }
    let still = password_of(&app, source.id);
    assert_eq!(still, PasswordState::InKeychain, "it may answer next time");
    app.press(Command::SetPassword {
        source: source.id,
        password: Secret::new("right"),
    });
    assert_eq!(run_in(&mut app, source.id).await, ALL);
}

#[tokio::test(start_paused = true)]
async fn a_password_given_while_the_keychain_waits_is_used() {
    let (fake, source) = (demanding(), stored(7, PasswordState::InKeychain));
    let store = Arc::new(FakeStore::holding(source.clone()));
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    let mut app = app(&fake, &store);
    let tab = app.tab_of(source.id, "SELECT 1");
    let run = app.run(tab);
    human.reached().await;
    app.press(Command::SetPassword {
        source: source.id,
        password: Secret::new("right"),
    });
    // The password is on its way through a channel, and has arrived once a run that came later has ended.
    assert_eq!(run_in(&mut app, source.id).await, ALL);
    assert_eq!(app.end(run), None, "the keychain still waits");
    human.open();
    assert_eq!(app.until_over(run).await, ALL);
}

#[tokio::test(start_paused = true)]
async fn a_password_that_is_gone_from_the_keychain_is_reported() {
    let (fake, source) = (FakeConnector::new(), stored(7, PasswordState::InKeychain));
    fake.on("SELECT 1", script().rows(1));
    let store = Arc::new(FakeStore::holding(source.clone()));
    let mut app = app(&fake, &store);
    assert_eq!(
        run_in(&mut app, source.id).await,
        ALL,
        "the server wants none"
    );
    assert_eq!(password_of(&app, source.id), PasswordState::NotGiven);
}

#[tokio::test(start_paused = true)]
async fn only_the_newest_password_of_a_source_is_reported() {
    let (fake, store) = (demanding(), Arc::new(FakeStore::default()));
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    let mut app = app(&fake, &store);
    let source = add(&mut app, Some("wrong"));
    human.reached().await;
    app.press(Command::SetPassword {
        source,
        password: Secret::new("right"),
    });
    // The password is on its way through a channel, and has arrived once a run that came later has ended.
    assert_eq!(
        run_in(&mut app, source).await,
        ALL,
        "the newest one is used"
    );
    human.open();
    app.until(|app| password_of(app, source) == PasswordState::InKeychain)
        .await;
    app.runtime().closer().close().await;
    while app.hear().await.is_some() {}
    let told = |(_, heard): &&(_, Command)| {
        matches!(
            heard,
            Command::SourceChanged {
                change: SourceChange::Password(_),
                ..
            }
        )
    };
    assert_eq!(app.heard.iter().filter(told).count(), 1);
    assert_eq!(store.stored_password(source), Some(Secret::new("right")));
}

#[tokio::test(start_paused = true)]
async fn a_source_that_the_disk_refuses_is_told() {
    for mood in [Mood::Refuses, Mood::Panics] {
        let (fake, store) = (FakeConnector::new(), Arc::new(FakeStore::default()));
        *store.disk.lock().unwrap() = mood;
        let mut app = app(&fake, &store);
        let source = add(&mut app, None);
        app.until(|app| !app.workspace.is_saved(source)).await;

        *store.disk.lock().unwrap() = Mood::Works;
        app.press(Command::SetPassword {
            source,
            password: Secret::new("x"),
        });
        app.until(|app| app.workspace.is_saved(source)).await;
    }
}
