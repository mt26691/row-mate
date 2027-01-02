//! A source is changed or removed, and its password is asked for (SRC-2, "Sources that need something").

use tandem_core::*;

use crate::desk::{Desk, config, run_tab, source, tally, work};

const ID: SourceId = SourceId::new(1);

/// Everything as it is, for a test to change one thing.
fn change(password: PasswordChange) -> Command {
    Command::ChangeSource {
        source: ID,
        name: "test".into(),
        environment: Environment::Local,
        config: config(),
        password,
    }
}

fn elsewhere(password: PasswordChange) -> Command {
    change_where(|config| config.host = "db.example.com".into(), password)
}

fn change_where(edit: impl Fn(&mut PostgresConfig), password: PasswordChange) -> Command {
    let SourceConfig::Postgres(mut config) = config() else {
        panic!("not PostgreSQL")
    };
    edit(&mut config);
    Command::ChangeSource {
        source: ID,
        name: "test".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config),
        password,
    }
}

fn forget(may_be_stored: bool, when: Forget) -> Effect {
    Effect::ForgetPassword {
        source: ID,
        may_be_stored,
        when,
    }
}

fn refused() -> ConnectError {
    ConnectError {
        cause: ConnectCause::WrongPassword,
        code: None,
        message: "no".into(),
    }
}

impl Desk {
    fn now(&self) -> Source {
        Source::clone(self.source(ID).unwrap())
    }

    fn learns(&mut self, change: SourceChange) -> Result<Applied, Rejection> {
        self.system(Command::SourceChanged { source: ID, change })
    }

    fn is_asked(&mut self, run: Option<RunId>) -> PasswordQuestion {
        let question = PasswordQuestion {
            why: PasswordNeed::Refused(refused()),
            run,
            answered: false,
        };
        self.learns(SourceChange::Question(Some(question.clone())))
            .unwrap();
        question
    }

    fn answer(&mut self, answer: PasswordAnswer) -> Result<Applied, Rejection> {
        self.human(Command::AnswerPassword { source: ID, answer })
    }

    fn session_is(&mut self, tab: TabId, open: bool) -> Applied {
        self.system(Command::SessionChanged { tab, open }).unwrap()
    }

    fn remove(&mut self) -> Result<Applied, Rejection> {
        self.human(Command::RemoveSource {
            source: ID,
            leave_password: false,
        })
    }
}

fn asks_runtime(answer: PasswordAnswer) -> Effect {
    Effect::AnswerPassword { source: ID, answer }
}

// ---------------------------------------------------------------- changing

#[test]
fn a_changed_source_is_saved_and_counts_at_once() {
    let mut desk = Desk::new();
    let applied = desk
        .human(Command::ChangeSource {
            source: ID,
            name: "orders".into(),
            environment: Environment::Production,
            config: config(),
            password: PasswordChange::Keep,
        })
        .unwrap();
    let now = desk.now();
    assert_eq!(*now.name, "orders");
    assert_eq!(now.environment, Environment::Production);
    assert_eq!(applied.events, [Event::SourceChanged(ID)]);
    assert_eq!(applied.effects, [Effect::SaveSource(now.into())]);

    let same = Desk::new().human(change(PasswordChange::Keep)).unwrap();
    assert_eq!((same.events, same.effects), (vec![], vec![]));
}

#[test]
fn a_source_that_is_not_on_the_disk_can_be_saved_again_as_it_is() {
    let mut desk = Desk::new();
    desk.learns(SourceChange::Saved(false)).unwrap();
    let again = desk.human(change(PasswordChange::Keep)).unwrap();
    assert_eq!(again.events, []);
    assert_eq!(again.effects, [Effect::SaveSource(desk.now().into())]);
    desk.learns(SourceChange::Saved(true)).unwrap();
    let same = desk.human(change(PasswordChange::Keep)).unwrap();
    assert_eq!(same.effects, []);
}

