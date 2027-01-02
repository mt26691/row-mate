//! What agents may do: nobody but the human opens anything, and whatever is not known is closed.

use std::sync::Arc;
use std::time::Duration;

use tandem_core::*;

use crate::desk::{
    CLIENT, Desk, add_source, agent, agents, client, column, config, last_search, open_tab,
    set_mode, source, work,
};

const ONE: SourceId = SourceId::new(1);

fn with_policy(source: Source, policy: SourcePolicy) -> Desk {
    Desk::with(Stored {
        agents: Ok(StoredAgents {
            policies: [(source.id, policy.into())].into(),
            ..agents(AgentMode::Off)
        }),
        ..vec![source].into()
    })
}

fn in_mode(mode: AgentMode) -> SourcePolicy {
    SourcePolicy {
        mode,
        ..SourcePolicy::at_first()
    }
}

fn production() -> Source {
    Source {
        environment: Environment::Production,
        ..source(1)
    }
}

fn change(environment: Environment, config: SourceConfig) -> Command {
    Command::ChangeSource {
        source: ONE,
        name: "test".into(),
        environment,
        config,
        password: PasswordChange::Keep,
    }
}

fn postgres(edit: impl FnOnce(&mut PostgresConfig)) -> SourceConfig {
    let SourceConfig::Postgres(mut config) = config();
    edit(&mut config);
    SourceConfig::Postgres(config)
}

fn saved(applied: &Applied) -> &Arc<StoredAgents> {
    let saves = applied.effects.iter().filter_map(|effect| match effect {
        Effect::SaveAgents(agents) => Some(agents),
        _ => None,
    });
    let saves: Vec<_> = saves.collect();
    assert_eq!(saves.len(), 1, "{applied:?}");
    saves[0]
}

fn saves_agents(applied: &Applied) -> bool {
    let mut effects = applied.effects.iter();
    effects.any(|effect| matches!(effect, Effect::SaveAgents(_)))
}

// ------------------------------------------------------------ modes

#[test]
fn every_source_starts_at_off_also_one_that_was_stored_before_there_were_agents() {
    let mut desk = Desk::with(vec![source(1)]);
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    let added = desk.human(add_source(None)).unwrap();
    let Reply::SourceAdded(new) = added.reply else {
        panic!("{added:?}")
    };
    assert_eq!(desk.agent_mode(new), AgentMode::Off);
    assert_eq!(*desk.policy(new), SourcePolicy::at_first());
    assert_eq!(desk.agent_mode(SourceId::new(404)), AgentMode::Off);
}

#[test]
fn a_new_source_does_not_get_the_policy_of_an_old_one() {
    let desk = with_policy(source(5), in_mode(AgentMode::Draft));
    assert_eq!(desk.agent_mode(SourceId::new(5)), AgentMode::Draft);

    let mut desk = Desk::with(Stored {
        agents: Ok(StoredAgents {
            policies: [(SourceId::new(5), in_mode(AgentMode::Draft).into())].into(),
            ..StoredAgents::default()
        }),
        ..Stored::default()
    });
    desk.send_as(5, Actor::Human, add_source(None)).unwrap();
    assert_eq!(desk.agent_mode(SourceId::new(5)), AgentMode::Off);
}

#[test]
fn a_mode_that_is_not_built_can_neither_be_chosen_nor_come_from_the_disk() {
    for mode in [AgentMode::Read, AgentMode::WriteWithApproval] {
        let mut desk = Desk::with_agent();
        assert_eq!(desk.set_mode(1, mode), Err(Rejection::NotOffered));
        assert_eq!(desk.agent_mode(ONE), AgentMode::Draft);

        let mut desk = with_policy(source(1), in_mode(mode));
        assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
        // And turning it off is not "already off", or a later version would open it.
        let off = desk.set_mode(1, AgentMode::Off).unwrap();
        assert_eq!(saved(&off).policies[&ONE].mode, AgentMode::Off);
    }
}

#[test]
fn production_gets_a_mode_only_after_the_human_was_asked() {
    let mut desk = Desk::with(vec![production()]);
    let asked = desk.set_mode(1, AgentMode::Draft);
    assert_eq!(asked, Err(Rejection::AsksFirst));
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);

    desk.human(set_mode(1, AgentMode::Draft, true)).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Draft);
    // Once is enough for the same mode, and nobody is asked on the way back.
    desk.set_mode(1, AgentMode::Draft).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Draft);
    desk.set_mode(1, AgentMode::Off).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    let asked = desk.set_mode(1, AgentMode::Draft);
    assert_eq!(asked, Err(Rejection::AsksFirst));
}

