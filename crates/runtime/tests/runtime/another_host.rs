//! What becomes of the password for the old server when a source gets another one. The disk can refuse that, and then the
//! next start has the old server and looks for it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tandem_core::{
    Command, Effect, Environment, Extent, KeepPassword, PasswordAnswer, PasswordChange,
    PasswordState, Removal, RunEnd, Secret, Source, SourceConfig, SourceId, StoreError,
};
use tandem_testkit::{FakeConnector, script};

use crate::support::{App, FakeStore, Lock, Mood, config, stored};

const ID: SourceId = SourceId::new(7);
const ALL: RunEnd = RunEnd::Succeeded(Extent::All);

fn old() -> Option<Secret> {
    Some(Secret::new("old"))
}

fn new() -> PasswordChange {
    PasswordChange::New(Secret::new("new"))
}

fn at(host: &str) -> SourceConfig {
    let SourceConfig::Postgres(mut config) = config() else {
        unreachable!("the tests of runtime use PostgreSQL");
    };
    config.host = host.into();
    SourceConfig::Postgres(config)
}

fn to_host(host: &str, password: PasswordChange) -> Command {
    Command::ChangeSource {
        source: ID,
        name: "stored".into(),
        environment: Environment::Local,
        config: at(host),
        password,
    }
}

fn elsewhere(password: PasswordChange) -> Command {
    to_host("db.example.com", password)
}

fn back(password: PasswordChange) -> Command {
    to_host("localhost", password)
}

/// The password is in the keychain since an earlier session, and the disk is full.
fn full() -> (FakeConnector, Arc<FakeStore>, App) {
    let fake = FakeConnector::new();
    fake.demand_password("old");
    fake.on("SELECT 1", script().rows(1));
    let store = Arc::new(FakeStore::holding(stored(7, PasswordState::InKeychain)));
    store.put_password(ID, "old");
    store.set_disk(Mood::IsFull);
    let app = App::with(Arc::new(fake.clone()), store.clone());
    (fake, store, app)
}

/// And it has refused another host.
async fn moved(password: PasswordChange) -> (FakeConnector, Arc<FakeStore>, App) {
    let (fake, store, mut app) = full();
    let is_new = matches!(password, PasswordChange::New(_));
    app.press(elsewhere(password));
    app.until(|app| !app.workspace.is_saved(ID)).await;
    match is_new {
        true => {
            app.until(|app| app.password(ID) == PasswordState::OnlyThisSession)
                .await;
        }
        false => keychain_is_done(&app).await,
    }
    (fake, store, app)
}

/// With everything that was wanted of it until now. This is its next errand, and no password waits for the disk.
async fn keychain_is_done(app: &App) {
    assert!(!app.runtime().store_refused_password(ID).await);
}

/// By itself, so nothing says when.
async fn until_gone(app: &mut App, store: &FakeStore) {
    let start = Instant::now();
    while store.stored_password(ID).is_some() {
        assert!(start.elapsed() < Duration::from_secs(60), "it stays");
        app.listen_really(Duration::from_millis(1)).await;
    }
}

/// The workspace saves it again, and now there is room.
fn save(app: &mut App, store: &FakeStore) {
    store.set_disk(Mood::Works);
    let now = app.workspace.source(ID).unwrap().clone();
    let runtime = app.runtime.as_mut().unwrap();
    runtime.carry_out(vec![Effect::SaveSource(now)]);
}

async fn end(app: &mut App) {
    app.runtime().closer().close().await;
    while app.hear().await.is_some() {}
}

#[tokio::test(start_paused = true)]
async fn the_old_password_is_there_as_long_as_the_disk_has_the_old_host() {
    for (password, state) in [
        (PasswordChange::Keep, PasswordState::NotGiven),
        (new(), PasswordState::OnlyThisSession),
    ] {
        let (fake, store, mut app) = moved(password).await;
        assert_eq!(app.password(ID), state);
        assert_eq!(store.stored_password(ID), old());

        // "Quit without saving."
        end(&mut app).await;
        assert_eq!(app.password(ID), state);
        assert!(!app.workspace.has_left_password(ID), "it is still needed");
        assert_eq!(store.stored_password(ID), old());
        store.set_disk(Mood::Works);
        let mut next = App::with(Arc::new(fake.clone()), store.clone());
        assert_eq!(next.password(ID), PasswordState::InKeychain);
        let tab = next.tab_of(ID, "SELECT 1");
        let run = next.run(tab);
        assert_eq!(next.until_over(run).await, ALL, "nobody was asked");
    }
}

