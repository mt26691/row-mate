//! What agents may do: nobody but the human opens anything, and whatever is not known is closed.

use std::sync::Arc;
use std::time::Duration;

use tandem_core::*;

use crate::desk::{
    CLIENT, Desk, add_source, agent, agents, client, column, config, last_search, open_tab, seen,
    set_mode, source, work,
};

const ONE: SourceId = SourceId::new(1);

fn with_policy(source: Source, policy: SourcePolicy) -> Desk {
    Desk::with(Stored {
        agents: Ok(StoredAgents {
            policies: [(source.id, for_it(&source, policy).into())].into(),
            ..agents(AgentMode::Off)
        }),
        ..vec![source].into()
    })
}

fn for_it(source: &Source, policy: SourcePolicy) -> SourcePolicy {
    SourcePolicy {
        given_for: Some(GivenFor::of(source)),
        ..policy
    }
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
    let SourceConfig::Postgres(mut config) = config() else {
        panic!("not PostgreSQL")
    };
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
            policies: [(
                SourceId::new(5),
                for_it(&source(5), in_mode(AgentMode::Draft)).into(),
            )]
            .into(),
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
    assert!(!desk.policy(ONE).for_production);
    desk.set_mode(1, AgentMode::Draft).unwrap();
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
fn another_database_or_label_is_off_and_keeps_only_what_masks() {
    let (hidden, open) = (column(1, 1, "note"), column(1, 2, "email"));
    let changes = [
        change(
            Environment::Local,
            postgres(|config| config.host = "db.example.com".into()),
        ),
        change(Environment::Local, postgres(|config| config.port = 5433)),
        change(
            Environment::Local,
            postgres(|config| config.database = "other".into()),
        ),
        change(Environment::Development, config()),
        change(Environment::Production, config()),
    ];
    for change in changes {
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

        desk.human(change).unwrap();
        assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
        let masks = desk.policy(ONE).masks.clone();
        assert!(masks.reason(&hidden).is_some());
        assert!(masks.reason(&open).is_some(), "it would show another one");
        assert_eq!(desk.masked_columns(ONE), None);
    }
}

/// The first list makes no table new, because the human is asked about all of them. A table of the other database would be
/// taken for one that they have seen.
#[test]
fn the_tables_of_one_database_are_not_known_in_another() {
    let mut desk = Desk::with_agent();
    let search = desk.human(Command::FindMasked { source: ONE }).unwrap();
    desk.found(ONE, last_search(&search), vec![], &[1, 2])
        .unwrap();
    assert!(desk.policy(ONE).tables.is_some());
    let elsewhere = postgres(|config| config.host = "db.example.com".into());
    desk.human(change(Environment::Local, elsewhere)).unwrap();
    assert_eq!(desk.policy(ONE).tables, None);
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
    // Somebody wants to know the masked columns meanwhile.
    let search = Command::FindMasked { source: ONE };
    assert_eq!(desk.system(search), Err(Rejection::TooLate));
    // If it stays, the human lets agents in again or does not.
    let stays = desk.system(removed(Err(StoreError::DiskFull))).unwrap();
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    let is_search = |effect: &Effect| matches!(effect, Effect::FindMasked { .. });
    assert!(!stays.effects.iter().any(is_search), "nobody waits for it");
    desk.set_mode(1, AgentMode::Draft).unwrap();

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

/// Whether there is something to pause is nothing that it may hear.
#[test]
fn a_stranger_hears_that_it_is_one_and_not_that_agents_are_paused() {
    let mut desk = Desk::with_agent();
    desk.human(Command::PauseAgents { pause: true }).unwrap();
    let stranger = Actor::Agent {
        client: ClientId::new(404),
        label: "a stranger".into(),
    };
    let refused = Err(Rejection::Refused(Reason::UnknownClient));
    assert_eq!(desk.send(stranger, open_tab("")), refused);
    assert!(desk.snapshot().client(ClientId::new(404)).is_none());
}

#[test]
fn a_revoked_agent_is_a_stranger_at_once_and_its_token_leaves_the_disk() {
    let mut desk = Desk::with_agent();
    desk.system(seen(desk.now)).unwrap();
    let revoked = desk
        .human(Command::ClientRevoked { client: CLIENT })
        .unwrap();
    assert!(saved(&revoked).clients.is_empty());
    let refused = Err(Rejection::Refused(Reason::UnknownClient));
    assert_eq!(desk.send(agent(), open_tab("")), refused);
    assert_eq!(desk.last_call(CLIENT), None);
    // A call that was on its way.
    let late = desk.system(seen(desk.now));
    assert_eq!(late, Err(Rejection::UnknownClient));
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
fn a_token_is_another_one_wherever_it_differs() {
    let mut desk = Desk::with_agent();
    for at in 0..32 {
        let mut bytes = [7; 32];
        bytes[at] = 8;
        let token = TokenHash::new(bytes);
        assert_eq!(desk.snapshot().client_with(&token), None, "byte {at}");
        let added = desk.human(Command::AddClient {
            name: "another".into(),
            token,
        });
        let Reply::ClientAdded(id) = added.unwrap().reply else {
            panic!("it was not added")
        };
        assert_eq!(desk.snapshot().client_with(&token), Some(id));
    }
}

/// A call is reported later than it came. Until then the human can have made a new token, and would be told that the agent
/// has it.
#[test]
fn a_call_with_the_old_token_says_nothing_about_the_new_one() {
    let mut desk = Desk::with_agent();
    let on_its_way = seen(desk.now);
    desk.wait(Duration::from_secs(1));
    let token = TokenHash::new([8; 32]);
    desk.human(Command::ChangeClient {
        client: CLIENT,
        name: "an agent".into(),
        token: Some(token),
    })
    .unwrap();
    desk.wait(Duration::from_secs(1));
    desk.system(on_its_way).unwrap();
    assert!(!desk.has_called(CLIENT));
    assert!(desk.last_call(CLIENT).is_some());

    let at = desk.now;
    let call = |id, at| Command::ClientSeen(Caller::Client { id, token, at });
    desk.system(call(CLIENT, at)).unwrap();
    assert!(desk.has_called(CLIENT));
    assert_eq!(desk.last_call(CLIENT), Some(at));
    // One that was reported after a later one.
    desk.system(seen(Timestamp::from_micros(1))).unwrap();
    assert_eq!(desk.last_call(CLIENT), Some(at));
    assert!(desk.has_called(CLIENT));
}

/// What the audit log says about the last one is enough for that.
#[test]
fn after_a_start_a_call_counts_if_it_came_after_the_token() {
    let since = Timestamp::from_micros(1_000);
    for (last, has_called) in [(999, false), (1_000, true), (2_000, true)] {
        let mut stored = agents(AgentMode::Draft);
        let token_since = since;
        let client = Client {
            token_since,
            ..client()
        };
        stored.clients.insert(CLIENT, client.into());
        let desk = Desk::with(Stored {
            agents: Ok(stored),
            last_calls: [(CLIENT, Timestamp::from_micros(last))].into(),
            ..vec![source(1)].into()
        });
        assert_eq!(desk.has_called(CLIENT), has_called, "{last}");
    }
}

#[test]
fn with_a_new_token_the_old_one_is_worth_nothing_and_the_first_call_is_awaited_again() {
    let mut desk = Desk::with_agent();
    assert!(!desk.has_called(CLIENT));
    desk.system(seen(desk.now)).unwrap();
    assert!(desk.has_called(CLIENT));
    let called = desk.now;

    desk.wait(Duration::from_secs(1));
    let token = TokenHash::new([8; 32]);
    desk.human(Command::ChangeClient {
        client: CLIENT,
        name: "an agent".into(),
        token: Some(token),
    })
    .unwrap();
    assert!(!desk.has_called(CLIENT));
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
    let called = desk.system(seen(desk.now)).unwrap();
    assert_eq!(called.events, [Event::AgentsChanged]);
    assert_eq!(called.effects, []);
}

#[test]
fn wrong_tokens_are_counted_until_there_is_a_minute_without_one() {
    let mut desk = Desk::new();
    let wrong = |desk: &mut Desk, times| {
        let at = desk.now;
        desk.system(Command::ClientSeen(Caller::Strangers { times, at }))
            .unwrap();
        desk.strangers().unwrap().clone()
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

#[test]
fn how_many_wrong_tokens_came_in_the_last_minute_can_be_asked_at_any_time() {
    let mut desk = Desk::new();
    let start = desk.now;
    for _ in 0..20 {
        let at = desk.now;
        desk.system(Command::ClientSeen(Caller::Strangers { times: 1, at }))
            .unwrap();
        desk.wait(Duration::from_secs(10));
    }
    let strangers = desk.strangers().unwrap();
    assert_eq!(strangers.times, 20);
    let after = |seconds| start + Duration::from_secs(seconds);
    for (now, times) in [(190, 6), (199, 6), (200, 5), (249, 1), (250, 0)] {
        let asked = strangers.in_the_minute_before(after(now));
        assert_eq!(asked, times, "after {now} s");
    }
    // Two in one second are kept together, or a program that guesses would fill the memory.
    let mut desk = Desk::new();
    for _ in 0..1_000 {
        desk.now = desk.now + Duration::from_millis(1);
        let at = desk.now;
        desk.system(Command::ClientSeen(Caller::Strangers { times: 7, at }))
            .unwrap();
    }
    let strangers = desk.strangers().unwrap();
    assert_eq!(strangers.in_the_minute_before(desk.now), 7_000);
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

/// The human has closed something, and the next start would open it again. Nobody may find that out by themselves, also not
/// those who quit before the disk has answered.
#[test]
fn what_was_closed_and_not_saved_is_named_until_it_is() {
    let not_saved = || Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull));
    let close = |mask: bool| {
        let columns = vec![(column(1, 1, "note"), MaskWish::Mask)];
        let source = ONE;
        let with_token = Command::ChangeClient {
            client: CLIENT,
            name: "renamed".into(),
            token: Some(TokenHash::new([8; 32])),
        };
        let mut all = vec![
            (
                Command::ClientRevoked { client: CLIENT },
                ComesBack::Client("an agent".into()),
            ),
            (with_token, ComesBack::OldToken("renamed".into())),
            (Command::PauseAgents { pause: true }, ComesBack::AllOfThem),
            (
                set_mode(1, AgentMode::Off, false),
                ComesBack::Source(source),
            ),
            (
                Command::SetSharing {
                    source,
                    shares_work: false,
                },
                ComesBack::Source(source),
            ),
        ];
        let seen = vec![];
        let set = Command::SetMasks {
            source,
            columns,
            seen,
        };
        all.extend(mask.then_some((set, ComesBack::Source(source))));
        all
    };
    for (command, named) in close(true) {
        let mut desk = Desk::with_agent();
        let closed = desk.human(command).unwrap();
        let named = [named];
        assert_eq!(desk.comes_back(), named, "it is being saved");
        let is_stopped = matches!(desk.agents_state(), AgentsState::Stopped(_));
        assert!(!is_stopped, "nothing has failed yet");
        let failed = desk.system(not_saved()).unwrap();
        assert_eq!(failed.events, [Event::AgentsChanged]);
        assert_eq!(desk.comes_back(), named);

        let agents = saved(&closed).clone();
        let works = Command::AgentStorageChanged(StorageState::Works);
        let is_saved = desk.system(Command::AgentsSaved(agents)).unwrap();
        assert_eq!(is_saved.events, [Event::AgentsChanged]);
        assert_eq!(desk.comes_back(), []);
        desk.system(works).unwrap();
        assert_eq!(
            desk.agents_state() == AgentsState::Paused,
            desk.are_agents_paused()
        );
    }
    // While it cannot be saved already.
    for (command, named) in close(false) {
        let mut desk = Desk::with_agent();
        desk.system(not_saved()).unwrap();
        assert_eq!(desk.comes_back(), []);
        let closed = desk.human(command).unwrap();
        assert!(closed.events.contains(&Event::AgentsChanged));
        assert_eq!(desk.comes_back(), [named]);
    }
}

#[test]
fn of_all_that_comes_back_a_revoked_agent_is_named_first() {
    let mut desk = Desk::with_agent();
    let other = TokenHash::new([8; 32]);
    let Reply::ClientAdded(second) = desk.human(add_client(9)).unwrap().reply else {
        panic!("it was not added")
    };
    let failed = Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull));
    desk.system(failed).unwrap();
    desk.set_mode(1, AgentMode::Off).unwrap();
    desk.human(Command::PauseAgents { pause: true }).unwrap();
    desk.human(Command::ChangeClient {
        client: second,
        name: "Claude Code".into(),
        token: Some(other),
    })
    .unwrap();
    desk.human(Command::ClientRevoked { client: CLIENT })
        .unwrap();
    let expected = [
        ComesBack::Client("an agent".into()),
        ComesBack::OldToken("Claude Code".into()),
        ComesBack::AllOfThem,
        ComesBack::Source(ONE),
    ];
    assert_eq!(desk.comes_back(), expected);
}

/// The rule for names would mask it on the next start, if nobody had unmasked it.
#[test]
fn a_column_that_was_shown_and_is_masked_again_comes_back() {
    let mut desk = Desk::with_agent();
    let wish = |wish| Command::SetMasks {
        source: ONE,
        columns: vec![(column(1, 1, "email"), wish)],
        seen: vec![],
    };
    let shown = desk.human(wish(MaskWish::Show)).unwrap();
    desk.system(Command::AgentsSaved(saved(&shown).clone()))
        .unwrap();
    assert_eq!(desk.comes_back(), []);
    desk.human(wish(MaskWish::Mask)).unwrap();
    assert_eq!(desk.comes_back(), [ComesBack::Source(ONE)]);
}

/// Once it has another name, only what was saved about it can mask it.
#[test]
fn a_mask_that_outlived_its_name_comes_back_open_and_one_that_has_it_does_not() {
    let mut desk = Desk::with_agent();
    let masked = |name: &str, why| {
        let column = column(1, 1, name);
        vec![MaskedColumn {
            column,
            why: vec![why],
        }]
    };
    let by_name = masked("email", MaskReason::Name("email".into()));
    desk.columns_are_known(ONE, by_name);
    assert_eq!(desk.comes_back(), []);
    let had_name = MaskReason::HadName {
        name: "email".into(),
        until: None,
    };
    desk.columns_are_known(ONE, masked("contact", had_name));
    assert_eq!(desk.comes_back(), [ComesBack::Source(ONE)]);
}

/// What only opens something is lost with the app. That is work, and no danger.
#[test]
fn what_was_opened_and_not_saved_does_not_come_back() {
    let mut desk = Desk::with_agent();
    let failed = Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull));
    desk.system(failed).unwrap();
    desk.human(Command::SetMasks {
        source: ONE,
        columns: vec![(column(1, 1, "email"), MaskWish::Show)],
        seen: vec![],
    })
    .unwrap();
    desk.human(Command::ChangeClient {
        client: CLIENT,
        name: "renamed".into(),
        token: None,
    })
    .unwrap();
    assert_eq!(desk.comes_back(), []);
    let lost = [Forgotten::Name("renamed".into()), Forgotten::Source(ONE)];
    assert_eq!(desk.is_forgotten(), lost);
}

