//! A password that Tandem does not have is asked for once, and never goes where it was not given for (SRC-2, SRC-3).

use std::sync::Arc;
use std::time::Duration;

use tandem_core::{
    CancelReason, Command, ConnectCause, Effect, Environment, Extent, KeepPassword, PasswordAnswer,
    PasswordChange, PasswordNeed, PasswordState, RunEnd, RunError, RunId, RunState, Secret, Source,
    SourceChange, SourceConfig, SourceId,
};
use tandem_testkit::{FakeConnector, Gate, connect_error, script};

use crate::door::Door;
use crate::support::{App, FakeStore, Lock, Mood, config, stored};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const NO_PASSWORD: RunEnd = RunEnd::Cancelled(CancelReason::NoPassword);
const ID: SourceId = SourceId::new(7);
const HERE: &str = "localhost";
const ELSEWHERE: &str = "db.example.com";

fn use_it(password: &str, keep: KeepPassword) -> PasswordAnswer {
    PasswordAnswer::Use {
        password: Secret::new(password),
        keep,
    }
}

fn kept(password: &str) -> PasswordAnswer {
    use_it(password, KeepPassword::InKeychain)
}

fn some(password: &str) -> Option<String> {
    Some(password.to_owned())
}

/// A server that wants "right", and a source of which the keychain has this, if anything. Connecting takes a moment, and
/// in that all runs arrive that were started together.
fn world(in_keychain: Option<&str>) -> (Door, Arc<FakeStore>, App) {
    let door = Door::default();
    door.demand(HERE, "right");
    door.fake
        .on_connect(script().wait(Duration::from_millis(50)));
    door.fake.on("SELECT 1", script().rows(1));
    let state = match in_keychain {
        Some(_) => PasswordState::InKeychain,
        None => PasswordState::NotGiven,
    };
    let store = Arc::new(FakeStore::holding(stored(ID.number(), state)));
    if let Some(password) = in_keychain {
        store.put_password(ID, password);
    }
    let app = App::with(Arc::new(door.clone()), store.clone());
    (door, store, app)
}

/// Everything as it is, but at this host.
fn change(host: &str, password: PasswordChange) -> Command {
    let SourceConfig::Postgres(mut config) = config() else {
        panic!("not PostgreSQL")
    };
    config.host = host.into();
    Command::ChangeSource {
        source: ID,
        name: "stored".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config),
        password,
    }
}

impl App {
    fn runs(&mut self, count: usize) -> Vec<RunId> {
        let one = |_| {
            let tab = self.tab("SELECT 1");
            self.run(tab)
        };
        (0..count).map(one).collect()
    }

    async fn all_end(&mut self, runs: &[RunId], as_this: &RunEnd) {
        for run in runs {
            assert_eq!(self.until_over(*run).await, *as_this);
        }
    }

    /// How often the interface was told of a question that can be answered.
    fn times_asked(&self) -> usize {
        let asked = |command: &&Command| matches!(command, Command::SourceChanged { change: SourceChange::Question(Some(one)), .. } if !one.answered);
        self.heard
            .iter()
            .map(|(_, heard)| heard)
            .filter(asked)
            .count()
    }

    fn told_states(&self) -> Vec<PasswordState> {
        let states = self.heard.iter().filter_map(|(_, heard)| match heard {
            Command::SourceChanged {
                change: SourceChange::Password(state),
                ..
            } => Some(*state),
            _ => None,
        });
        states.collect()
    }
}

// ---------------------------------------------------------------- one question

#[tokio::test(start_paused = true)]
async fn ten_runs_ask_once_and_one_answer_is_for_all_of_them() {
    let (door, store, mut app) = world(None);
    let runs = app.runs(10);
    let question = app.until_asked(ID).await;
    assert_eq!(question.run, Some(runs[0]), "the first one waits longest");
    assert!(matches!(question.why, PasswordNeed::Missing(_)));
    app.listen_for(Duration::from_secs(600)).await;
    assert_eq!(app.times_asked(), 1);
    assert_eq!(door.passwords(HERE), [None], "one knocked for all");
    for run in &runs {
        assert_eq!(app.workspace.run(*run).unwrap().state, RunState::Queued);
    }

    app.answer(ID, kept("right"));
    app.all_end(&runs, &ALL).await;
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    assert_eq!(app.workspace.password_question(ID), None);
    assert_eq!(app.times_asked(), 1);
    assert_eq!(door.passwords(HERE)[1..], vec![some("right"); 10]);
    assert_eq!(store.stored_password(ID), Some(Secret::new("right")));
    assert_eq!(*store.asked.lock().unwrap(), 0, "there was none to ask for");
}