#[test]
fn the_password_of_a_changed_source_stays_goes_or_is_a_new_one() {
    let (mut desk, secret) = (Desk::new(), Secret::new("new"));
    let state = SourceChange::Password(PasswordState::InKeychain);
    desk.learns(state).unwrap();
    // The same role on the same server, so the password is as right as before.
    let same_login = change_where(
        |config| {
            config.database = "other".into();
            config.schema = Some("sales".into());
            config.tls = TlsMode::VerifyFull;
        },
        PasswordChange::Keep,
    );
    let applied = desk.human(same_login).unwrap();
    assert_eq!(desk.now().password, PasswordState::InKeychain);
    assert_eq!(applied.effects, [Effect::SaveSource(desk.now().into())]);

    let applied = desk.human(change(PasswordChange::New(secret.clone())));
    let applied = applied.unwrap();
    assert_eq!(desk.now().password, PasswordState::Saving);
    let saved = Effect::SaveSource(desk.now().into());
    let kept = Effect::SavePassword {
        source: ID,
        password: secret,
        may_be_stored: true,
    };
    assert_eq!(applied.effects, [saved, kept]);

    let applied = desk.human(change(PasswordChange::Forget)).unwrap();
    assert_eq!(desk.now().password, PasswordState::NotGiven);
    let saved = Effect::SaveSource(desk.now().into());
    assert_eq!(applied.effects, [saved, forget(true, Forget::Now)]);

    // Also together with another host: then they want it gone, and not only the host changed.
    let applied = desk.human(elsewhere(PasswordChange::Forget)).unwrap();
    assert!(applied.effects.contains(&forget(false, Forget::Now)));
}

/// Only the runtime knows whether one is there that is still on its way.
#[test]
fn with_a_new_password_it_says_whether_the_keychain_has_an_older_one() {
    let all = [
        (PasswordState::InKeychain, true),
        (PasswordState::Saving, false),
        (PasswordState::OnlyThisSession, false),
        (PasswordState::NotGiven, false),
    ];
    for is_left in [false, true] {
        for (state, is_there) in all {
            let secret = Secret::new("new");
            let set = Command::SetPassword {
                source: ID,
                password: secret.clone(),
            };
            for command in [set, change(PasswordChange::New(secret.clone()))] {
                let mut desk = Desk::new();
                desk.learns(SourceChange::Password(state)).unwrap();
                if is_left {
                    desk.learns(SourceChange::PasswordLeftBehind).unwrap();
                }
                let save = Effect::SavePassword {
                    source: ID,
                    password: secret.clone(),
                    may_be_stored: is_there || is_left,
                };
                let applied = desk.human(command).unwrap();
                assert!(applied.effects.contains(&save), "{state:?} {is_left}");
            }
        }
    }
}

/// Otherwise the next run sends it to whoever answers there.
#[test]
fn another_host_port_or_role_forgets_the_password() {
    type Edit = fn(&mut PostgresConfig);
    let edits: [Edit; 3] = [
        |config| config.host = "db.example.com".into(),
        |config| config.port = 5433,
        |config| config.role = "owner".into(),
    ];
    for edit in edits {
        let mut desk = Desk::new();
        for (state, may_be_stored) in [
            (PasswordState::InKeychain, true),
            (PasswordState::Saving, true),
            (PasswordState::OnlyThisSession, false),
            (PasswordState::NotGiven, false),
        ] {
            desk.learns(SourceChange::Password(state)).unwrap();
            let applied = desk.human(change_where(edit, PasswordChange::Keep));
            // In one step with the new host. In two, the app could end in between.
            let now = desk.now();
            assert_eq!(now.password, PasswordState::NotGiven);
            let forget = forget(may_be_stored, Forget::OnceSaved);
            let expected = [Effect::SaveSource(now.into()), forget];
            assert_eq!(applied.unwrap().effects, expected, "{state:?}");
            desk.learns(SourceChange::Forgotten).unwrap();
            desk.human(change(PasswordChange::Keep)).unwrap();
            desk.learns(SourceChange::Forgotten).unwrap();
        }
    }
}

/// The old one goes first, or it stays behind if the keychain then refuses the new one.
#[test]
fn a_new_password_for_another_host_comes_behind_the_end_of_the_old_one() {
    let (mut desk, password) = (Desk::new(), Secret::new("new"));
    let applied = desk.human(elsewhere(PasswordChange::New(password.clone())));
    assert_eq!(desk.now().password, PasswordState::Saving);
    let saved = Effect::SaveSource(desk.now().into());
    let kept = Effect::SavePassword {
        source: ID,
        password,
        may_be_stored: false,
    };
    let forget = forget(false, Forget::OnceSaved);
    assert_eq!(applied.unwrap().effects, [saved, forget, kept]);
}