#[tokio::test(start_paused = true)]
async fn it_goes_once_the_disk_has_the_new_host() {
    for quits_at_once in [false, true] {
        let (_, store, mut app) = moved(PasswordChange::Keep).await;
        save(&mut app, &store);
        match quits_at_once {
            true => end(&mut app).await,
            false => until_gone(&mut app, &store).await,
        }
        assert_eq!(store.stored_password(ID), None, "{quits_at_once}");
        assert_eq!(app.password(ID), PasswordState::NotGiven);
        assert!(!app.workspace.has_left_password(ID));
        let on_disk = store.stored(ID).unwrap();
        assert_eq!(on_disk.password, PasswordState::NotGiven);
    }
}

/// The disk refuses it once more, and then a third host.
#[tokio::test(start_paused = true)]
async fn it_waits_for_as_long_as_it_takes() {
    let (_, store, mut app) = moved(PasswordChange::Keep).await;
    save(&mut app, &FakeStore::default());
    app.press(to_host("other.example.com", PasswordChange::Keep));
    keychain_is_done(&app).await;
    assert_eq!(store.stored_password(ID), old());
    save(&mut app, &store);
    until_gone(&mut app, &store).await;
}

#[tokio::test(start_paused = true)]
async fn if_the_keychain_keeps_it_then_it_is_named_once_and_not_before() {
    let (_, store, mut app) = moved(PasswordChange::Keep).await;
    store.set_keychain(Mood::Refuses);
    save(&mut app, &store);
    app.until(|app| app.workspace.has_left_password(ID)).await;
    // It is not asked again with everything that is saved, or it would let go of it now.
    store.set_keychain(Mood::Works);
    save(&mut app, &store);
    end(&mut app).await;
    assert_eq!(store.stored_password(ID), old());
}

/// Nobody has to wait for the disk who wants it gone.
#[tokio::test(start_paused = true)]
async fn whoever_forgets_it_or_removes_the_source_does_not_wait_for_the_disk() {
    for what in ["with the new host", "after it", "remove"] {
        let (_, store, mut app) = match what {
            "with the new host" => moved(PasswordChange::Forget).await,
            _ => moved(PasswordChange::Keep).await,
        };
        match what {
            "after it" => drop(app.press(elsewhere(PasswordChange::Forget))),
            "remove" => {
                app.press(Command::RemoveSource {
                    source: ID,
                    leave_password: false,
                });
                let failed = Some(Removal::Failed(StoreError::DiskFull));
                app.until(|app| app.workspace.removal(ID) == failed).await;
            }
            _ => {}
        }
        keychain_is_done(&app).await;
        assert_eq!(store.stored_password(ID), None, "{what}");
        end(&mut app).await;
        assert_eq!(app.password(ID), PasswordState::NotGiven, "{what}");
        assert!(!app.workspace.has_left_password(ID), "{what}");
    }
}

/// The source says that it has no password since it went to the other host, and that is so for the next start too.
#[tokio::test(start_paused = true)]
async fn back_at_the_old_host_nobody_believes_that_it_is_still_there() {
    for has_room in [true, false] {
        let (_, store, mut app) = moved(PasswordChange::Keep).await;
        if has_room {
            store.set_disk(Mood::Works);
        }
        app.press(back(PasswordChange::Keep));
        assert_eq!(app.password(ID), PasswordState::NotGiven);
        end(&mut app).await;
        let (on_disk, there) = (store.stored(ID).unwrap(), store.stored_password(ID));
        match has_room {
            true => assert_eq!((on_disk.password, there), (PasswordState::NotGiven, None)),
            // Then the disk has never heard of any of it.
            false => assert_eq!(
                (on_disk.password, there),
                (PasswordState::InKeychain, old())
            ),
        }
    }
}

/// There is one entry for each source, so the older wish would delete the new one.
#[tokio::test(start_paused = true)]
async fn one_that_was_typed_for_the_new_host_takes_its_place_and_stays() {
    for typed_with_the_host in [true, false] {
        for quits_at_once in [false, true] {
            let (_, store, mut app) = match typed_with_the_host {
                true => moved(new()).await,
                false => moved(PasswordChange::Keep).await,
            };
            if !typed_with_the_host {
                app.press(Command::SetPassword {
                    source: ID,
                    password: Secret::new("new"),
                });
                app.until(|app| app.password(ID) == PasswordState::OnlyThisSession)
                    .await;
            }
            save(&mut app, &store);
            assert!(app.runtime().store_refused_password(ID).await);
            if !quits_at_once {
                app.until(|app| app.password(ID) == PasswordState::InKeychain)
                    .await;
                save(&mut app, &store);
                keychain_is_done(&app).await;
            }
            end(&mut app).await;
            assert_eq!(store.stored_password(ID), Some(Secret::new("new")));
            assert!(!app.workspace.has_left_password(ID));
        }
    }
}