#[tokio::test(start_paused = true)]
async fn a_wrong_password_asks_again_says_why_and_is_kept_nowhere() {
    let (door, store, mut app) = world(None);
    let runs = app.runs(3);
    app.until_asked(ID).await;
    for wrong in ["wrong", "wrong too"] {
        app.answer(ID, kept(wrong));
        assert!(app.workspace.password_question(ID).unwrap().answered);
        let question = app.until_asked(ID).await;
        let refused = connect_error(ConnectCause::WrongPassword);
        assert_eq!(question.why, PasswordNeed::Refused(refused));
        assert_eq!(question.run, Some(runs[0]), "it stays in the same tab");
        assert_eq!(app.password(ID), PasswordState::NotGiven);
    }
    app.answer(ID, kept("right"));
    app.all_end(&runs, &ALL).await;
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    // Each answer was tried once, and not once for each run.
    let tried = [
        None,
        some("wrong"),
        some("wrong too"),
        some("right"),
        some("right"),
        some("right"),
    ];
    assert_eq!(door.passwords(HERE), tried);
    let states = [PasswordState::Saving, PasswordState::InKeychain];
    assert_eq!(app.told_states(), states);
    assert_eq!(store.stored_password(ID), Some(Secret::new("right")));
}

/// Nobody has stored it while the server has not said yes, and after that it does not wait for anything else.
#[tokio::test(start_paused = true)]
async fn what_was_typed_goes_to_the_keychain_only_after_the_server_has_taken_it() {
    let (door, store, mut app) = world(None);
    let run = app.runs(1)[0];
    app.until_asked(ID).await;
    let gate = Gate::new();
    door.fake.on_connect(script().hold(&gate));
    app.answer(ID, kept("right"));
    gate.reached().await;
    app.listen_for(Duration::from_secs(10)).await;
    assert_eq!(app.password(ID), PasswordState::NotGiven);
    assert_eq!(store.stored_password(ID), None);
    gate.open();
    app.all_end(&[run], &ALL).await;
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    assert_eq!(store.stored_password(ID), Some(Secret::new("right")));
}

#[tokio::test(start_paused = true)]
async fn do_not_connect_ends_all_that_wait_and_sends_nothing() {
    let (door, _, mut app) = world(None);
    let runs = app.runs(10);
    app.until_asked(ID).await;
    // Started before the answer, and not at the door yet.
    let late = app.runs(1);
    app.answer(ID, PasswordAnswer::DoNotConnect);
    app.all_end(&runs, &NO_PASSWORD).await;
    app.all_end(&late, &NO_PASSWORD).await;
    app.listen_for(Duration::from_secs(600)).await;
    assert_eq!(app.times_asked(), 1);
    assert_eq!(app.workspace.password_question(ID), None);
    assert_eq!(door.fake.statements(), [""; 0]);
    assert_eq!(door.passwords(HERE), [None]);

    let again = app.runs(1);
    app.until_asked(ID).await;
    app.answer(ID, kept("right"));
    app.all_end(&again, &ALL).await;
}

/// The one who tries does not go on alone.
#[tokio::test(start_paused = true)]
async fn a_changed_database_ends_also_the_one_whose_answer_is_on_its_way() {
    let (door, store, mut app) = world(None);
    let runs = app.runs(2);
    app.until_asked(ID).await;
    door.fake.on_connect(script().hang());
    app.answer(ID, kept("right"));
    app.listen_for(Duration::from_secs(1)).await;
    let SourceConfig::Postgres(mut elsewhere) = config() else {
        panic!("not PostgreSQL")
    };
    elsewhere.database = "other".into();
    app.press(Command::ChangeSource {
        source: ID,
        name: "stored".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(elsewhere),
        password: PasswordChange::Keep,
    });
    app.all_end(&runs, &NO_PASSWORD).await;
    assert_eq!(app.workspace.password_question(ID), None);
    assert_eq!(store.stored_password(ID), None);
}