/// "It is in the keychain" was said about the password for the old host. Stored with the new one, the next start would
/// send the old password there.
#[test]
fn what_was_said_about_a_forgotten_password_is_not_believed_any_more() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    let late = || {
        let question = PasswordQuestion {
            why: PasswordNeed::NotHandedOver,
            run: Some(run),
            answered: false,
        };
        [
            SourceChange::Password(PasswordState::Saving),
            SourceChange::Password(PasswordState::InKeychain),
            SourceChange::Question(Some(question)),
            SourceChange::PasswordLeftBehind,
        ]
    };
    assert_eq!(
        desk.learns(SourceChange::Forgotten),
        Err(Rejection::TooLate),
        "nobody wanted that"
    );
    desk.human(elsewhere(PasswordChange::Keep)).unwrap();
    desk.human(change(PasswordChange::Keep)).unwrap();
    for _ in 0..2 {
        for late in late() {
            assert_eq!(desk.learns(late), Err(Rejection::TooLate));
        }
        assert_eq!(desk.now().password, PasswordState::NotGiven);
        assert!(desk.learns(SourceChange::Saved(true)).is_ok());
        let heard = desk.learns(SourceChange::Forgotten).unwrap();
        assert_eq!((heard.events, heard.effects), (vec![], vec![]));
    }
    for news in late() {
        desk.learns(news).unwrap();
    }
    assert_eq!(desk.now().password, PasswordState::InKeychain);
    assert!(desk.password_question(ID).is_some());
}

#[test]
fn a_password_that_the_keychain_did_not_let_go_of_is_named_until_it_is_replaced() {
    let mut desk = Desk::new();
    let in_keychain = || SourceChange::Password(PasswordState::InKeychain);
    desk.learns(in_keychain()).unwrap();
    desk.human(elsewhere(PasswordChange::Keep)).unwrap();
    desk.learns(SourceChange::Forgotten).unwrap();
    assert!(!desk.has_left_password(ID));
    let told = desk.learns(SourceChange::PasswordLeftBehind).unwrap();
    assert_eq!(told.events, [Event::SourceChanged(ID)]);
    assert_eq!(told.effects, []);
    assert!(desk.has_left_password(ID));
    assert_eq!(desk.now().password, PasswordState::NotGiven, "never read");
    let again = desk.learns(SourceChange::PasswordLeftBehind).unwrap();
    assert_eq!(again.events, []);

    // With the next change it is tried again, and nobody has to remember that it may be there.
    let applied = desk.human(change(PasswordChange::Keep)).unwrap();
    assert!(!desk.has_left_password(ID));
    assert!(applied.effects.contains(&forget(true, Forget::OnceSaved)));
    desk.learns(SourceChange::Forgotten).unwrap();
    desk.learns(SourceChange::PasswordLeftBehind).unwrap();

    desk.learns(in_keychain()).unwrap();
    assert!(!desk.has_left_password(ID), "there is one entry");

    // Whoever wants the next one only now wants none in the keychain, so the runtime tries it again there too.
    let only_now = || SourceChange::Password(PasswordState::OnlyThisSessionByChoice);
    desk.learns(SourceChange::PasswordLeftBehind).unwrap();
    desk.learns(only_now()).unwrap();
    assert!(!desk.has_left_password(ID));
    desk.learns(SourceChange::PasswordLeftBehind).unwrap();
    assert!(desk.has_left_password(ID), "it says so if it stays");
}

/// Afterwards nobody but the interface can say where it is.
#[test]
fn a_password_that_stays_when_its_source_goes_is_known_of_after_that() {
    let remove = || Command::RemoveSource {
        source: ID,
        leave_password: true,
    };
    let removed = || SourceChange::Removed(Ok(()));
    let mut desk = Desk::new();
    desk.human(remove()).unwrap();
    desk.learns(SourceChange::PasswordLeftBehind).unwrap();
    desk.learns(removed()).unwrap();
    assert!(desk.source(ID).is_none() && desk.has_left_password(ID));

    // The keychain had refused once, and did not when it mattered.
    let mut desk = Desk::new();
    desk.learns(SourceChange::PasswordLeftBehind).unwrap();
    desk.human(remove()).unwrap();
    desk.learns(removed()).unwrap();
    assert!(!desk.has_left_password(ID));
}

