use std::sync::Arc;

use tandem_core::{
    Command, Effect, Environment, Extent, KeepPassword, PasswordAnswer, PasswordChange,
    PasswordNeed, PasswordState, Removal, Reply, RunEnd, RunId, Secret, SourceChange, SourceConfig,
    SourceId, StoreError,
};
use tandem_testkit::{FakeConnector, Gate, script};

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
        assert!(!app.workspace.has_left_password(source), "there was none");
    }
}

/// The one before stays in there, and nobody reads it again.
#[tokio::test(start_paused = true)]
async fn a_keychain_that_refuses_a_newer_password_keeps_the_older_one_and_that_is_told() {
    let right = || Secret::new("right");
    for what in [
        "typed in its form",
        "typed in the question",
        "from this session",
    ] {
        let (fake, source) = (demanding(), stored(7, PasswordState::InKeychain));
        let store = Arc::new(FakeStore::holding(source.clone()));
        store.put_password(source.id, "old");
        let mut app = app(&fake, &store);
        let source = match what {
            "from this session" => add(&mut app, Some("old")),
            _ => source.id,
        };
        app.until(|app| password_of(app, source) == PasswordState::InKeychain)
            .await;
        store.set_keychain(Mood::Refuses);
        if what == "typed in the question" {
            let tab = app.tab_of(source, "SELECT 1");
            app.run(tab);
            let question = app.until_asked(source).await;
            assert_eq!(question.why, PasswordNeed::NotHandedOver);
            let keep = KeepPassword::InKeychain;
            let password = right();
            app.answer(source, PasswordAnswer::Use { password, keep });
        } else {
            let password = right();
            app.press(Command::SetPassword { source, password });
        }
        app.until(|app| password_of(app, source) == PasswordState::OnlyThisSession)
            .await;
        app.until(|app| app.workspace.has_left_password(source))
            .await;
        assert_eq!(store.stored_password(source), Some(Secret::new("old")));

        store.set_keychain(Mood::Works);
        app.press(Command::StorePassword { source });
        app.until(|app| password_of(app, source) == PasswordState::InKeychain)
            .await;
        assert!(!app.workspace.has_left_password(source), "{what}");
        assert_eq!(store.stored_password(source), Some(right()));
    }
}