#[tokio::test(start_paused = true)]
async fn the_question_moves_when_the_run_it_stands_at_is_gone() {
    let (_, _, mut app) = world(None);
    let runs = app.runs(3);
    assert_eq!(app.until_asked(ID).await.run, Some(runs[0]));
    app.cancel(runs[1]);
    app.all_end(&runs[1..2], &RunEnd::Cancelled(CancelReason::ByHuman))
        .await;
    app.cancel(runs[0]);
    app.until(|app| {
        let question = app.workspace.password_question(ID);
        question.is_some_and(|question| question.run == Some(runs[2]))
    })
    .await;
    // Nobody is left, so nothing is asked.
    app.cancel(runs[2]);
    app.until(|app| app.workspace.password_question(ID).is_none())
        .await;
    app.listen_for(Duration::from_secs(600)).await;
    assert_eq!(app.workspace.password_question(ID), None);
}

#[tokio::test(start_paused = true)]
async fn whoever_tries_can_go_and_the_next_one_goes_on() {
    // The human cancels it, or the connector panics.
    for panics in [false, true] {
        let (door, store, mut app) = world(None);
        let runs = app.runs(3);
        app.until_asked(ID).await;
        let gate = Gate::new();
        door.fake.on_connect(script().hold(&gate).panic());
        app.answer(ID, kept("right"));
        gate.reached().await;
        door.fake.on_connect(script());
        if panics {
            gate.open();
        } else {
            app.cancel(runs[0]);
        }
        let end = app.until_over(runs[0]).await;
        let expected = if panics {
            RunEnd::Failed(RunError::Broken)
        } else {
            RunEnd::Cancelled(CancelReason::ByHuman)
        };
        assert_eq!(end, expected);
        app.all_end(&runs[1..], &ALL).await;
        app.until(|app| app.password(ID) == PasswordState::InKeychain)
            .await;
        assert_eq!(app.times_asked(), 1, "nobody types it twice");
        assert_eq!(store.stored_password(ID), Some(Secret::new("right")));
    }
}

/// A server that is not there is not there for the others either, and no password helps.
#[tokio::test(start_paused = true)]
async fn a_server_that_is_gone_ends_all_that_wait_for_the_same_connection() {
    let (door, store, mut app) = world(None);
    let runs = app.runs(5);
    app.until_asked(ID).await;
    let gone = connect_error(ConnectCause::ClosedPort);
    let after = Duration::from_secs(15);
    door.fake
        .on_connect(script().wait(after).fail(gone.clone()));
    app.answer(ID, kept("right"));
    let start = tokio::time::Instant::now();
    app.all_end(&runs, &RunEnd::Failed(RunError::Connect(gone)))
        .await;
    assert_eq!(start.elapsed(), after, "not one after the other");
    assert_eq!(door.passwords(HERE).len(), 2);
    assert_eq!(app.workspace.password_question(ID), None);
    assert_eq!(app.password(ID), PasswordState::NotGiven);
    assert_eq!(store.stored_password(ID), None);

    // The server has not seen the answer yet. It is the next thing to try, and nobody has to type it twice.
    door.fake.on_connect(script());
    let run = app.runs(1);
    app.all_end(&run, &ALL).await;
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    assert_eq!(app.times_asked(), 1);
    assert_eq!(door.passwords(HERE).last(), Some(&some("right")));
}

// ---------------------------------------------------------------- where a password is kept

#[tokio::test(start_paused = true)]
async fn a_password_for_this_session_is_kept_in_no_keychain() {
    let (_, store, mut app) = world(Some("old"));
    let runs = app.runs(4);
    let question = app.until_asked(ID).await;
    assert!(matches!(question.why, PasswordNeed::Refused(_)));
    app.answer(ID, use_it("right", KeepPassword::ThisSession));
    app.all_end(&runs, &ALL).await;
    let again = app.runs(1);
    app.all_end(&again, &ALL).await;
    app.listen_for(Duration::from_secs(1)).await;
    assert_eq!(app.password(ID), PasswordState::OnlyThisSessionByChoice);
    assert_eq!(
        store.stored_password(ID),
        None,
        "or the next start would use the old one"
    );
    assert!(!app.workspace.has_left_password(ID));
    assert_eq!(store.stored(ID).unwrap().password, app.password(ID));

    // And then the human wants it after all.
    app.press(Command::StorePassword { source: ID });
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    assert_eq!(store.stored_password(ID), Some(Secret::new("right")));
}