/// "2 tabs are still connected the old way."
#[test]
fn a_connection_is_outdated_only_if_it_would_be_another_one_now() {
    let renamed = Command::ChangeSource {
        source: ID,
        name: "orders".into(),
        environment: Environment::Production,
        config: config(),
        password: PasswordChange::Keep,
    };
    let secret = || Secret::new("new");
    for (command, expected) in [
        (renamed, SessionState::Current),
        (elsewhere(PasswordChange::Keep), SessionState::Outdated),
        (
            change(PasswordChange::New(secret())),
            SessionState::Outdated,
        ),
        (change(PasswordChange::Forget), SessionState::Outdated),
    ] {
        let (mut desk, tab) = Desk::with_tab("SELECT 1");
        let unconnected = desk.open("SELECT 2");
        assert_eq!(desk.session(tab), None);
        assert_eq!(desk.session_is(tab, true).events, [Event::TabChanged(tab)]);
        assert_eq!(desk.session(tab), Some(SessionState::Current));
        let applied = desk.human(command).unwrap();
        assert_eq!(desk.session(tab), Some(expected));
        let told = applied.events.contains(&Event::TabChanged(tab));
        assert_eq!(told, expected == SessionState::Outdated);
        assert_eq!(desk.session(unconnected), None);

        // "Close both connections", and the next run opens another one.
        let end = desk.human(Command::EndSession { tab }).unwrap();
        assert_eq!(end.effects, [Effect::EndSession { tab }]);
        desk.session_is(tab, false);
        assert_eq!(desk.session(tab), None);
        desk.run_all(tab).unwrap();
        desk.session_is(tab, true);
        assert_eq!(desk.session(tab), Some(SessionState::Current));
    }
}

#[test]
fn a_connection_that_was_on_its_way_during_the_change_goes_to_the_old_server() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.human(elsewhere(PasswordChange::Keep)).unwrap();
    desk.session_is(tab, true);
    assert_eq!(desk.session(tab), Some(SessionState::Outdated));

    desk.finish(run, RunEnd::Succeeded(Extent::All), tally(1))
        .unwrap();
    desk.run_all(tab).unwrap();
    desk.session_is(tab, false);
    desk.session_is(tab, true);
    assert_eq!(desk.session(tab), Some(SessionState::Current));
}

/// Also if only the password has changed, which the next run could not know by itself.
#[test]
fn a_run_lets_go_of_an_outdated_connection_first() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let end = Effect::EndSession { tab };
    desk.session_is(tab, true);
    let applied = desk.run_all(tab).unwrap();
    assert!(!applied.effects.contains(&end), "its settings are gone");
    let run = desk.tab(tab).unwrap().run.unwrap();
    desk.finish(run, RunEnd::Succeeded(Extent::All), tally(1))
        .unwrap();

    desk.human(change(PasswordChange::New(Secret::new("new"))))
        .unwrap();
    assert_eq!(desk.session(tab), Some(SessionState::Outdated));
    let applied = desk.run_all(tab).unwrap();
    let [first, Effect::StartRun { .. }, ..] = &applied.effects[..] else {
        panic!("{:?}", applied.effects)
    };
    assert_eq!(*first, end);
}

// ---------------------------------------------------------------- the question for a password

#[test]
fn a_question_stands_until_the_server_has_taken_the_answer() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    assert_eq!(desk.password_question(ID), None);
    let question = desk.is_asked(Some(run));
    assert_eq!(desk.password_question(ID), Some(&question));

    let typed = PasswordAnswer::Use {
        password: Secret::new("pass"),
        keep: KeepPassword::ThisSession,
    };
    let applied = desk.answer(typed.clone()).unwrap();
    assert_eq!(applied.events, [Event::SourceChanged(ID)]);
    assert_eq!(applied.effects, [asks_runtime(typed.clone())]);
    assert!(desk.password_question(ID).unwrap().answered);
    assert_eq!(
        desk.now().password,
        PasswordState::NotGiven,
        "not taken yet"
    );
    let twice = desk.answer(typed.clone());
    assert_eq!(twice, Err(Rejection::TooLate), "Enter was pressed twice");

    // Refused, and the next one is right.
    desk.is_asked(Some(run));
    desk.answer(typed.clone()).unwrap();
    desk.learns(SourceChange::Question(None)).unwrap();
    let kept = PasswordState::OnlyThisSessionByChoice;
    desk.learns(SourceChange::Password(kept)).unwrap();
    assert_eq!(desk.password_question(ID), None);
    assert_eq!(desk.now().password, kept);
    assert_eq!(desk.answer(typed), Err(Rejection::TooLate));
}