/// The next search finds out again that the column has another name.
#[test]
fn a_rule_that_follows_its_column_is_no_new_decision() {
    let mut desk = Desk::with_agent();
    let mask = desk.human(Command::SetMasks {
        source: ONE,
        columns: vec![(column(1, 1, "note"), MaskWish::Mask)],
        seen: vec![],
    });
    let agents = saved(&mask.unwrap()).clone();
    desk.system(Command::AgentsSaved(agents)).unwrap();
    let remark = column(1, 1, "remark");
    let found = MaskedColumn {
        why: desk.policy(ONE).masks.reason(&remark).into_iter().collect(),
        column: remark,
    };
    let applied = desk.columns_are_known(ONE, vec![found]);
    let policies = &saved(&applied).policies;
    assert_eq!(policies[&ONE].masks.columns().count(), 2, "by both names");
    assert_eq!(desk.is_forgotten(), []);
    assert_eq!(desk.comes_back(), []);
}

/// Of a save that failed, some of it can have reached the disk.
#[test]
fn an_agent_that_was_added_and_revoked_while_nothing_was_saved_for_sure_is_named() {
    let mut desk = Desk::new();
    let Reply::ClientAdded(client) = desk.human(add_client(1)).unwrap().reply else {
        panic!("it was not added")
    };
    let failed = Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull));
    desk.system(failed).unwrap();
    desk.human(Command::ClientRevoked { client }).unwrap();
    assert_eq!(desk.comes_back(), [ComesBack::Client("Claude Code".into())]);
}