#[tokio::test(start_paused = true)]
async fn an_old_password_that_the_keychain_keeps_is_told() {
    let (_, store, mut app) = world(Some("old"));
    let runs = app.runs(1);
    app.until_asked(ID).await;
    store.set_keychain(Mood::Refuses);
    app.answer(ID, use_it("right", KeepPassword::ThisSession));
    app.all_end(&runs, &ALL).await;
    app.until(|app| app.workspace.has_left_password(ID)).await;
    assert_eq!(app.password(ID), PasswordState::OnlyThisSessionByChoice);
}

/// Without a keychain, as on many a Linux, there is nothing to worry about.
#[tokio::test(start_paused = true)]
async fn a_keychain_that_never_had_one_is_not_blamed_for_keeping_it() {
    let (_, store, mut app) = world(None);
    store.set_keychain(Mood::Refuses);
    let runs = app.runs(1);
    app.until_asked(ID).await;
    app.answer(ID, kept("right"));
    app.all_end(&runs, &ALL).await;
    app.until(|app| app.password(ID) == PasswordState::OnlyThisSession)
        .await;
    app.press(change(ELSEWHERE, PasswordChange::Keep));
    app.listen_for(Duration::from_secs(1)).await;
    assert_eq!(app.password(ID), PasswordState::NotGiven);
    assert!(!app.workspace.has_left_password(ID));
}

// ---------------------------------------------------------------- the keychain

#[tokio::test(start_paused = true)]
async fn the_keychain_is_asked_once_for_ten_runs_and_again_if_the_human_wants() {
    let (door, store, mut app) = world(Some("right"));
    store.set_keychain(Mood::Refuses);
    let runs = app.runs(10);
    let question = app.until_asked(ID).await;
    assert_eq!(question.why, PasswordNeed::NotHandedOver);
    assert_eq!(door.came(), [], "nothing was sent");
    assert_eq!(app.password(ID), PasswordState::InKeychain);
    app.answer(ID, PasswordAnswer::AskKeychainAgain);
    app.until_asked(ID).await;
    assert_eq!(*store.asked.lock().unwrap(), 2);

    store.set_keychain(Mood::Works);
    app.answer(ID, PasswordAnswer::AskKeychainAgain);
    app.all_end(&runs, &ALL).await;
    assert_eq!(*store.asked.lock().unwrap(), 3);
    assert_eq!(app.told_states(), [], "it is where it was");
}

/// Ten wrong passwords at once could lock the role.
#[tokio::test(start_paused = true)]
async fn a_stored_password_that_is_wrong_is_tried_once() {
    let (door, store, mut app) = world(Some("old"));
    let runs = app.runs(10);
    let question = app.until_asked(ID).await;
    assert!(matches!(question.why, PasswordNeed::Refused(_)));
    app.listen_for(Duration::from_secs(1)).await;
    assert_eq!(door.passwords(HERE), [some("old")]);

    // The human has repaired it with another program.
    store.put_password(ID, "right");
    app.answer(ID, PasswordAnswer::AskKeychainAgain);
    app.all_end(&runs, &ALL).await;
}

/// What was refused once is not tried again when nobody has typed anything else.
#[tokio::test(start_paused = true)]
async fn asking_the_keychain_again_forgets_what_was_typed_and_refused() {
    let (door, store, mut app) = world(Some("right"));
    store.set_keychain(Mood::Refuses);
    let run = app.runs(1);
    app.until_asked(ID).await;
    app.answer(ID, kept("wrong"));
    app.until_asked(ID).await;
    store.set_keychain(Mood::Works);
    app.answer(ID, PasswordAnswer::AskKeychainAgain);
    app.all_end(&run, &ALL).await;
    assert_eq!(door.passwords(HERE), [some("wrong"), some("right")]);
}

/// Somebody has changed it on the server and in the keychain, and we still hold the old one.
#[tokio::test(start_paused = true)]
async fn asking_the_keychain_again_forgets_what_worked_before() {
    let (door, store, mut app) = world(Some("right"));
    let run = app.runs(1);
    app.all_end(&run, &ALL).await;
    door.demand(HERE, "new");
    store.put_password(ID, "new");
    let run = app.runs(1);
    app.until_asked(ID).await;
    app.answer(ID, PasswordAnswer::AskKeychainAgain);
    app.all_end(&run, &ALL).await;
    let tried = [some("right"), some("right"), some("new")];
    assert_eq!(door.passwords(HERE), tried);
}

