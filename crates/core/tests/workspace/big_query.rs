//! A source of BigQuery: no password, and never anything for agents (BQ-1, BQ-11).

use tandem_core::*;

use crate::desk::{CLIENT, Desk, add_source, agent, agents, config, run_tab, source, tally};

const POSTGRES: SourceId = SourceId::new(1);
const BIG_QUERY: SourceId = SourceId::new(2);

fn project() -> BigQueryConfig {
    BigQueryConfig {
        account: "linh@example.com".into(),
        project: "shop-events".into(),
        shown: vec!["shop-public".into()],
        dataset: Some("web_events".into()),
        limits: CostLimits {
            ask_above: 20 << 30,
            refuse_above: 1 << 40,
            cents_per_tib: None,
        },
    }
}

pub fn big_query(edit: impl FnOnce(&mut BigQueryConfig)) -> SourceConfig {
    let mut config = project();
    edit(&mut config);
    SourceConfig::BigQuery(config)
}

fn stored(password: PasswordState) -> Source {
    Source {
        config: big_query(|_| {}),
        password,
        ..source(2)
    }
}

/// Agents may draft in both of them, if somebody believes the file.
fn claimed(mode: AgentMode) -> Desk {
    let mut agents = agents(mode);
    let policy = SourcePolicy {
        given_for: Some(GivenFor::of(&stored(PasswordState::NotNeeded))),
        for_production: true,
        ..SourcePolicy::clone(&agents.policies[&POSTGRES])
    };
    agents.policies.insert(BIG_QUERY, policy.into());
    let mut desk = Desk::with(Stored {
        agents: Ok(agents),
        ..vec![source(1), stored(PasswordState::NotNeeded)].into()
    });
    desk.columns_are_known(POSTGRES, Vec::new());
    desk
}

fn change(config: SourceConfig, password: PasswordChange) -> Command {
    Command::ChangeSource {
        source: BIG_QUERY,
        name: "events".into(),
        environment: Environment::Local,
        config,
        password,
    }
}

// ------------------------------------------------------------ agents

#[test]
fn no_file_opens_it_for_agents() {
    for mode in [
        AgentMode::Draft,
        AgentMode::Read,
        AgentMode::WriteWithApproval,
    ] {
        let desk = claimed(mode);
        assert_eq!(desk.agent_mode(BIG_QUERY), AgentMode::Off);
        // Whoever reads the policy alone hears the same.
        assert_eq!(desk.policy(BIG_QUERY).mode, AgentMode::Off);
        assert!(!desk.policy(BIG_QUERY).for_production);
        assert!(desk.snapshot().source(BIG_QUERY).is_none());
    }
}

#[test]
fn no_command_opens_it_for_agents() {
    let column = ColumnRef {
        relation: RelationRef {
            number: None,
            schema: Some("shop-events.web_events".into()),
            name: "events".into(),
        },
        number: None,
        name: "user_email".into(),
    };
    let mut desk = claimed(AgentMode::Off);
    for (mode, for_production) in [
        (AgentMode::Draft, false),
        (AgentMode::Draft, true),
        (AgentMode::Read, true),
        (AgentMode::WriteWithApproval, true),
        // It is off already, and nobody has to say so.
        (AgentMode::Off, false),
    ] {
        let refused = desk.human(Command::SetAgentMode {
            source: BIG_QUERY,
            mode,
            for_production,
        });
        assert_eq!(refused, Err(Rejection::NotOffered), "{mode:?}");
    }
    for command in [
        Command::SetSharing {
            source: BIG_QUERY,
            shares_work: true,
        },
        Command::SetMasks {
            source: BIG_QUERY,
            columns: vec![(column, MaskWish::Mask)],
            seen: vec![],
        },
        Command::FindMasked { source: BIG_QUERY },
    ] {
        assert_eq!(
            desk.human(command.clone()),
            Err(Rejection::NotOffered),
            "{command:?}"
        );
    }
    // The runtime asks after every reading of the schemas, whatever the source is.
    let found = desk
        .system(Command::FindMasked { source: BIG_QUERY })
        .unwrap();
    assert_eq!((found.events, found.effects), (vec![], vec![]));
    for environment in [Environment::Production, Environment::Local] {
        desk.human(Command::ChangeSource {
            source: BIG_QUERY,
            name: "events".into(),
            environment,
            config: big_query(|to| to.project = "shop-other".into()),
            password: PasswordChange::Keep,
        })
        .unwrap();
        assert_eq!(desk.agent_mode(BIG_QUERY), AgentMode::Off);
    }
    // An agent hears that there is no such source.
    let open = Command::OpenTab {
        source: BIG_QUERY,
        title: None,
        text: "SELECT 1".into(),
    };
    assert_eq!(desk.send(agent(), open), Err(Rejection::UnknownSource));
}