/// Without this, agents would be stopped for good.
#[test]
fn what_cannot_be_read_can_be_started_over_by_the_human_with_everything_off() {
    let mut desk = Desk::with(Stored {
        agents: Err(StoreError::NotReadable),
        ..vec![source(1)].into()
    });
    let over = Command::StartAgentsOver;
    let applied = desk.human(over.clone()).unwrap();
    assert!(applied.events.contains(&Event::AgentsChanged));
    assert_eq!(**saved(&applied), StoredAgents::default());
    assert_eq!(desk.agents_state(), AgentsState::Allowed);
    assert_eq!(desk.clients().count(), 0);
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    assert_eq!(*desk.policy(ONE), SourcePolicy::at_first());
    desk.human(add_client(1)).unwrap();
    desk.set_mode(1, AgentMode::Draft).unwrap();
    // Twice would take away what the human has decided since.
    assert_eq!(desk.human(over), Err(Rejection::TooLate));
}

/// Nobody knows what was there, so it can be anything, and the next start may be able to read it.
#[test]
fn until_starting_over_is_saved_everything_from_before_can_come_back() {
    let mut desk = Desk::with(Stored {
        agents: Err(StoreError::NotReadable),
        ..vec![source(1)].into()
    });
    assert_eq!(desk.comes_back(), [], "nobody has closed anything");
    let over = desk.human(Command::StartAgentsOver).unwrap();
    assert_eq!(desk.comes_back(), [ComesBack::WhatWasThere]);

    let failed = Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull));
    desk.system(failed).unwrap();
    let Reply::ClientAdded(client) = desk.human(add_client(1)).unwrap().reply else {
        panic!("it was not added")
    };
    let revoked = desk.human(Command::ClientRevoked { client }).unwrap();
    let named = ComesBack::Client("Claude Code".into());
    assert_eq!(desk.comes_back(), [ComesBack::WhatWasThere, named.clone()]);

    desk.system(Command::AgentsSaved(saved(&over).clone()))
        .unwrap();
    assert_eq!(desk.comes_back(), [named]);
    desk.system(Command::AgentsSaved(saved(&revoked).clone()))
        .unwrap();
    assert_eq!(desk.comes_back(), []);
}