#[tokio::test(start_paused = true)]
async fn a_password_that_is_gone_from_the_keychain_is_asked_for() {
    let (door, store, mut app) = world(Some("right"));
    store.passwords.lock().unwrap().clear();
    let runs = app.runs(2);
    let question = app.until_asked(ID).await;
    assert!(matches!(question.why, PasswordNeed::Missing(_)));
    assert_eq!(app.password(ID), PasswordState::NotGiven);
    assert_eq!(door.passwords(HERE), [None], "the connector can have one");
    app.answer(ID, PasswordAnswer::DoNotConnect);
    app.all_end(&runs, &NO_PASSWORD).await;
}

/// The prompt of the keychain stands there for as long as the human lets it.
#[tokio::test(start_paused = true)]
async fn a_run_that_is_cancelled_leaves_one_prompt_and_no_more() {
    let (_, store, mut app) = world(Some("right"));
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    let run = app.runs(1)[0];
    human.reached().await;
    app.cancel(run);
    app.until_over(run).await;
    for _ in 0..3 {
        let run = app.runs(1)[0];
        app.listen_really(Duration::from_millis(50)).await;
        app.cancel(run);
        app.until_over(run).await;
    }
    assert_eq!(*store.asked.lock().unwrap(), 1);
    human.open();
    let run = app.runs(1);
    app.all_end(&run, &ALL).await;
    assert_eq!(*store.asked.lock().unwrap(), 2, "for the last one");
}

// ---------------------------------------------------------------- a password from elsewhere

#[tokio::test(start_paused = true)]
async fn a_password_from_the_form_answers_the_question() {
    let secret = || Secret::new("right");
    let set = Command::SetPassword {
        source: ID,
        password: secret(),
    };
    for command in [set, change(HERE, PasswordChange::New(secret()))] {
        let (door, store, mut app) = world(None);
        let runs = app.runs(5);
        app.until_asked(ID).await;
        app.press(command);
        app.all_end(&runs, &ALL).await;
        app.until(|app| app.password(ID) == PasswordState::InKeychain)
            .await;
        assert_eq!(app.workspace.password_question(ID), None);
        assert_eq!(app.times_asked(), 1);
        assert_eq!(door.passwords(HERE).len(), 6);
        assert_eq!(store.stored_password(ID), Some(secret()));
    }
}

/// The server takes long to say no to the first one. Nobody waits for that.
#[tokio::test(start_paused = true)]
async fn a_newer_password_does_not_wait_for_an_older_one() {
    let (door, _, mut app) = world(Some("old"));
    door.fake.on_connect(script().hang());
    let slow = app.runs(1);
    app.listen_for(Duration::from_secs(1)).await;
    door.fake.on_connect(script());
    app.press(Command::SetPassword {
        source: ID,
        password: Secret::new("right"),
    });
    let next = app.runs(2);
    app.all_end(&next, &ALL).await;
    assert_eq!(app.end(slow[0]), None);
    assert_eq!(app.times_asked(), 0);
}

#[tokio::test(start_paused = true)]
async fn what_the_server_says_late_about_an_older_password_counts_for_nothing() {
    // It is refused, and a newer one was typed into the form meanwhile.
    let (door, _, mut app) = world(Some("old"));
    door.fake.on_connect(script().wait(Duration::from_secs(5)));
    let slow = app.runs(1);
    app.listen_for(Duration::from_secs(1)).await;
    door.fake.on_connect(script());
    app.press(Command::SetPassword {
        source: ID,
        password: Secret::new("right"),
    });
    let next = app.runs(2);
    app.all_end(&next, &ALL).await;
    app.all_end(&slow, &ALL).await;
    assert_eq!(app.times_asked(), 0);

    // It works, and the human has forgotten it meanwhile.
    let (door, _, mut app) = world(Some("right"));
    door.fake.on_connect(script().wait(Duration::from_secs(5)));
    let slow = app.runs(1);
    app.listen_for(Duration::from_secs(1)).await;
    door.fake.on_connect(script());
    app.press(change(HERE, PasswordChange::Forget));
    app.all_end(&slow, &ALL).await;
    let next = app.runs(1);
    app.until_asked(ID).await;
    app.answer(ID, PasswordAnswer::DoNotConnect);
    app.all_end(&next, &NO_PASSWORD).await;
    assert_eq!(door.passwords(HERE), [some("right"), None]);
}