/// The newer one was given up before the keychain got to it, and nobody says what to do with the older one.
#[tokio::test(start_paused = true)]
async fn an_older_one_is_told_too_if_the_newer_one_was_given_up() {
    for then in ["nothing more", "only now"] {
        let (fake, source) = (demanding(), stored(7, PasswordState::InKeychain));
        let store = Arc::new(FakeStore::holding(source.clone()));
        store.put_password(source.id, "old");
        let human = Arc::new(Lock::default());
        store.set_keychain(Mood::WaitsFor(human.clone()));
        let mut app = app(&fake, &store);
        let tab = app.tab_of(source.id, "SELECT 1");
        app.run(tab);
        human.reached().await;
        let only_now = |password| PasswordAnswer::Use {
            password: Secret::new(password),
            keep: KeepPassword::ThisSession,
        };
        app.press(Command::SetPassword {
            source: source.id,
            password: Secret::new("wrong"),
        });
        app.until_asked(source.id).await;
        app.answer(source.id, only_now("wrong too"));
        app.until_asked(source.id).await;
        human.open();
        app.until(|app| app.workspace.has_left_password(source.id))
            .await;
        assert_eq!(password_of(&app, source.id), PasswordState::NotGiven);
        assert_eq!(store.stored_password(source.id), Some(Secret::new("old")));
        if then == "only now" {
            app.answer(source.id, only_now("right"));
            app.until(|app| password_of(app, source.id) == PasswordState::OnlyThisSessionByChoice)
                .await;
            app.runtime().closer().close().await;
            while app.hear().await.is_some() {}
            assert_eq!(store.stored_password(source.id), None);
            assert!(!app.workspace.has_left_password(source.id));
        }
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
    let tab = app.tab_of(other, "SELECT 1");
    let run = app.run(tab);
    let question = app.until_asked(other).await;
    assert_eq!(question.run, Some(run), "it came through to the server");
    app.cancel(run);
    app.until_over(run).await;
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
    store.put_password(source.id, "right");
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
    let tab = app.tab_of(source.id, "SELECT 1");
    let run = app.run(tab);
    let question = app.until_asked(source.id).await;
    assert_eq!(question.why, PasswordNeed::NotHandedOver);
    let still = password_of(&app, source.id);
    assert_eq!(still, PasswordState::InKeychain, "it may answer next time");
    app.press(Command::SetPassword {
        source: source.id,
        password: Secret::new("right"),
    });
    assert_eq!(app.until_over(run).await, ALL);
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
    assert_eq!(app.until_over(run).await, ALL, "the keychain still waits");
    assert_eq!(run_in(&mut app, source.id).await, ALL);
    human.open();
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

// ------------------------------------------------------------ one that the disk refused with its source

/// A source that is not on the disk, with its password. Now there is room.
async fn refused() -> (FakeConnector, Arc<FakeStore>, App, SourceId) {
    let (fake, store) = (demanding(), Arc::new(FakeStore::default()));
    store.set_disk(Mood::IsFull);
    let mut app = app(&fake, &store);
    let source = add(&mut app, Some("right"));
    app.until(|app| password_of(app, source) == PasswordState::OnlyThisSession)
        .await;
    store.set_disk(Mood::Works);
    (fake, store, app, source)
}

/// The workspace saves the source again. What is asked for next comes after that.
fn save(app: &mut App, source: SourceId) {
    let saved = app.workspace.source(source).unwrap().clone();
    let runtime = app.runtime.as_mut().unwrap();
    runtime.carry_out(vec![Effect::SaveSource(saved)]);
}

#[tokio::test(start_paused = true)]
async fn a_password_that_the_disk_refused_is_stored_once_there_is_room() {
    let (_, store, mut app, source) = refused().await;
    save(&mut app, source);
    let waited = app.runtime().store_refused_password(source);
    let again = app.runtime().store_refused_password(source);
    assert!(waited.await);
    app.until(|app| password_of(app, source) == PasswordState::InKeychain)
        .await;
    assert_eq!(store.stored_password(source), Some(Secret::new("right")));
    assert!(!again.await, "it is there already");
}

/// The next time that there is room comes too.
#[tokio::test(start_paused = true)]
async fn a_password_waits_for_as_long_as_the_disk_refuses_its_source() {
    let (_, store, mut app, source) = refused().await;
    store.set_disk(Mood::IsFull);
    save(&mut app, source);
    assert!(app.runtime().store_refused_password(source).await);
    app.until(|app| password_of(app, source) == PasswordState::Saving)
        .await;
    app.until(|app| password_of(app, source) == PasswordState::OnlyThisSession)
        .await;
    assert_eq!(store.stored_password(source), None);
    store.set_disk(Mood::Works);
    save(&mut app, source);
    assert!(app.runtime().store_refused_password(source).await);
    app.until(|app| password_of(app, source) == PasswordState::InKeychain)
        .await;
}

/// The keychain gets a password only if the last thing that the human has said about it was to keep it.
#[tokio::test(start_paused = true)]
async fn whoever_says_something_else_does_not_find_it_in_the_keychain() {
    let change = |source, config, password| Command::ChangeSource {
        source,
        name: "new".into(),
        environment: Environment::Local,
        config,
        password,
    };
    let elsewhere = || {
        let SourceConfig::Postgres(mut config) = config() else {
            panic!("not PostgreSQL")
        };
        config.host = "db.example.com".into();
        SourceConfig::Postgres(config)
    };
    for what in ["forget", "go elsewhere", "only now", "remove", "leave"] {
        let (fake, store, mut app, source) = refused().await;
        match what {
            "forget" => drop(app.press(change(source, config(), PasswordChange::Forget))),
            "go elsewhere" => drop(app.press(change(source, elsewhere(), PasswordChange::Keep))),
            "only now" => {
                fake.demand_password("another");
                let tab = app.tab_of(source, "SELECT 1");
                let run = app.run(tab);
                app.until_asked(source).await;
                let only_now = PasswordAnswer::Use {
                    password: Secret::new("another"),
                    keep: KeepPassword::ThisSession,
                };
                app.answer(source, only_now);
                // While the server looks at it, the disk takes the source.
                save(&mut app, source);
                assert!(!app.runtime().store_refused_password(source).await);
                assert_eq!(app.until_over(run).await, ALL);
            }
            _ => {
                store.set_disk(Mood::IsFull);
                app.press(Command::RemoveSource {
                    source,
                    leave_password: what == "leave",
                });
                let failed = Some(Removal::Failed(StoreError::DiskFull));
                app.until(|app| app.workspace.removal(source) == failed)
                    .await;
                store.set_disk(Mood::Works);
            }
        }
        save(&mut app, source);
        let waited = app.runtime().store_refused_password(source).await;
        assert!(!waited, "{what}");
        app.runtime().closer().close().await;
        while app.hear().await.is_some() {}
        assert_eq!(store.stored_password(source), None, "{what}");
        assert_ne!(password_of(&app, source), PasswordState::InKeychain);
    }
}

/// A source whose password "old" the server has refused, so that the human is asked for another one. The keychain still
/// asks them something: about that password if it `has_begun` with it, and else about the one before.
async fn asked_while_the_keychain_waits(
    has_begun: bool,
) -> (
    FakeConnector,
    Arc<FakeStore>,
    App,
    (SourceId, RunId),
    Arc<Lock>,
) {
    let fake = demanding();
    let stored = stored(7, PasswordState::InKeychain);
    let store = Arc::new(match has_begun {
        true => FakeStore::default(),
        false => FakeStore::holding(stored.clone()),
    });
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    let mut app = app(&fake, &store);
    let source = if has_begun {
        add(&mut app, Some("old"))
    } else {
        let change = |password| Command::ChangeSource {
            source: stored.id,
            name: "new".into(),
            environment: Environment::Local,
            config: config(),
            password,
        };
        app.press(change(PasswordChange::Forget));
        human.reached().await;
        app.press(change(PasswordChange::New(Secret::new("old"))));
        stored.id
    };
    human.reached().await;
    let tab = app.tab_of(source, "SELECT 1");
    let run = app.run(tab);
    app.until_asked(source).await;
    (fake, store, app, (source, run), human)
}

/// The server has refused the older one, and another was typed since.
#[tokio::test(start_paused = true)]
async fn an_older_password_is_worth_nothing_once_another_was_typed() {
    for has_begun in [false, true] {
        for keep in [KeepPassword::ThisSession, KeepPassword::InKeychain] {
            for then in ["refused too", "quits before the server answers", "taken"] {
                let what = format!("{then}, {keep:?}, {has_begun}");
                let (fake, store, mut app, (source, run), human) =
                    asked_while_the_keychain_waits(has_begun).await;
                let server = Gate::new();
                if then == "refused too" {
                    let password = Secret::new("wrong");
                    app.answer(source, PasswordAnswer::Use { password, keep });
                    app.until_asked(source).await;
                } else {
                    fake.on_connect(script().hold(&server));
                    let password = Secret::new("right");
                    app.answer(source, PasswordAnswer::Use { password, keep });
                    server.reached().await;
                }
                human.open();
                app.until(|app| password_of(app, source) != PasswordState::Saving)
                    .await;
                assert_eq!(password_of(&app, source), PasswordState::NotGiven, "{what}");
                let (state, stored) = match (then, keep) {
                    ("taken", KeepPassword::InKeychain) => {
                        (PasswordState::InKeychain, Some(Secret::new("right")))
                    }
                    ("taken", KeepPassword::ThisSession) => {
                        (PasswordState::OnlyThisSessionByChoice, None)
                    }
                    _ => (PasswordState::NotGiven, None),
                };
                if then == "taken" {
                    server.open();
                    assert_eq!(app.until_over(run).await, ALL, "{what}");
                }
                app.runtime().closer().close().await;
                while app.hear().await.is_some() {}
                assert_eq!(password_of(&app, source), state, "{what}");
                assert!(store.stored_password(source) == stored, "{what}");
            }
        }
    }
}

/// It went in while the other one was typed, so the human has to know.
#[tokio::test(start_paused = true)]
async fn an_older_password_that_the_keychain_does_not_give_back_is_named() {
    let (_, store, mut app, (source, _), human) = asked_while_the_keychain_waits(true).await;
    let wrong = PasswordAnswer::Use {
        password: Secret::new("wrong"),
        keep: KeepPassword::ThisSession,
    };
    app.answer(source, wrong);
    app.until_asked(source).await;
    store.set_keychain(Mood::Refuses);
    human.open();
    app.until(|app| app.workspace.has_left_password(source))
        .await;
    assert_eq!(password_of(&app, source), PasswordState::NotGiven);
}

/// The disk has no room for the newer one, so nothing takes the place of the older one in the keychain.
#[tokio::test(start_paused = true)]
async fn an_older_password_goes_also_if_the_newer_one_has_to_wait() {
    let (_, store, mut app, (source, run), human) = asked_while_the_keychain_waits(true).await;
    store.set_disk(Mood::IsFull);
    app.press(Command::ChangeSource {
        source,
        name: "renamed".into(),
        environment: Environment::Local,
        config: config(),
        password: PasswordChange::New(Secret::new("right")),
    });
    assert_eq!(app.until_over(run).await, ALL);
    human.open();
    app.until(|app| password_of(app, source) == PasswordState::OnlyThisSession)
        .await;
    assert_eq!(store.stored_password(source), None);
    store.set_disk(Mood::Works);
    save(&mut app, source);
    assert!(app.runtime().store_refused_password(source).await);
    app.until(|app| password_of(app, source) == PasswordState::InKeychain)
        .await;
    assert_eq!(store.stored_password(source), Some(Secret::new("right")));
}

/// A server can count how often it was wrong.
#[tokio::test(start_paused = true)]
async fn an_older_password_is_not_tried_again() {
    let (_, _, mut app, (source, run), human) = asked_while_the_keychain_waits(false).await;
    let wrong = PasswordAnswer::Use {
        password: Secret::new("wrong"),
        keep: KeepPassword::ThisSession,
    };
    app.answer(source, wrong);
    app.until_asked(source).await;
    human.open();
    app.until(|app| password_of(app, source) == PasswordState::NotGiven)
        .await;
    app.cancel(run);
    app.until(|app| app.workspace.password_question(source).is_none())
        .await;
    let tab = app.tab_of(source, "SELECT 1");
    app.run(tab);
    let question = app.until_asked(source).await;
    assert!(
        matches!(question.why, PasswordNeed::Missing(_)),
        "{:?}",
        question.why
    );
}

/// The keychain was busy for so long that the disk refuses the older password only after the newer one was typed.
#[tokio::test(start_paused = true)]
async fn an_older_password_does_not_wait_for_the_disk_either() {
    for is_refused_too in [false, true] {
        let (fake, store, mut app, (source, _), human) =
            asked_while_the_keychain_waits(false).await;
        store.set_disk(Mood::IsFull);
        save(&mut app, source);
        let server = Gate::new();
        if !is_refused_too {
            fake.on_connect(script().hold(&server));
        }
        let only_now = PasswordAnswer::Use {
            password: Secret::new(if is_refused_too { "wrong" } else { "right" }),
            keep: KeepPassword::ThisSession,
        };
        app.answer(source, only_now);
        match is_refused_too {
            true => drop(app.until_asked(source).await),
            false => server.reached().await,
        }
        human.open();
        app.until(|app| password_of(app, source) != PasswordState::Saving)
            .await;
        store.set_disk(Mood::Works);
        save(&mut app, source);
        assert!(!app.runtime().store_refused_password(source).await);
        app.runtime().closer().close().await;
        assert_eq!(store.stored_password(source), None);
    }
}

/// It would have been asked already, and would ask the human once more.
#[tokio::test(start_paused = true)]
async fn one_that_the_keychain_refused_does_not_wait_for_the_disk() {
    let (fake, store) = (demanding(), Arc::new(FakeStore::default()));
    store.set_keychain(Mood::Refuses);
    let mut app = app(&fake, &store);
    let source = add(&mut app, Some("right"));
    app.until(|app| password_of(app, source) == PasswordState::OnlyThisSession)
        .await;
    store.set_keychain(Mood::Works);
    assert!(!app.runtime().store_refused_password(source).await);
    assert_eq!(store.stored_password(source), None);
}