/// Its tabs and its calls still name it.
#[test]
fn nobody_gets_the_id_of_an_agent_that_was_revoked() {
    let mut desk = Desk::with_agent();
    desk.human(Command::ClientRevoked { client: CLIENT })
        .unwrap();
    let again = |desk: &mut Desk| desk.send_as(CLIENT.number(), Actor::Human, add_client(1));
    assert_eq!(again(&mut desk), Err(Rejection::IdTaken));

    // After a start, whatever still names it is enough.
    let (desk, tab) = Desk::with_tab("SELECT 1");
    let mut opened = Tab::clone(desk.tab(tab).unwrap());
    opened.opened_by = Some(CLIENT);
    let call = Timestamp::from_micros(0);
    let names_it = [
        Stored {
            last_calls: [(CLIENT, call)].into(),
            ..vec![source(1)].into()
        },
        Stored {
            workspace: StoredWorkspace {
                tabs: vec![opened.into()],
                ..StoredWorkspace::default()
            },
            ..vec![source(1)].into()
        },
    ];
    for stored in names_it {
        assert_eq!(again(&mut Desk::with(stored)), Err(Rejection::IdTaken));
    }
}

#[test]
fn the_policy_of_a_source_that_is_not_stored_waits_for_it() {
    let mut desk = Desk::with_agent();
    let Reply::SourceAdded(new) = desk.human(add_source(None)).unwrap().reply else {
        panic!("it was not added")
    };
    let on = set_mode(new.number(), AgentMode::Draft, false);
    let on = desk.human(on).unwrap();
    assert!(!saves_agents(&on), "{on:?}");
    assert_eq!(desk.agent_mode(new), AgentMode::Draft);
    // Something else is saved meanwhile, and the disk refuses the source.
    let paused = desk.human(Command::PauseAgents { pause: true }).unwrap();
    assert!(!saved(&paused).policies.contains_key(&new));
    let is_saved = |saved| Command::SourceChanged {
        source: new,
        change: SourceChange::Saved(saved),
    };
    let refused = desk.system(is_saved(false)).unwrap();
    assert!(!saves_agents(&refused));
    let stored = desk.system(is_saved(true)).unwrap();
    assert_eq!(saved(&stored).policies[&new].mode, AgentMode::Draft);
    // The policy of one that was there stays on the disk, whatever becomes of a change of it.
    let one = |saved| Command::SourceChanged {
        source: ONE,
        change: SourceChange::Saved(saved),
    };
    desk.system(one(false)).unwrap();
    let again = desk.human(Command::PauseAgents { pause: false }).unwrap();
    assert!(saved(&again).policies.contains_key(&ONE));
}