#[test]
fn a_tab_that_changes_to_it_is_not_in_the_next_snapshot() {
    let mut desk = claimed(AgentMode::Draft);
    let tab = desk.open("SELECT 1");
    let run = desk.started(tab);
    desk.finish(run, RunEnd::Succeeded(Extent::All), tally(1))
        .unwrap();
    desk.checked(run).unwrap();
    let before = desk.snapshot();
    assert!(before.tab(CLIENT, tab).is_ok());
    assert_eq!(before.in_front(), [tab]);

    desk.human(Command::SetTabSource {
        tab,
        source: BIG_QUERY,
    })
    .unwrap();
    let after = desk.snapshot();
    assert_eq!(after.tab(CLIENT, tab).err(), Some(Reason::NoSuchThing));
    assert!(after.in_front().is_empty());

    // Nor is what it does there, and nobody checks it for them.
    let revision = desk.tab(tab).unwrap().revision;
    let started = desk.human(run_tab(tab, revision, RunTarget::All)).unwrap();
    let Reply::RunStarted(run) = started.reply else {
        panic!("{started:?}")
    };
    assert_eq!(desk.run(run).unwrap().check, ResultCheck::NotWanted);
    let gone = desk.snapshot().run(CLIENT, run).err();
    assert_eq!(gone, Some(Reason::NoSuchThing));
}

// ------------------------------------------------------------ the password

#[test]
fn it_never_has_a_password_whatever_the_file_says() {
    for state in [
        PasswordState::NotGiven,
        PasswordState::Saving,
        PasswordState::InKeychain,
        PasswordState::OnlyThisSession,
        PasswordState::OnlyThisSessionByChoice,
        PasswordState::NotNeeded,
    ] {
        let desk = Desk::with(vec![stored(state)]);
        assert_eq!(
            desk.source(BIG_QUERY).unwrap().password,
            PasswordState::NotNeeded
        );
        let desk = Desk::with(vec![Source {
            password: state,
            ..source(1)
        }]);
        let now = desk.source(POSTGRES).unwrap().password;
        let expected = match state {
            PasswordState::InKeychain => PasswordState::InKeychain,
            _ => PasswordState::NotGiven,
        };
        assert_eq!(now, expected, "{state:?}");
    }
}

#[test]
fn nobody_can_give_it_one() {
    let mut desk = Desk::with(vec![stored(PasswordState::NotNeeded)]);
    for command in [
        Command::SetPassword {
            source: BIG_QUERY,
            password: Secret::new("pass"),
        },
        Command::StorePassword { source: BIG_QUERY },
        change(big_query(|_| {}), PasswordChange::New(Secret::new("pass"))),
    ] {
        assert_eq!(
            desk.human(command.clone()),
            Err(Rejection::NeedsNoPassword),
            "{command:?}"
        );
    }
    for now in [
        SourceChange::Password(PasswordState::NotGiven),
        SourceChange::Password(PasswordState::InKeychain),
        SourceChange::PasswordLeftBehind,
    ] {
        let heard = desk.system(Command::SourceChanged {
            source: BIG_QUERY,
            change: now,
        });
        assert_eq!(heard, Err(Rejection::NeedsNoPassword));
    }

    let Command::AddSource {
        name,
        environment,
        password,
        group,
        ..
    } = add_source(Some("pass"))
    else {
        panic!("another command")
    };
    let config = big_query(|_| {});
    let added = desk
        .human(Command::AddSource {
            name,
            environment,
            config,
            password,
            group,
        })
        .unwrap();
    let Reply::SourceAdded(new) = added.reply else {
        panic!("{added:?}")
    };
    assert_eq!(desk.source(new).unwrap().password, PasswordState::NotNeeded);
    assert!(
        matches!(added.effects[..], [Effect::SaveSource(_)]),
        "{added:?}"
    );

    // And a server never stops needing one.
    let mut desk = Desk::new();
    let change = SourceChange::Password(PasswordState::NotNeeded);
    let heard = desk.system(Command::SourceChanged {
        source: POSTGRES,
        change,
    });
    assert_eq!(heard, Err(Rejection::NeedsNoPassword));
}