#[test]
fn a_source_that_becomes_production_is_off_again() {
    let mut desk = Desk::with_agent();
    let applied = desk
        .human(change(Environment::Production, config()))
        .unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    assert_eq!(saved(&applied).policies[&ONE].mode, AgentMode::Off);

    desk.human(change(Environment::Staging, config())).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
}

/// The human was asked about production then. That it was production once says nothing about the next time.
#[test]
fn the_word_for_production_ends_with_production() {
    let mut desk = Desk::with(vec![production()]);
    desk.human(set_mode(1, AgentMode::Draft, true)).unwrap();
    desk.human(change(Environment::Local, config())).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Draft);
    assert!(!desk.policy(ONE).for_production);
    desk.human(change(Environment::Production, config()))
        .unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);

    // Where it means nothing, it is not kept for a day on which it would.
    let mut desk = Desk::new();
    desk.human(set_mode(1, AgentMode::Draft, true)).unwrap();
    assert!(!desk.policy(ONE).for_production);
}

/// The source is saved before its policy, and the app can end between the two.
#[test]
fn production_without_the_word_is_off_whatever_the_disk_says() {
    let desk = with_policy(production(), in_mode(AgentMode::Draft));
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    assert!(desk.snapshot().sources().is_empty());
}

#[test]
fn another_database_is_off_and_keeps_only_what_masks() {
    let (hidden, open) = (column(1, 1, "note"), column(1, 2, "email"));
    let elsewhere: [fn(&mut PostgresConfig); 3] = [
        |config| config.host = "db.example.com".into(),
        |config| config.port = 5433,
        |config| config.database = "other".into(),
    ];
    for edit in elsewhere {
        let mut desk = Desk::with_agent();
        let columns = vec![
            (hidden.clone(), MaskWish::Mask),
            (open.clone(), MaskWish::Show),
        ];
        desk.human(Command::SetMasks {
            source: ONE,
            columns,
            seen: vec![],
        })
        .unwrap();
        assert!(desk.policy(ONE).masks.is_shown(&open));

        desk.human(change(Environment::Local, postgres(edit)))
            .unwrap();
        assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
        let masks = desk.policy(ONE).masks.clone();
        assert!(masks.reason(&hidden).is_some());
        assert!(masks.reason(&open).is_some(), "it would show another one");
        assert_eq!(desk.masked_columns(ONE), None);
    }
}

#[test]
fn another_role_sees_other_columns_so_they_are_looked_for_again() {
    let mut desk = Desk::with_agent();
    let other = postgres(|config| config.role = "reader".into());
    let applied = desk.human(change(Environment::Local, other)).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Draft);
    assert_eq!(desk.masked_columns(ONE).unwrap().known(), None);
    last_search(&applied);
}

#[test]
fn a_source_that_is_being_removed_is_off_and_its_policy_goes_with_it() {
    let mut desk = Desk::with_agent();
    let remove = Command::RemoveSource {
        source: ONE,
        leave_password: false,
    };
    let removed = |result| Command::SourceChanged {
        source: ONE,
        change: SourceChange::Removed(result),
    };
    desk.human(remove.clone()).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    let opened = desk.send(agent(), open_tab(""));
    assert_eq!(opened, Err(Rejection::UnknownSource));
    // It stays, and then so does what the human had allowed.
    desk.system(removed(Err(StoreError::DiskFull))).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Draft);

    desk.human(remove).unwrap();
    let gone = desk.system(removed(Ok(()))).unwrap();
    assert!(saved(&gone).policies.is_empty());
}

// ------------------------------------------------------------ what an agent may send

#[test]
fn a_source_that_is_off_answers_like_one_that_never_was() {
    let mut desk = Desk::with_agent();
    desk.send(agent(), open_tab("SELECT 1")).unwrap();
    desk.set_mode(1, AgentMode::Off).unwrap();
    let off = desk.send(agent(), open_tab("SELECT 1"));
    let never = Command::OpenTab {
        source: SourceId::new(404),
        title: None,
        text: "SELECT 1".into(),
    };
    assert_eq!(off, desk.send(agent(), never));
    assert_eq!(off, Err(Rejection::UnknownSource));
}