#[test]
fn not_connecting_ends_the_question_at_once() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.is_asked(Some(run));
    let applied = desk.answer(PasswordAnswer::DoNotConnect).unwrap();
    assert_eq!(applied.events, [Event::SourceChanged(ID)]);
    assert_eq!(
        applied.effects,
        [asks_runtime(PasswordAnswer::DoNotConnect)]
    );
    assert_eq!(desk.password_question(ID), None);
    let end = RunEnd::Cancelled(CancelReason::NoPassword);
    desk.finish(run, end, tally(0)).unwrap();
    assert!(desk.run_all(tab).is_ok(), "and then it asks again");
}

#[test]
fn a_question_names_something_that_waits() {
    let mut desk = Desk::new();
    let question = |run| {
        SourceChange::Question(Some(PasswordQuestion {
            why: PasswordNeed::NotHandedOver,
            run,
            answered: false,
        }))
    };
    let unknown = desk.learns(question(Some(RunId::new(404))));
    assert_eq!(unknown, Err(Rejection::UnknownRun));
    desk.learns(question(None)).unwrap();
    assert!(desk.password_question(ID).is_some(), "the catalog waits");
    let again = desk.learns(question(None)).unwrap();
    assert_eq!(again.events, [], "no news");
}

/// Otherwise the password for the new host is typed into a question of the old one, and sent there.
#[test]
fn another_host_ends_the_question_for_the_old_one() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.is_asked(Some(run));
    let applied = desk.human(elsewhere(PasswordChange::Keep)).unwrap();
    assert_eq!(desk.password_question(ID), None);
    let saved = Effect::SaveSource(desk.now().into());
    assert_eq!(
        applied.effects,
        [
            saved,
            asks_runtime(PasswordAnswer::DoNotConnect),
            forget(false, Forget::OnceSaved)
        ]
    );
}

#[test]
fn a_password_that_comes_another_way_answers_the_question() {
    let secret = Secret::new("pass");
    let typed = Command::SetPassword {
        source: ID,
        password: secret.clone(),
    };
    for command in [typed, change(PasswordChange::New(secret.clone()))] {
        let (mut desk, tab) = Desk::with_tab("SELECT 1");
        let run = desk.started(tab);
        desk.is_asked(Some(run));
        let applied = desk.human(command).unwrap();
        assert!(desk.password_question(ID).unwrap().answered);
        assert_eq!(applied.events, [Event::SourceChanged(ID)]);
        let password = secret.clone();
        let save = Effect::SavePassword {
            source: ID,
            password,
            may_be_stored: false,
        };
        assert!(
            applied
                .effects
                .ends_with(&[save, asks_runtime(PasswordAnswer::AskKeychainAgain)])
        );
    }
}

#[test]
fn a_password_of_this_session_can_still_go_to_the_keychain() {
    let mut desk = Desk::new();
    let store = Command::StorePassword { source: ID };
    assert_eq!(desk.human(store.clone()), Err(Rejection::TooLate), "none");
    for state in [
        PasswordState::OnlyThisSession,
        PasswordState::OnlyThisSessionByChoice,
    ] {
        desk.learns(SourceChange::Password(state)).unwrap();
        let applied = desk.human(store.clone()).unwrap();
        assert_eq!(applied.effects, [Effect::StorePassword { source: ID }]);
        assert_eq!(desk.now().password, PasswordState::Saving);
        let again = desk.human(store.clone()).unwrap();
        assert_eq!(again.effects, [], "it is on its way");
    }
}

// ---------------------------------------------------------------- removing

/// Every piece of work comes before the one that removes what it needs.
#[test]
fn removing_cancels_closes_and_removes_in_this_order() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    let other = desk.open("SELECT 2");
    let paused = desk.paused(other);
    desk.is_asked(Some(run));
    let applied = desk.remove().unwrap();
    let reason = CancelReason::SourceChanged;
    assert_eq!(
        applied.effects,
        [
            asks_runtime(PasswordAnswer::DoNotConnect),
            Effect::CancelRun { run, reason },
            Effect::EndPause { run: paused },
            Effect::EndSession { tab },
            Effect::EndSession { tab: other },
            Effect::RemoveSource {
                source: ID,
                leave_password: false,
            },
        ]
    );
    assert_eq!(desk.removal(ID), Some(Removal::UnderWay));
    assert!(desk.source(ID).is_some(), "the keychain can still refuse");
    assert!(
        !desk.run(paused).unwrap().evicted,
        "its rows are still true"
    );
    let again = desk.remove().unwrap();
    assert_eq!((again.events, again.effects), (vec![], vec![]));
}

