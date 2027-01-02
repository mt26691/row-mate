//! A source goes together with its password, or not at all (SRC-2).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use tandem_core::{
    CancelReason, Command, Effect, Environment, Extent, GroupName, KeepPassword, PasswordAnswer,
    PasswordChange, PasswordState, Removal, Reply, RunEnd, RunId, RunState, Secret, SourceChange,
    SourceId, StoreError,
};
use tandem_testkit::{FakeConnector, script};

use crate::support::{App, FakeStore, Lock, Mood, config, stored};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const ID: SourceId = SourceId::new(7);

/// A source whose password is in the keychain.
fn world() -> (FakeConnector, Arc<FakeStore>, App) {
    let fake = FakeConnector::new();
    fake.demand_password("right");
    fake.on("SELECT 1", script().rows(1));
    fake.on("SELECT 2", script().rows(1).wait(Duration::from_secs(900)));
    let store = Arc::new(FakeStore::holding(stored(7, PasswordState::InKeychain)));
    let password = Secret::new("right");
    store.passwords.lock().unwrap().insert(ID, password);
    let app = App::with(Arc::new(fake.clone()), store.clone());
    (fake, store, app)
}

impl App {
    fn remove(&mut self, source: SourceId, leave_password: bool) {
        self.press(Command::RemoveSource {
            source,
            leave_password,
        });
    }

    async fn until_removed(&mut self, source: SourceId) {
        self.until(|app| app.workspace.source(source).is_none())
            .await;
    }

    async fn until_it_stays(&mut self, error: StoreError) {
        self.until(|app| app.workspace.removal(ID) == Some(Removal::Failed(error)))
            .await;
    }

    fn was_told_of_a_password_left_behind(&self) -> bool {
        self.heard.iter().any(|(_, told)| {
            matches!(
                told,
                Command::SourceChanged {
                    change: SourceChange::PasswordLeftBehind,
                    ..
                }
            )
        })
    }

    async fn works(&mut self) {
        let tab = self.tab("SELECT 1");
        let run = self.run(tab);
        assert_eq!(self.until_over(run).await, ALL);
    }

    fn start(&mut self, text: &str) -> RunId {
        let tab = self.tab(text);
        self.run(tab)
    }
}

/// The next start would find a password of which it does not know the source.
fn nothing_was_ever_lost(store: &FakeStore) {
    for (sources, passwords) in &*store.history.lock().unwrap() {
        assert!(passwords.is_subset(sources), "{passwords:?} of {sources:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_source_goes_with_its_password_its_runs_and_its_connections() {
    let (fake, store, mut app) = world();
    app.works().await;
    let run = app.start("SELECT 2");
    app.until_state(run, RunState::Streaming).await;
    assert_eq!(fake.open_sessions(), 2);

    app.remove(ID, false);
    assert!(app.workspace.source(ID).is_some(), "it can still fail");
    app.until_removed(ID).await;
    assert_eq!(store.stored(ID), None);
    assert_eq!(store.stored_password(ID), None);
    nothing_was_ever_lost(&store);
    let history = store.history.lock().unwrap().clone();
    let nothing = BTreeSet::new;
    assert_eq!(history, [([ID].into(), nothing()), (nothing(), nothing())]);

    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Cancelled(CancelReason::SourceChanged));
    app.listen_for(Duration::from_secs(1)).await;
    assert_eq!(fake.open_sessions(), 0);
    assert_eq!(app.workspace.tabs().len(), 2, "the tabs stay");
}

#[tokio::test(start_paused = true)]
async fn if_the_keychain_keeps_the_password_the_source_stays_and_works() {
    for mood in [Mood::Refuses, Mood::Panics] {
        let (_, store, mut app) = world();
        store.set_keychain(mood);
        app.remove(ID, false);
        app.until_it_stays(StoreError::KeychainRefused).await;
        store.set_keychain(Mood::Works);
        assert_eq!(app.password(ID), PasswordState::InKeychain);
        assert!(store.stored(ID).is_some());
        app.works().await;

        // And the human does not want to keep it for that.
        store.set_keychain(Mood::Refuses);
        app.remove(ID, true);
        app.until_removed(ID).await;
        assert_eq!(store.stored(ID), None);
        assert!(store.stored_password(ID).is_some(), "as the human was told");
        assert!(app.was_told_of_a_password_left_behind());
    }
}

/// The system would put its question once more to somebody who has just said no to it.
#[tokio::test(start_paused = true)]
async fn who_leaves_the_password_is_not_asked_for_it_again() {
    let (_, store, mut app) = world();
    let question = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(question.clone()));
    app.remove(ID, true);
    app.until_removed(ID).await;
    assert_eq!(store.stored(ID), None);
    assert!(app.was_told_of_a_password_left_behind());
    store.set_keychain(Mood::Works);
    assert!(store.stored_password(ID).is_some());
}

/// The source stays and still uses it.
#[tokio::test(start_paused = true)]
async fn a_password_is_not_left_behind_before_its_source_is_gone() {
    let (_, store, mut app) = world();
    store.set_keychain(Mood::Refuses);
    store.set_disk(Mood::Refuses);
    app.remove(ID, true);
    app.until_it_stays(StoreError::NotWritable).await;
    assert_eq!(app.password(ID), PasswordState::InKeychain);
    assert!(!app.was_told_of_a_password_left_behind());
}