/// The server would take the role without one, for all we know.
#[tokio::test(start_paused = true)]
async fn forgetting_while_the_question_is_open_tries_without_a_password() {
    let (door, _, mut app) = world(Some("old"));
    let run = app.runs(1);
    let question = app.until_asked(ID).await;
    assert!(matches!(question.why, PasswordNeed::Refused(_)));
    app.press(change(HERE, PasswordChange::Forget));
    app.until(|app| {
        let question = app.workspace.password_question(ID);
        question.is_some_and(|question| matches!(question.why, PasswordNeed::Missing(_)))
    })
    .await;
    assert_eq!(door.passwords(HERE), [some("old"), None]);
    app.cancel(run[0]);
    app.until_over(run[0]).await;
}

/// The workspace says both, and the runtime does not rely on it.
#[tokio::test(start_paused = true)]
async fn a_source_at_another_host_has_no_password_even_if_nobody_says_so() {
    let (door, _, mut app) = world(Some("right"));
    door.demand(ELSEWHERE, "other");
    let run = app.runs(1);
    app.all_end(&run, &ALL).await;
    let SourceConfig::Postgres(mut config) = config() else {
        panic!("not PostgreSQL")
    };
    config.host = ELSEWHERE.into();
    let mut source = stored(ID.number(), PasswordState::InKeychain);
    source.config = SourceConfig::Postgres(config);
    let source = Arc::new(source);
    let runtime = app.runtime.as_mut().unwrap();
    runtime.carry_out(vec![Effect::SaveSource(source.clone())]);
    let tested = runtime.test_change(source.clone(), source.config.clone());
    assert!(tested.await.is_err());
    assert_eq!(door.passwords(ELSEWHERE), [None]);
}

// ---------------------------------------------------------------- another host

/// Whatever was on its way when the host changed: a question, an answer, or the keychain that saves.
#[tokio::test(start_paused = true)]
async fn nothing_that_was_given_for_one_host_goes_to_another() {
    for moment in ["stored", "asked", "answered", "being saved", "told late"] {
        let in_keychain = (moment == "stored").then_some("right");
        let (door, store, mut app) = world(in_keychain);
        door.demand(ELSEWHERE, "other");
        let human = Arc::new(Lock::default());
        let runs = app.runs(3);
        match moment {
            "stored" => app.all_end(&runs, &ALL).await,
            "asked" => drop(app.until_asked(ID).await),
            "answered" => {
                app.until_asked(ID).await;
                door.fake.on_connect(script().hang());
                app.answer(ID, kept("right"));
                app.listen_for(Duration::from_millis(1)).await;
            }
            "being saved" => {
                app.until_asked(ID).await;
                // As long as the keychain holds a thread, no time passes here.
                door.fake.on_connect(script());
                store.set_keychain(Mood::WaitsFor(human.clone()));
                app.answer(ID, kept("right"));
                app.all_end(&runs, &ALL).await;
                human.reached().await;
            }
            _ => {
                app.until_asked(ID).await;
                app.answer(ID, kept("right"));
                // All is done and told, and the interface has not listened yet.
                tokio::time::sleep(Duration::from_secs(1)).await;
                assert_eq!(store.stored_password(ID), Some(Secret::new("right")));
            }
        }
        app.press(change(ELSEWHERE, PasswordChange::Keep));
        assert_eq!(app.password(ID), PasswordState::NotGiven, "{moment}");
        human.open();
        let moment_at_the_door = script().wait(Duration::from_millis(50));
        door.fake.on_connect(moment_at_the_door);
        let there = app.runs(3);
        let question = app.until_asked(ID).await;
        assert_eq!(question.run, Some(there[0]), "{moment}");
        for run in runs {
            app.until_over(run).await;
        }
        app.listen_for(Duration::from_secs(1)).await;
        assert_eq!(door.passwords(ELSEWHERE), [None], "{moment}");
        assert_eq!(app.password(ID), PasswordState::NotGiven, "{moment}");
        let on_disk = store.stored(ID).unwrap();
        assert_eq!(on_disk.password, PasswordState::NotGiven, "{moment}");
        assert_eq!(store.stored_password(ID), None, "{moment}");
        assert!(!app.workspace.has_left_password(ID));

        app.answer(ID, kept("other"));
        app.all_end(&there, &ALL).await;
        app.until(|app| app.password(ID) == PasswordState::InKeychain)
            .await;
        assert_eq!(store.stored_password(ID), Some(Secret::new("other")));
        let to_the_old = door.passwords(HERE);
        assert!(!to_the_old.contains(&some("other")), "{moment}");
    }
}