/// SRC-2: "Its tabs keep their text". They work again on another source.
#[test]
fn the_tabs_of_a_removed_source_stay() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    desk.remove().unwrap();
    let applied = desk.learns(SourceChange::Removed(Ok(()))).unwrap();
    assert_eq!(applied.events, [Event::SourceRemoved(ID)]);
    assert_eq!(applied.effects, []);
    assert!(desk.source(ID).is_none());
    assert_eq!(desk.removal(ID), None);
    assert_eq!(desk.text(tab), "SELECT 1");
    assert_eq!(desk.run_all(tab), Err(Rejection::UnknownSource));

    let add = crate::desk::add_source(None);
    desk.send_as(50, Actor::Human, add).unwrap();
    let source = SourceId::new(50);
    desk.human(Command::SetTabSource { tab, source }).unwrap();
    assert!(desk.run_all(tab).is_ok());
}

#[test]
fn while_a_source_goes_nothing_starts_on_it_and_nothing_saves_it() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    desk.remove().unwrap();
    let group = || GroupName::new("prod").unwrap();
    for command in [
        run_tab(tab, Revision::FIRST, RunTarget::All),
        crate::desk::open_tab(""),
        elsewhere(PasswordChange::Keep),
        Command::SetPassword {
            source: ID,
            password: Secret::new("x"),
        },
        Command::StorePassword { source: ID },
        Command::SetGroup {
            sources: vec![ID],
            group: Some(group()),
        },
    ] {
        assert_eq!(desk.human(command.clone()), Err(Rejection::TooLate));
    }
    // The keychain answers late. Saving that now would bring the source back.
    let state = PasswordState::OnlyThisSession;
    let applied = desk.learns(SourceChange::Password(state)).unwrap();
    assert_eq!(work(&applied), []);
    // From a save before the removal. It says nothing about that answer.
    desk.learns(SourceChange::Saved(true)).unwrap();

    let failed = StoreError::KeychainRefused;
    let applied = desk.learns(SourceChange::Removed(Err(failed))).unwrap();
    assert_eq!(desk.removal(ID), Some(Removal::Failed(failed)));
    assert_eq!(applied.events, [Event::SourceChanged(ID)]);
    let now = desk.now();
    assert_eq!(now.password, state);
    assert_eq!(applied.effects, [Effect::SaveSource(now.into())]);
    assert!(desk.run_all(tab).is_ok(), "the source is as good as before");

    desk.human(Command::RemoveSource {
        source: ID,
        leave_password: true,
    })
    .unwrap();
    desk.learns(SourceChange::Removed(Ok(()))).unwrap();
    let late = desk.learns(SourceChange::Saved(true));
    assert_eq!(late, Err(Rejection::UnknownSource));
}

#[test]
fn a_source_that_nobody_wanted_to_remove_stays() {
    let mut desk = Desk::new();
    let removed = desk.learns(SourceChange::Removed(Ok(())));
    assert_eq!(removed, Err(Rejection::TooLate));
}

#[test]
fn a_source_that_cannot_be_read_can_be_removed_and_nothing_else() {
    let id = SourceId::new(4);
    let unreadable = UnreadableSource {
        id,
        name: "reports-archive".into(),
        environment: None,
        group: None,
        why: Unreadable::Config,
    };
    let mut desk = Desk::with(StoredSources {
        readable: vec![source(1)],
        unreadable: vec![unreadable],
    });
    let password = Secret::new("x");
    let set = Command::SetPassword {
        source: id,
        password,
    };
    assert_eq!(desk.human(set), Err(Rejection::UnknownSource));
    let remove = Command::RemoveSource {
        source: id,
        leave_password: false,
    };
    desk.human(remove).unwrap();
    assert_eq!(desk.removal(id), Some(Removal::UnderWay));
    let change = SourceChange::Removed(Ok(()));
    let applied = desk
        .system(Command::SourceChanged { source: id, change })
        .unwrap();
    assert_eq!(applied.events, [Event::SourceRemoved(id)]);
    assert!(desk.unreadable_sources().is_empty());
}

#[test]
fn news_of_a_catalog_is_passed_on() {
    let mut desk = Desk::new();
    let applied = desk.system(Command::CatalogChanged { source: ID });
    assert_eq!(applied.unwrap().events, [Event::CatalogChanged(ID)]);
    let source = SourceId::new(404);
    let unknown = desk.system(Command::CatalogChanged { source });
    assert_eq!(unknown, Err(Rejection::UnknownSource));
}