#[test]
fn nobody_asks_the_keychain_about_it() {
    for (password, config) in [
        (
            PasswordChange::Keep,
            big_query(|to| to.account = "other@example.com".into()),
        ),
        (
            PasswordChange::Forget,
            big_query(|to| to.project = "shop-other".into()),
        ),
    ] {
        let mut desk = Desk::with(vec![stored(PasswordState::NotNeeded)]);
        let applied = desk.human(change(config, password)).unwrap();
        assert!(
            matches!(applied.effects[..], [Effect::SaveSource(_)]),
            "{applied:?}"
        );
        assert_eq!(
            desk.source(BIG_QUERY).unwrap().password,
            PasswordState::NotNeeded
        );
    }
    let mut desk = Desk::with(vec![stored(PasswordState::NotNeeded)]);
    let removed = desk
        .human(Command::RemoveSource {
            source: BIG_QUERY,
            leave_password: false,
        })
        .unwrap();
    assert_eq!(
        removed.effects,
        [Effect::RemoveSource {
            source: BIG_QUERY,
            leave_password: true,
        }]
    );
}

// ------------------------------------------------------------ what it is

#[test]
fn a_source_stays_what_it_is() {
    let mut desk = Desk::with(vec![source(1), stored(PasswordState::NotNeeded)]);
    let to_postgres = change(config(), PasswordChange::Keep);
    assert_eq!(desk.human(to_postgres), Err(Rejection::OtherKind));
    let to_big_query = Command::ChangeSource {
        source: POSTGRES,
        name: "events".into(),
        environment: Environment::Local,
        config: big_query(|_| {}),
        password: PasswordChange::Keep,
    };
    assert_eq!(desk.human(to_big_query), Err(Rejection::OtherKind));
    let (one, other) = (config(), big_query(|_| {}));
    for (one, other) in [(&one, &other), (&other, &one)] {
        assert!(!one.is_same_login(other));
        assert!(!one.is_same_database(other));
        assert!(!one.is_same_place(other));
    }
}

/// So that a new price does not throw away what was read and who is connected.
#[test]
fn only_the_limits_lead_nowhere_else() {
    let limits = big_query(|to| to.limits.cents_per_tib = Some(625));
    assert!(big_query(|_| {}).is_same_place(&limits));
    for other in [
        big_query(|to| to.account = "other@example.com".into()),
        big_query(|to| to.project = "shop-other".into()),
        big_query(|to| to.shown.clear()),
        big_query(|to| to.dataset = None),
    ] {
        assert!(!big_query(|_| {}).is_same_place(&other), "{other:?}");
    }

    let mut desk = Desk::with(vec![stored(PasswordState::NotNeeded)]);
    let opened = desk
        .human(Command::OpenTab {
            source: BIG_QUERY,
            title: None,
            text: "SELECT 1".into(),
        })
        .unwrap();
    let Reply::TabOpened { tab, .. } = opened.reply else {
        panic!("{opened:?}")
    };
    desk.system(Command::SessionChanged { tab, open: true })
        .unwrap();
    desk.human(change(limits, PasswordChange::Keep)).unwrap();
    assert_eq!(desk.session(tab), Some(SessionState::Current));
    let other = big_query(|to| to.project = "shop-other".into());
    desk.human(change(other, PasswordChange::Keep)).unwrap();
    assert_eq!(desk.session(tab), Some(SessionState::Outdated));
}

#[test]
fn it_is_stored_and_read_again() {
    let config = big_query(|to| to.limits.cents_per_tib = Some(625));
    let json = serde_json::to_string(&config).unwrap();
    assert_eq!(serde_json::from_str::<SourceConfig>(&json).unwrap(), config);
}