/// The entry stays, and nobody reads it. Going back to the old host does not bring it back either.
#[tokio::test(start_paused = true)]
async fn a_password_that_the_keychain_keeps_goes_nowhere() {
    let (door, store, mut app) = world(Some("right"));
    door.demand(ELSEWHERE, "other");
    store.set_keychain(Mood::Refuses);
    app.press(change(ELSEWHERE, PasswordChange::Keep));
    app.until(|app| app.workspace.has_left_password(ID)).await;
    store.set_keychain(Mood::Works);
    for host in [ELSEWHERE, HERE] {
        if host == HERE {
            app.press(change(HERE, PasswordChange::Keep));
        }
        let run = app.runs(1);
        app.until_asked(ID).await;
        app.answer(ID, PasswordAnswer::DoNotConnect);
        app.all_end(&run, &NO_PASSWORD).await;
        assert_eq!(door.passwords(host), [None]);
    }
    assert_eq!(*store.asked.lock().unwrap(), 0);
    // The second change tried again, and this time it went.
    assert_eq!(store.stored_password(ID), None);
    assert!(!app.workspace.has_left_password(ID));
}

/// The keychain may ask the human before it lets go of the old one, and the question for the new one does not wait for
/// that. Until then the old one is still there, and nobody looks at it.
#[tokio::test(start_paused = true)]
async fn the_old_password_is_not_read_while_the_keychain_still_has_it() {
    let (door, store, mut app) = world(Some("right"));
    door.demand(ELSEWHERE, "other");
    // As long as the keychain holds a thread, no time passes here.
    door.fake.on_connect(script());
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    app.press(change(ELSEWHERE, PasswordChange::Keep));
    let run = app.runs(1);
    app.until_asked(ID).await;
    human.reached().await;
    assert_eq!(store.stored_password(ID), Some(Secret::new("right")));
    let on_disk = store.stored(ID).unwrap();
    assert_eq!(on_disk.password, PasswordState::NotGiven);
    app.answer(ID, PasswordAnswer::AskKeychainAgain);
    app.until_asked(ID).await;
    let source = app.workspace.source(ID).unwrap().clone();
    let config = source.config.clone();
    let tested = app.runtime().test_change(source, config).await;
    assert!(tested.is_err());
    assert_eq!(door.passwords(ELSEWHERE), [None, None, None]);

    human.open();
    app.answer(ID, kept("other"));
    app.all_end(&run, &ALL).await;
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    assert_eq!(store.stored_password(ID), Some(Secret::new("other")));
    assert_eq!(*store.asked.lock().unwrap(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_new_password_for_another_host_replaces_the_old_one() {
    let (door, store, mut app) = world(Some("right"));
    door.demand(ELSEWHERE, "other");
    app.press(change(ELSEWHERE, PasswordChange::New(Secret::new("other"))));
    let run = app.runs(1);
    app.all_end(&run, &ALL).await;
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    assert_eq!(door.passwords(ELSEWHERE), [some("other")]);
    assert_eq!(store.stored_password(ID), Some(Secret::new("other")));
}

#[tokio::test(start_paused = true)]
async fn a_forgotten_password_is_gone_everywhere() {
    let (door, store, mut app) = world(Some("right"));
    let run = app.runs(1);
    app.all_end(&run, &ALL).await;
    // Ordered before, so its source still says that the keychain has one.
    let before = app.runs(1);
    app.press(change(HERE, PasswordChange::Forget));
    app.until_asked(ID).await;
    assert_eq!(app.password(ID), PasswordState::NotGiven);
    assert_eq!(door.passwords(HERE), [some("right"), None]);
    app.answer(ID, PasswordAnswer::DoNotConnect);
    app.all_end(&before, &NO_PASSWORD).await;
    app.listen_for(Duration::from_secs(1)).await;
    assert_eq!(store.stored_password(ID), None);
    let stored = store.stored(ID).unwrap();
    assert_eq!(stored.password, PasswordState::NotGiven);
}

#[tokio::test(start_paused = true)]
async fn a_password_that_was_forgotten_before_it_was_stored_is_never_stored() {
    let (_, store, mut app) = world(None);
    let disk = Arc::new(Lock::default());
    store.set_disk(Mood::WaitsFor(disk.clone()));
    app.press(change(HERE, PasswordChange::New(Secret::new("right"))));
    app.press(change(HERE, PasswordChange::Forget));
    app.listen_really(Duration::from_millis(50)).await;
    disk.open();
    app.runtime().closer().close().await;
    while app.hear().await.is_some() {}
    assert_eq!(app.password(ID), PasswordState::NotGiven);
    for (_, passwords) in &*store.history.lock().unwrap() {
        assert!(passwords.is_empty());
    }
}

// ---------------------------------------------------------------- testing a change

#[tokio::test(start_paused = true)]
async fn a_change_is_tested_with_the_password_only_for_the_same_login() {
    let SourceConfig::Postgres(same) = config() else {
        panic!("not PostgreSQL")
    };
    let mut other_database = same.clone();
    other_database.database = "other".into();
    other_database.schema = Some("sales".into());
    let mut other_role = same.clone();
    other_role.role = "owner".into();
    let mut other_port = same.clone();
    other_port.port = 5433;
    let mut other_host = same.clone();
    other_host.host = ELSEWHERE.into();
    for (to, expected) in [
        (same, some("right")),
        (other_database, some("right")),
        (other_role, None),
        (other_port, None),
        (other_host, None),
    ] {
        // Once with a password that is only in the keychain, and once with one that was used before.
        for used in [false, true] {
            let (door, _, mut app) = world(Some("right"));
            if used {
                let run = app.runs(1);
                app.all_end(&run, &ALL).await;
            }
            let to = SourceConfig::Postgres(to.clone());
            let source = app.workspace.source(ID).unwrap().clone();
            let tested = app.runtime().test_change(source, to).await;
            let came = door.came().last().unwrap().password.clone();
            assert_eq!(came, expected);
            let wanted = door.came().last().unwrap().host == HERE;
            assert_eq!(tested.is_ok(), expected.is_some() || !wanted);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_test_says_that_the_keychain_keeps_the_password_to_itself() {
    let (door, store, app) = world(Some("right"));
    store.set_keychain(Mood::Refuses);
    let source = app.workspace.source(ID).unwrap().clone();
    let tested = app.runtime().test_change(source, config()).await;
    let error = tested.unwrap_err();
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(error.message.contains("keychain"), "{}", error.message);
    assert_eq!(door.came(), [], "nothing was sent");
}

/// The form is open, and the human has forgotten the password or gone to another host meanwhile, in another window.
#[tokio::test(start_paused = true)]
async fn a_test_brings_no_forgotten_password_back() {
    let commands = [
        change(HERE, PasswordChange::Forget),
        change(ELSEWHERE, PasswordChange::Keep),
        change(ELSEWHERE, PasswordChange::New(Secret::new("other"))),
    ];
    // Also if nobody has used the source since the start.
    for (command, used) in commands.iter().flat_map(|one| [(one, true), (one, false)]) {
        let (door, _, mut app) = world(Some("right"));
        if used {
            let run = app.runs(1);
            app.all_end(&run, &ALL).await;
        }
        let as_opened: Arc<Source> = app.workspace.source(ID).unwrap().clone();
        app.press(command.clone());
        let tested = app.runtime().test_change(as_opened, config()).await;
        assert!(tested.is_err());
        assert_eq!(
            door.came().last().unwrap().password,
            None,
            "{command:?}, {used}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn nobody_hears_of_a_question_that_was_never_told() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1));
    let mut app = App::new(&fake);
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, ALL);
    app.listen_for(Duration::from_secs(1)).await;
    let about_a_source =
        |(_, heard): &&(_, Command)| matches!(heard, Command::SourceChanged { .. });
    assert_eq!(app.heard.iter().filter(about_a_source).count(), 0);
}