#[test]
fn a_paused_agent_hears_only_that_until_the_human_resumes() {
    let mut desk = Desk::with_agent();
    let paused = desk.human(Command::PauseAgents { pause: true }).unwrap();
    assert_eq!(paused.events, [Event::AgentsChanged]);
    assert_eq!(desk.agents_state(), AgentsState::Paused);
    for source in [1, 404] {
        let open = Command::OpenTab {
            source: SourceId::new(source),
            title: None,
            text: "".into(),
        };
        let refused = Err(Rejection::Refused(Reason::Paused));
        assert_eq!(desk.send(agent(), open), refused);
    }
    // Also after the next start.
    let stored = StoredAgents::clone(saved(&paused));
    let restarted = Desk::with(Stored {
        agents: Ok(stored),
        ..vec![source(1)].into()
    });
    assert_eq!(restarted.agents_state(), AgentsState::Paused);

    let again = desk.human(Command::PauseAgents { pause: true }).unwrap();
    assert_eq!((again.events, again.effects), (vec![], vec![]));
    desk.human(Command::PauseAgents { pause: false }).unwrap();
    desk.send(agent(), open_tab("")).unwrap();
}

#[test]
fn a_revoked_agent_is_a_stranger_at_once_and_its_token_leaves_the_disk() {
    let mut desk = Desk::with_agent();
    desk.system(Command::ClientSeen(Caller::Client(CLIENT)))
        .unwrap();
    let revoked = desk
        .human(Command::ClientRevoked { client: CLIENT })
        .unwrap();
    assert!(saved(&revoked).clients.is_empty());
    let refused = Err(Rejection::Refused(Reason::UnknownClient));
    assert_eq!(desk.send(agent(), open_tab("")), refused);
    assert_eq!(desk.last_call(CLIENT), None);
    // A call that was on its way.
    let seen = desk.system(Command::ClientSeen(Caller::Client(CLIENT)));
    assert_eq!(seen, Err(Rejection::UnknownClient));
    let token = client().token;
    assert_eq!(desk.snapshot().client_with(&token), None);
}

// ------------------------------------------------------------ clients

fn add_client(token: u8) -> Command {
    Command::AddClient {
        name: "Claude Code".into(),
        token: TokenHash::new([token; 32]),
    }
}

#[test]
fn an_agent_is_added_and_recognised_by_its_token() {
    let mut desk = Desk::new();
    let added = desk.human(add_client(1)).unwrap();
    let Reply::ClientAdded(id) = added.reply else {
        panic!("{added:?}")
    };
    assert_eq!(saved(&added).clients[&id], *desk.client(id).unwrap());
    let snapshot = desk.snapshot();
    assert_eq!(
        snapshot.client_with(&TokenHash::new([1; 32])),
        Some(id),
        "it is a stranger"
    );
    assert_eq!(snapshot.client_with(&TokenHash::new([2; 32])), None);
    // Otherwise nobody could tell which of the two has called, or revoke one of them.
    assert_eq!(desk.human(add_client(1)), Err(Rejection::IdTaken));
}

#[test]
fn with_a_new_token_the_old_one_is_worth_nothing_and_the_first_call_is_awaited_again() {
    let mut desk = Desk::with_agent();
    let has_called = |desk: &Desk| desk.has_called(desk.client(CLIENT).unwrap());
    assert!(!has_called(&desk));
    desk.system(Command::ClientSeen(Caller::Client(CLIENT)))
        .unwrap();
    assert!(has_called(&desk));
    let called = desk.now;

    desk.wait(Duration::from_secs(1));
    let token = TokenHash::new([8; 32]);
    desk.human(Command::ChangeClient {
        client: CLIENT,
        name: "an agent".into(),
        token: Some(token),
    })
    .unwrap();
    assert!(!has_called(&desk));
    assert_eq!(desk.last_call(CLIENT), Some(called));
    let snapshot = desk.snapshot();
    assert_eq!(snapshot.client_with(&client().token), None);
    assert_eq!(snapshot.client_with(&token), Some(CLIENT));
}

#[test]
fn another_name_changes_nothing_else() {
    let mut desk = Desk::with_agent();
    let renamed = desk
        .human(Command::ChangeClient {
            client: CLIENT,
            name: "the one at home".into(),
            token: None,
        })
        .unwrap();
    assert!(saves_agents(&renamed));
    let expected = Client {
        name: "the one at home".into(),
        ..client()
    };
    assert_eq!(**desk.client(CLIENT).unwrap(), expected);
}

/// A call can come every few milliseconds. The audit log has it already.
#[test]
fn a_call_writes_nothing() {
    let mut desk = Desk::with_agent();
    let seen = desk
        .system(Command::ClientSeen(Caller::Client(CLIENT)))
        .unwrap();
    assert_eq!(seen.events, [Event::AgentsChanged]);
    assert_eq!(seen.effects, []);
}