/// What the start has taken back would be there again at the next one.
#[test]
fn what_a_start_has_closed_is_saved_with_the_first_change() {
    let mut desk = started_with(production(), &agents(AgentMode::Draft));
    assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
    let tab = desk.human(open_tab("")).unwrap();
    assert_eq!(saved(&tab).policies[&ONE].mode, AgentMode::Off);
    let again = desk.human(open_tab("")).unwrap();
    assert!(!saves_agents(&again));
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

// ------------------------------------------------------------ when the app ends between two saves

/// The source and its policy are saved one after the other, in any order. This is the start after only one of them has
/// reached the disk.
fn started_with(source: Source, agents: &StoredAgents) -> Desk {
    Desk::with(Stored {
        agents: Ok(agents.clone()),
        ..vec![source].into()
    })
}

#[test]
fn what_was_allowed_for_one_database_does_not_hold_for_another_after_a_crash() {
    let (hidden, open) = (column(1, 1, "note"), column(1, 2, "email"));
    let mut desk = Desk::with_agent();
    let before = Source::clone(desk.source(ONE).unwrap());
    let allowed = desk
        .human(Command::SetMasks {
            source: ONE,
            columns: vec![
                (hidden.clone(), MaskWish::Mask),
                (open.clone(), MaskWish::Show),
            ],
            seen: vec![],
        })
        .unwrap();
    let allowed = saved(&allowed).clone();
    let elsewhere = postgres(|config| config.host = "db.example.com".into());
    let moved = desk.human(change(Environment::Local, elsewhere)).unwrap();
    let after = Source::clone(desk.source(ONE).unwrap());

    let both = started_with(before.clone(), &allowed);
    assert_eq!(both.agent_mode(ONE), AgentMode::Draft);
    assert!(both.policy(ONE).masks.is_shown(&open));
    for (source, agents) in [(after, &allowed), (before, saved(&moved))] {
        let desk = started_with(source, agents);
        assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
        assert_eq!(desk.policy(ONE).mode, AgentMode::Off);
        assert_eq!(desk.policy(ONE).tables, None);
        let masks = desk.policy(ONE).masks.clone();
        assert!(masks.reason(&hidden).is_some(), "it only hides more");
        assert!(masks.reason(&open).is_some(), "it is another column");
    }
}

/// The human was asked about production, or was not. Another label later must not bring back what was allowed before.
#[test]
fn what_was_allowed_under_another_label_does_not_come_back_after_a_crash() {
    let mut desk = Desk::with_agent();
    let local = desk
        .human(Command::SetSharing {
            source: ONE,
            shares_work: false,
        })
        .unwrap();
    let local = saved(&local).clone();
    desk.human(change(Environment::Production, config()))
        .unwrap();
    desk.human(set_mode(1, AgentMode::Draft, true)).unwrap();
    let asked = desk
        .human(Command::SetSharing {
            source: ONE,
            shares_work: true,
        })
        .unwrap();
    let asked = saved(&asked).clone();
    assert!(asked.policies[&ONE].for_production);

    for (now, agents, next) in [
        (production(), &local, Environment::Local),
        (source(1), &asked, Environment::Production),
    ] {
        let mut desk = started_with(now, agents);
        assert_eq!(desk.agent_mode(ONE), AgentMode::Off);
        assert!(!desk.policy(ONE).for_production);
        desk.human(change(next, config())).unwrap();
        assert_eq!(desk.agent_mode(ONE), AgentMode::Off, "{next:?}");
    }
}

/// The same for what opens something or only names it. Nobody is in danger, and still the human would have to do it again.
#[test]
fn what_else_was_decided_and_not_saved_is_named_until_it_is() {
    let add = Command::AddClient {
        name: "another".into(),
        token: TokenHash::new([9; 32]),
    };
    let rename = Command::ChangeClient {
        client: CLIENT,
        name: "renamed".into(),
        token: None,
    };
    let pause = |pause| Command::PauseAgents { pause };
    let mode = |mode| set_mode(1, mode, false);
    for (before, command, named) in [
        (None, add, Forgotten::Client("another".into())),
        (None, rename, Forgotten::Name("renamed".into())),
        (Some(pause(true)), pause(false), Forgotten::Resume),
        (
            Some(mode(AgentMode::Off)),
            mode(AgentMode::Draft),
            Forgotten::Source(ONE),
        ),
    ] {
        let mut desk = Desk::with_agent();
        if let Some(before) = before {
            let before = desk.human(before).unwrap();
            let before = saved(&before).clone();
            desk.system(Command::AgentsSaved(before)).unwrap();
        }
        assert_eq!(desk.is_forgotten(), []);
        let decided = desk.human(command).unwrap();
        assert!(decided.events.contains(&Event::AgentsChanged));
        let named = [named];
        assert_eq!(desk.is_forgotten(), named);
        assert_eq!(desk.comes_back(), []);

        let failed = Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull));
        desk.system(failed).unwrap();
        assert_eq!(desk.is_forgotten(), named);

        let agents = saved(&decided).clone();
        let is_saved = desk.system(Command::AgentsSaved(agents)).unwrap();
        assert!(is_saved.events.contains(&Event::AgentsChanged));
        assert_eq!(desk.is_forgotten(), []);
    }
}