/// The answer is about the new host. The old password is for the other one, which the disk still has.
#[tokio::test(start_paused = true)]
async fn only_now_at_the_new_host_says_nothing_about_the_old_one() {
    let (fake, store, mut app) = moved(PasswordChange::Keep).await;
    fake.demand_password("new");
    let tab = app.tab_of(ID, "SELECT 1");
    let run = app.run(tab);
    app.until_asked(ID).await;
    let only_now = PasswordAnswer::Use {
        password: Secret::new("new"),
        keep: KeepPassword::ThisSession,
    };
    app.answer(ID, only_now);
    assert_eq!(app.until_over(run).await, ALL);
    keychain_is_done(&app).await;
    assert_eq!(app.password(ID), PasswordState::OnlyThisSessionByChoice);
    assert_eq!(store.stored_password(ID), old());

    save(&mut app, &store);
    until_gone(&mut app, &store).await;
}

/// It goes in after the host has changed, and is still the one of the host that the disk has.
#[tokio::test(start_paused = true)]
async fn one_that_the_keychain_had_in_its_hands_waits_too() {
    let (_, store, mut app) = full();
    store.set_disk(Mood::Works);
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    app.press(Command::SetPassword {
        source: ID,
        password: Secret::new("newer"),
    });
    human.reached().await;
    store.set_disk(Mood::IsFull);
    app.press(elsewhere(PasswordChange::Keep));
    app.until(|app| !app.workspace.is_saved(ID)).await;
    human.open();
    keychain_is_done(&app).await;
    assert_eq!(store.stored_password(ID), Some(Secret::new("newer")));
    assert_eq!(app.password(ID), PasswordState::NotGiven);

    save(&mut app, &store);
    until_gone(&mut app, &store).await;
}

/// The source comes first and the order to forget after it, and the keychain can be done between the two.
#[tokio::test(start_paused = true)]
async fn one_that_goes_in_before_the_order_to_forget_waits_too() {
    let (_, store, mut app) = full();
    store.set_disk(Mood::Works);
    // Otherwise nobody knows yet where it has led.
    let tab = app.tab_of(ID, "SELECT 1");
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, ALL);
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    app.press(Command::SetPassword {
        source: ID,
        password: Secret::new("newer"),
    });
    human.reached().await;
    store.set_disk(Mood::IsFull);
    let mut moved = Source::clone(app.workspace.source(ID).unwrap());
    moved.config = at("db.example.com");
    let runtime = app.runtime.as_mut().unwrap();
    runtime.carry_out(vec![Effect::SaveSource(Arc::new(moved))]);
    human.open();
    keychain_is_done(&app).await;
    assert_eq!(store.stored_password(ID), Some(Secret::new("newer")));
}

/// What the keychain still has is the old one, and that goes in a moment.
#[tokio::test(start_paused = true)]
async fn if_the_keychain_refuses_only_the_new_one_then_nothing_was_left_behind() {
    let (_, store, mut app) = moved(PasswordChange::Keep).await;
    store.set_keychain(Mood::RefusesOnce);
    save(&mut app, &store);
    app.press(Command::SetPassword {
        source: ID,
        password: Secret::new("new"),
    });
    until_gone(&mut app, &store).await;
    end(&mut app).await;
    assert_eq!(app.password(ID), PasswordState::OnlyThisSession);
    assert!(!app.workspace.has_left_password(ID));
}

/// The one for the new host was on its way in when the human chose "until you quit". The order to take out the old one
/// comes after it, finds nothing of the old host, and must not keep quiet about the other one. Nor wait for the disk,
/// which has the new host and only lacks a name.
#[tokio::test(start_paused = true)]
async fn one_for_the_new_host_that_the_keychain_keeps_is_told() {
    for has_another_name in [false, true] {
        let (fake, store, mut app) = moved(PasswordChange::Keep).await;
        fake.demand_password("right");
        let human = Arc::new(Lock::default());
        store.set_keychain(Mood::WaitsFor(human.clone()));
        save(&mut app, &store);
        app.press(Command::SetPassword {
            source: ID,
            password: Secret::new("wrong"),
        });
        human.reached().await;
        let tab = app.tab_of(ID, "SELECT 1");
        let run = app.run(tab);
        app.until_asked(ID).await;
        let only_now = PasswordAnswer::Use {
            password: Secret::new("right"),
            keep: KeepPassword::ThisSession,
        };
        app.answer(ID, only_now);
        assert_eq!(app.until_over(run).await, ALL);
        if has_another_name {
            store.set_disk(Mood::IsFull);
            app.press(Command::ChangeSource {
                source: ID,
                name: "another".into(),
                environment: Environment::Local,
                config: app.workspace.source(ID).unwrap().config.clone(),
                password: PasswordChange::Keep,
            });
            app.until(|app| !app.workspace.is_saved(ID)).await;
        }

        store.set_keychain(Mood::Refuses);
        human.open();
        end(&mut app).await;
        assert_eq!(store.stored_password(ID), Some(Secret::new("wrong")));
        assert_eq!(app.password(ID), PasswordState::OnlyThisSessionByChoice);
        assert!(app.workspace.has_left_password(ID), "{has_another_name}");
    }
}