#[test]
fn wrong_tokens_are_counted_until_there_is_a_minute_without_one() {
    let mut desk = Desk::new();
    let wrong = |desk: &mut Desk, times| {
        desk.system(Command::ClientSeen(Caller::Stranger { times }))
            .unwrap();
        desk.strangers().unwrap()
    };
    let since = desk.now;
    wrong(&mut desk, 1);
    desk.wait(Duration::from_secs(40));
    wrong(&mut desk, 9);
    desk.wait(Duration::from_secs(40));
    let many = wrong(&mut desk, 1);
    assert_eq!((many.since, many.last, many.times), (since, desk.now, 11));
    desk.wait(Duration::from_secs(60));
    let one = wrong(&mut desk, 1);
    assert_eq!((one.since, one.times), (desk.now, 1));
}

// ------------------------------------------------------------ when the disk fails

/// Whoever saved now would write over what nobody has read, such as a mask.
#[test]
fn what_could_not_be_read_stops_agents_and_is_never_saved_over() {
    let error = StoreError::DiskFull;
    let mut desk = Desk::with(Stored {
        agents: Err(error),
        ..vec![source(1)].into()
    });
    assert_eq!(desk.agents_state(), AgentsState::Stopped(error));
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    let refused = Err(Rejection::Refused(Reason::Stopped));
    assert_eq!(desk.send(agent(), open_tab("")), refused);

    let masks = Command::SetMasks {
        source: ONE,
        columns: vec![(column(1, 1, "note"), MaskWish::Mask)],
        seen: vec![],
    };
    for command in [
        add_client(1),
        Command::ClientRevoked { client: CLIENT },
        Command::PauseAgents { pause: true },
        set_mode(1, AgentMode::Draft, true),
        masks,
    ] {
        assert_eq!(desk.human(command), Err(Rejection::AgentsNotKnown));
    }
    // The human goes on with everything else.
    let tab = desk.open("SELECT 1");
    desk.run_all(tab).unwrap();
    for command in [
        change(Environment::Production, config()),
        Command::AgentStorageChanged(StorageState::Works),
        Command::RemoveSource {
            source: ONE,
            leave_password: false,
        },
        Command::SourceChanged {
            source: ONE,
            change: SourceChange::Removed(Ok(())),
        },
    ] {
        let is_human = matches!(
            command,
            Command::ChangeSource { .. } | Command::RemoveSource { .. }
        );
        let actor = if is_human {
            Actor::Human
        } else {
            Actor::System
        };
        let applied = desk.send(actor, command).unwrap();
        assert!(!saves_agents(&applied), "{applied:?}");
    }
    assert_eq!(desk.agents_state(), AgentsState::Stopped(error));
}

#[test]
fn agents_stop_while_nothing_can_be_recorded() {
    let mut desk = Desk::with_agent();
    let error = StoreError::DiskFull;
    let storage = |state| Command::AgentStorageChanged(state);
    let failed = desk.system(storage(StorageState::NotSaved(error))).unwrap();
    assert_eq!(failed.events, [Event::AgentsChanged]);
    assert_eq!(desk.agents_state(), AgentsState::Stopped(error));
    let refused = Err(Rejection::Refused(Reason::Stopped));
    assert_eq!(desk.send(agent(), open_tab("")), refused);
    // That is no reason to let go of what the human has decided, and they can still close things.
    assert_eq!(desk.agent_mode(ONE), AgentMode::Draft);
    desk.human(Command::PauseAgents { pause: true }).unwrap();

    desk.system(storage(StorageState::Works)).unwrap();
    assert_eq!(desk.agents_state(), AgentsState::Paused);
}

#[test]
fn a_change_is_saved_once_and_before_the_tabs() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("");
    let hidden = desk
        .human(Command::SetSharing {
            source: ONE,
            shares_work: false,
        })
        .unwrap();
    let [Effect::SaveAgents(stored)] = &hidden.effects[..] else {
        panic!("{hidden:?}")
    };
    assert!(!stored.policies[&ONE].shares_work);
    let again = desk.human(Command::SetSharing {
        source: ONE,
        shares_work: false,
    });
    assert_eq!(again.unwrap().effects, []);
    let closed = desk.human(Command::CloseTab { tab }).unwrap();
    assert!(!saves_agents(&closed), "{:?}", work(&closed));
}