/// One line for a source, and the one that says more.
#[test]
fn a_source_that_agents_see_less_of_is_not_named_twice() {
    let mut desk = Desk::with_agent();
    desk.human(set_mode(1, AgentMode::Off, false)).unwrap();
    assert_eq!(desk.comes_back(), [ComesBack::Source(ONE)]);
    assert_eq!(desk.is_forgotten(), []);
}

/// Until it is gone it can come back, for as long as the keychain asks the human and after a crash.
#[test]
fn a_source_that_is_being_removed_is_stored_as_off_before_it_is_gone() {
    for for_production in [false, true] {
        let environment = match for_production {
            true => Environment::Production,
            false => Environment::Local,
        };
        let source = Source {
            environment,
            ..source(1)
        };
        let mut desk = Desk::with(vec![source.clone()]);
        desk.human(set_mode(1, AgentMode::Draft, for_production))
            .unwrap();
        let on = desk.human(Command::PauseAgents { pause: true }).unwrap();
        desk.system(Command::AgentsSaved(saved(&on).clone()))
            .unwrap();
        let going = desk
            .human(Command::RemoveSource {
                source: ONE,
                leave_password: false,
            })
            .unwrap();
        assert_eq!(desk.comes_back(), [ComesBack::Source(ONE)]);
        let mut next = started_with(source, saved(&going));
        assert_eq!(next.agent_mode(ONE), AgentMode::Off);
        assert!(!next.policy(ONE).for_production);
        next.human(change(Environment::Local, config())).unwrap();
        assert_eq!(next.agent_mode(ONE), AgentMode::Off);
        desk.system(Command::AgentsSaved(saved(&going).clone()))
            .unwrap();
        assert_eq!(desk.comes_back(), []);
    }
}