/// The password is gone by then, so the source may not say that the keychain has it.
#[tokio::test(start_paused = true)]
async fn if_the_disk_keeps_the_source_it_says_that_its_password_is_gone() {
    for is_held in [true, false] {
        let (_, store, mut app) = world();
        if is_held {
            app.works().await;
        }
        store.set_disk(Mood::Refuses);
        app.remove(ID, false);
        app.until_it_stays(StoreError::NotWritable).await;
        assert_eq!(store.stored_password(ID), None);
        store.set_disk(Mood::Works);
        if is_held {
            assert_eq!(app.password(ID), PasswordState::OnlyThisSession);
            app.works().await;
            app.press(Command::StorePassword { source: ID });
            app.until(|app| app.password(ID) == PasswordState::InKeychain)
                .await;
        } else {
            assert_eq!(app.password(ID), PasswordState::NotGiven);
            let run = app.start("SELECT 1");
            app.until_asked(ID).await;
            app.cancel(run);
            app.until_over(run).await;
        }

        app.remove(ID, false);
        app.until_removed(ID).await;
        nothing_was_ever_lost(&store);
        assert_eq!(store.stored_password(ID), None);
    }
}

#[tokio::test(start_paused = true)]
async fn a_save_that_waits_does_not_bring_a_source_back() {
    let (_, store, mut app) = world();
    let (disk, keychain) = (Arc::new(Lock::default()), Arc::new(Lock::default()));
    store.set_disk(Mood::WaitsFor(disk.clone()));
    store.set_keychain(Mood::WaitsFor(keychain.clone()));
    for name in ["one", "two", "three"] {
        app.press(Command::ChangeSource {
            source: ID,
            name: name.into(),
            environment: Environment::Local,
            config: config(),
            password: PasswordChange::New(Secret::new(name)),
        });
    }
    app.press(Command::SetGroup {
        sources: vec![ID],
        group: GroupName::new("prod").ok(),
    });
    app.remove(ID, false);
    // One that was ordered later also goes before it can come back.
    app.listen_really(Duration::from_millis(50)).await;
    disk.open();
    app.listen_really(Duration::from_millis(50)).await;
    keychain.open();
    app.until_removed(ID).await;
    app.runtime().closer().close().await;
    while app.hear().await.is_some() {}
    assert_eq!(store.stored(ID), None);
    assert_eq!(store.stored_password(ID), None);
    nothing_was_ever_lost(&store);
}

#[tokio::test(start_paused = true)]
async fn a_source_goes_while_its_password_is_asked_for_or_tried() {
    for is_answered in [false, true] {
        let (fake, store, mut app) = world();
        store.passwords.lock().unwrap().clear();
        let run = app.start("SELECT 1");
        app.until_asked(ID).await;
        if is_answered {
            fake.on_connect(script().wait(Duration::from_secs(5)));
            app.answer(
                ID,
                PasswordAnswer::Use {
                    password: Secret::new("right"),
                    keep: KeepPassword::InKeychain,
                },
            );
            app.listen_for(Duration::from_secs(1)).await;
        }
        app.remove(ID, false);
        app.until_removed(ID).await;
        assert!(matches!(app.until_over(run).await, RunEnd::Cancelled(_)));
        app.listen_for(Duration::from_secs(60)).await;
        assert_eq!(store.stored_password(ID), None);
        assert_eq!(app.workspace.password_question(ID), None);
        assert_eq!(fake.open_sessions(), 0);
        nothing_was_ever_lost(&store);
    }
}

/// The next start would not know the source, and nobody would ever look for its password.
#[tokio::test(start_paused = true)]
async fn the_password_of_a_source_that_the_disk_refused_is_not_stored() {
    let (_, store, mut app) = world();
    store.set_disk(Mood::IsFull);
    let add = Command::AddSource {
        name: "new".into(),
        environment: Environment::Local,
        config: config(),
        password: Some(Secret::new("right")),
        group: None,
    };
    let Reply::SourceAdded(source) = app.press(add) else {
        panic!("it was not added")
    };
    app.until(|app| app.password(source) == PasswordState::OnlyThisSession)
        .await;
    assert!(!app.workspace.is_saved(source));
    assert_eq!(store.stored_password(source), None);
    nothing_was_ever_lost(&store);

    // Once there is room again, the human can have both.
    store.set_disk(Mood::Works);
    app.press(Command::SetGroup {
        sources: vec![source],
        group: GroupName::new("prod").ok(),
    });
    app.press(Command::StorePassword { source });
    app.until(|app| app.password(source) == PasswordState::InKeychain)
        .await;
    nothing_was_ever_lost(&store);
}

/// Nothing ever ran on it, and the runtime hears of it for the first time.
#[tokio::test(start_paused = true)]
async fn a_source_that_was_never_used_can_go() {
    let (_, store, mut app) = world();
    let unknown = SourceId::new(8);
    // As one that this version cannot read: the workspace knows no config of it.
    store
        .sources
        .lock()
        .unwrap()
        .insert(unknown, stored(8, PasswordState::NotGiven));
    let remove = Effect::RemoveSource {
        source: unknown,
        leave_password: false,
    };
    app.runtime.as_mut().unwrap().carry_out(vec![remove]);
    app.hear().await;
    assert_eq!(store.stored(unknown), None);
    assert!(store.stored(ID).is_some());
}