/// What the disk never took cannot come from it. So whoever changes their mind is asked about nothing.
#[test]
fn what_was_taken_back_before_the_disk_had_it_is_not_named() {
    let pause = |pause| Command::PauseAgents { pause };
    let rename = |name: &str| Command::ChangeClient {
        client: CLIENT,
        name: name.into(),
        token: None,
    };
    for both in [
        [pause(true), pause(false)],
        [rename("another"), rename("an agent")],
        [
            set_mode(1, AgentMode::Off, false),
            set_mode(1, AgentMode::Draft, false),
        ],
    ] {
        let mut desk = Desk::with_agent();
        let there = Arc::new(agents(AgentMode::Draft));
        let fails = |desk: &mut Desk, applied: Applied| {
            let (tried, there) = (saved(&applied).clone(), there.clone());
            desk.system(Command::AgentsNotSaved { tried, there })
                .unwrap()
        };
        for command in both {
            let decided = desk.human(command).unwrap();
            fails(&mut desk, decided);
            desk.system(full()).unwrap();
        }
        assert_eq!(desk.comes_back(), []);
        assert_eq!(desk.is_forgotten(), []);
    }
}

/// Everything is saved in steps, and an error says only that one of them did not work.
#[test]
fn after_an_error_what_is_there_decides() {
    let mut desk = Desk::with_agent();
    desk.human(Command::ClientRevoked { client: CLIENT })
        .unwrap();
    let off = desk.human(set_mode(1, AgentMode::Off, false)).unwrap();
    let tried = saved(&off).clone();
    let mut there = agents(AgentMode::Draft);
    there.clients.clear();
    let told = desk
        .system(Command::AgentsNotSaved {
            tried: tried.clone(),
            there: there.into(),
        })
        .unwrap();
    assert!(!saves_agents(&told), "the runtime goes on trying by itself");
    assert_eq!(told.events, [Event::AgentsChanged]);
    assert_eq!(desk.comes_back(), [ComesBack::Source(ONE)]);
    desk.system(Command::AgentsSaved(tried)).unwrap();
    assert_eq!(desk.comes_back(), []);
}

/// It believes no rules that are about another label or another database.
#[test]
fn what_the_next_start_closes_by_itself_is_not_named() {
    let elsewhere = || postgres(|config| config.database = "elsewhere".into());
    for changed in [
        change(Environment::Production, config()),
        change(Environment::Local, elsewhere()),
    ] {
        let mut desk = Desk::with_agent();
        desk.human(changed).unwrap();
        desk.system(full()).unwrap();
        let named = [ComesBack::Source(ONE)];
        assert_eq!(
            desk.comes_back(),
            named,
            "the disk has the source of before"
        );
        let has_answered = |saved| Command::SourceChanged {
            source: ONE,
            change: SourceChange::Saved(saved),
        };
        desk.system(has_answered(false)).unwrap();
        assert_eq!(desk.comes_back(), named);
        let sources = vec![ONE];
        desk.human(Command::SaveSourcesAgain { sources }).unwrap();
        assert_eq!(desk.comes_back(), named);
        desk.system(has_answered(true)).unwrap();
        assert_eq!(desk.comes_back(), []);
        let next = started_with(
            Source::clone(desk.source(ONE).unwrap()),
            &agents(AgentMode::Draft),
        );
        assert_eq!(next.agent_mode(ONE), AgentMode::Off);
    }

    // The same at the start after that.
    let mut desk = started_with(production(), &agents(AgentMode::Draft));
    desk.open("x");
    desk.system(full()).unwrap();
    assert_eq!(desk.comes_back(), []);
    assert_eq!(desk.is_forgotten(), []);
}

/// It answers in the order in which it was asked.
#[test]
fn only_the_last_answer_about_a_source_is_about_the_one_of_now() {
    let mut desk = Desk::with_agent();
    let has_answered = |saved| Command::SourceChanged {
        source: ONE,
        change: SourceChange::Saved(saved),
    };
    let Source { config, .. } = source(1);
    let renamed = Command::ChangeSource {
        source: ONE,
        name: "renamed".into(),
        environment: Environment::Local,
        config: config.clone(),
        password: PasswordChange::Keep,
    };
    desk.human(renamed).unwrap();
    desk.human(change(Environment::Production, config)).unwrap();
    desk.system(has_answered(true)).unwrap();
    assert_eq!(desk.comes_back(), [ComesBack::Source(ONE)]);
    desk.system(has_answered(false)).unwrap();
    assert_eq!(desk.comes_back(), [ComesBack::Source(ONE)]);
}

fn full() -> Command {
    Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull))
}

/// The next start finds the rules of the source under its old label, and does not trust those that open something. Neither
/// does the app that is running.
#[test]
fn a_column_that_was_shown_is_masked_under_another_label_whether_it_is_saved_or_not() {
    let mut desk = Desk::with_agent();
    let show = desk.human(Command::SetMasks {
        source: ONE,
        columns: vec![(column(1, 1, "email"), MaskWish::Show)],
        seen: vec![],
    });
    let agents = saved(&show.unwrap()).clone();
    desk.system(Command::AgentsSaved(agents)).unwrap();
    assert_eq!(desk.is_forgotten(), []);
    let off = desk.human(set_mode(1, AgentMode::Off, false)).unwrap();
    desk.system(Command::AgentsSaved(saved(&off).clone()))
        .unwrap();
    let Source { name, config, .. } = source(1);
    desk.human(Command::ChangeSource {
        source: ONE,
        name,
        environment: Environment::Production,
        config,
        password: PasswordChange::Keep,
    })
    .unwrap();
    // Nothing is lost with that, as it is masked again already.
    let email = column(1, 1, "email");
    assert!(desk.policy(ONE).masks.reason(&email).is_some());
    assert_eq!(desk.is_forgotten(), []);
    assert_eq!(desk.comes_back(), []);
}
