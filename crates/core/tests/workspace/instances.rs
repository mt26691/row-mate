//! A source that knows its instance, and who may say where that is now (GCP-5, ADR 9).

use tandem_core::*;

use crate::desk::{Desk, agents, config, source};

const ONE: SourceId = SourceId::new(1);
const TWO: SourceId = SourceId::new(2);
const OLD: &str = "10.20.0.5";
const NEW: &str = "10.20.0.9";

fn name(instance: &str) -> InstanceName {
    InstanceName::CloudSql {
        project: "shop-dev".into(),
        region: "asia-southeast1".into(),
        instance: instance.into(),
    }
}

/// As Google's list has it.
pub fn link() -> InstanceLink {
    InstanceLink {
        name: name("billing-db"),
        id: Some("2026-11-03T09:00:00Z".into()),
        way: Way::Private,
        certificate: Some(certificate("old")),
    }
}

fn certificate(text: &str) -> GoogleCertificate {
    GoogleCertificate::Own {
        authority: Authority {
            certificate: text.into(),
            fingerprint: None,
        },
    }
}

pub fn postgres(host: &str, link: impl Into<Option<InstanceLink>>) -> PostgresConfig {
    let SourceConfig::Postgres(config) = config() else {
        panic!("not PostgreSQL")
    };
    PostgresConfig {
        host: host.into(),
        instance: link.into().map(Box::new),
        ..config
    }
}

fn found(id: u64) -> Source {
    Source {
        config: SourceConfig::Postgres(postgres(OLD, link())),
        password: PasswordState::InKeychain,
        ..source(id)
    }
}

fn to(source: SourceId, host: &str, instance: InstanceLink) -> InstanceAddress {
    InstanceAddress {
        source,
        host: host.into(),
        port: 5432,
        instance,
    }
}

/// Agents may draft there, and one column is masked by hand.
fn desk(sources: Vec<Source>) -> Desk {
    let mut stored = agents(AgentMode::Draft);
    let policy = stored.policies.remove(&ONE).unwrap();
    for source in &sources {
        let policy = SourcePolicy {
            given_for: Some(GivenFor::of(source)),
            ..SourcePolicy::clone(&policy)
        };
        stored.policies.insert(source.id, policy.into());
    }
    let mut desk = Desk::with(Stored {
        agents: Ok(stored),
        ..sources.clone().into()
    });
    for source in sources {
        desk.columns_are_known(source.id, Vec::new());
    }
    desk
}

fn config_of(desk: &Desk, source: SourceId) -> PostgresConfig {
    match &desk.source(source).unwrap().config {
        SourceConfig::Postgres(config) => config.clone(),
        SourceConfig::BigQuery(_) => panic!("not PostgreSQL"),
    }
}

/// What the human typed for it and what agents may do, or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keeps {
    Both,
    OnlyThePassword,
    OnlyAgents,
    Nothing,
}

fn keeps(desk: &Desk) -> Keeps {
    let has_password = match desk.source(ONE).unwrap().password {
        PasswordState::InKeychain => true,
        PasswordState::NotGiven => false,
        other => panic!("{other:?}"),
    };
    match (has_password, desk.agent_mode(ONE)) {
        (true, AgentMode::Draft) => Keeps::Both,
        (true, AgentMode::Off) => Keeps::OnlyThePassword,
        (false, AgentMode::Draft) => Keeps::OnlyAgents,
        (false, AgentMode::Off) => Keeps::Nothing,
        other => panic!("{other:?}"),
    }
}

// ------------------------------------------------------------ which one is the same

#[test]
fn every_pair_of_adr_9() {
    use Keeps::{Both, Nothing, OnlyAgents, OnlyThePassword};
    type Edit = fn(&mut PostgresConfig);
    let by_hand: Edit = |to| to.instance.as_mut().unwrap().way = Way::ByHand;
    let moved: Edit = |to| to.host = NEW.into();
    let no_id: Edit = |to| to.instance.as_mut().unwrap().id = None;
    let pairs: [(&str, &[Edit], &[Edit], Keeps); 17] = [
        ("nothing is different", &[], &[], Both),
        ("Google names another address", &[], &[moved], Both),
        (
            "the public one in the place of the private one",
            &[],
            &[moved, |to| to.instance.as_mut().unwrap().way = Way::Public],
            Both,
        ),
        ("another port", &[], &[|to| to.port = 6432], Both),
        (
            "another certificate",
            &[],
            &[moved, |to| {
                to.instance.as_mut().unwrap().certificate = Some(certificate("new"));
            }],
            Both,
        ),
        ("typed by hand now", &[], &[moved, by_hand], Nothing),
        ("typed by hand before", &[by_hand], &[moved], Nothing),
        (
            "typed by hand both times",
            &[by_hand],
            &[moved, by_hand],
            Nothing,
        ),
        (
            "typed by hand, and the same as before",
            &[by_hand],
            &[],
            Both,
        ),
        (
            "another role",
            &[],
            &[moved, |to| to.role = "other".into()],
            OnlyAgents,
        ),
        (
            "another database",
            &[],
            &[moved, |to| to.database = "other".into()],
            OnlyThePassword,
        ),
        (
            "made again under its name",
            &[],
            &[moved, |to| {
                to.instance.as_mut().unwrap().id = Some("2026-12-24T09:00:00Z".into());
            }],
            Nothing,
        ),
        (
            "another instance with the same id",
            &[],
            &[moved, |to| {
                to.instance.as_mut().unwrap().name = name("read-db")
            }],
            Nothing,
        ),
        ("no id now", &[], &[moved, no_id], Nothing),
        ("no id before", &[no_id], &[moved], Nothing),
        ("no id, twice", &[no_id], &[moved, no_id], Nothing),
        (
            "no instance now",
            &[],
            &[moved, |to| to.instance = None],
            Nothing,
        ),
    ];
    for (what, before, now, expected) in pairs {
        let made = |edits: &[Edit]| {
            let mut config = postgres(OLD, link());
            edits.iter().for_each(|edit| edit(&mut config));
            SourceConfig::Postgres(config)
        };
        let (before, now) = (made(before), made(now));
        let same = match (before.is_same_login(&now), before.is_same_database(&now)) {
            (true, true) => Both,
            (true, false) => OnlyThePassword,
            (false, true) => OnlyAgents,
            (false, false) => Nothing,
        };
        assert_eq!(same, expected, "{what}");
        assert_eq!(
            now.is_same_login(&before),
            before.is_same_login(&now),
            "{what}"
        );
        assert_eq!(
            now.is_same_database(&before),
            before.is_same_database(&now),
            "{what}"
        );
        assert_eq!(before.is_same_place(&now), before == now, "{what}");
    }
}

/// Our own file can be an older copy, and the old address can belong to somebody else by now. T2012 takes the password
/// along.
#[test]
fn the_keychain_knows_the_address_and_not_the_instance() {
    let at = |host| SourceConfig::Postgres(postgres(host, link()));
    assert!(at(OLD).password_login() != at(NEW).password_login());
    let by_hand = InstanceLink {
        way: Way::ByHand,
        ..link()
    };
    let same = SourceConfig::Postgres(postgres(OLD, by_hand));
    assert!(at(OLD).password_login() == same.password_login());
}

// ------------------------------------------------------------ Google says it

#[test]
fn a_new_address_from_google_keeps_the_password_and_what_agents_may_do() {
    let mut desk = desk(vec![found(1)]);
    let now = InstanceLink {
        way: Way::Public,
        certificate: Some(certificate("new")),
        ..link()
    };
    let before = desk.source(ONE).unwrap().clone();
    let applied = desk
        .human(Command::FollowInstances(vec![to(
            ONE,
            "203.0.113.41",
            now.clone(),
        )]))
        .unwrap();
    assert_eq!(keeps(&desk), Keeps::Both);
    assert_eq!(config_of(&desk, ONE), postgres("203.0.113.41", now));
    let after = desk.source(ONE).unwrap().clone();
    // All else is what the human has chosen.
    assert_eq!(
        (&after.name, after.environment),
        (&before.name, before.environment)
    );
    assert_eq!(after.group, before.group);
    assert_eq!(applied.events[0], Event::SourceChanged(ONE));
    assert_eq!(
        applied.effects[0],
        Effect::SaveSources(vec![Source::clone(&after)].into())
    );
    let forgets = |effect: &Effect| matches!(effect, Effect::ForgetPassword { .. });
    assert!(!applied.effects.iter().any(forgets), "{applied:?}");
    // The masks are looked up again, because nobody knows what is there.
    assert!(
        applied
            .effects
            .iter()
            .any(|effect| matches!(effect, Effect::FindMasked { .. }))
    );
    // The next start finds a policy that is still right.
    let policy = desk.policy(ONE);
    assert_eq!(policy.given_for, Some(GivenFor::of(&after)));

    let same = desk
        .human(Command::FollowInstances(vec![to(
            ONE,
            "203.0.113.41",
            InstanceLink {
                way: Way::Public,
                certificate: Some(certificate("new")),
                ..link()
            },
        )]))
        .unwrap();
    desk.system(Command::SourceChanged {
        source: ONE,
        change: SourceChange::Saved(true),
    })
    .unwrap();
    assert_eq!((same.events, same.effects), (vec![], vec![]));
}

#[test]
fn connections_to_the_old_address_are_outdated_and_its_question_is_over() {
    let mut desk = desk(vec![found(1)]);
    let tab = desk.open("SELECT 1");
    desk.system(Command::SessionChanged { tab, open: true })
        .unwrap();
    let question = PasswordQuestion {
        why: PasswordNeed::NotHandedOver,
        run: None,
        answered: false,
    };
    let change = SourceChange::Question(Some(question));
    desk.system(Command::SourceChanged {
        source: ONE,
        change,
    })
    .unwrap();
    let applied = desk
        .human(Command::FollowInstances(vec![to(ONE, NEW, link())]))
        .unwrap();
    assert_eq!(desk.session(tab), Some(SessionState::Outdated));
    assert_eq!(desk.password_question(ONE), None);
    assert!(applied.effects.contains(&Effect::AnswerPassword {
        source: ONE,
        answer: PasswordAnswer::DoNotConnect,
    }));
}

#[test]
fn an_address_that_was_typed_before_loses_its_password_to_google_too() {
    let mut by_hand = found(1);
    by_hand.config = SourceConfig::Postgres(PostgresConfig {
        port: 15432,
        ..postgres(
            "localhost",
            InstanceLink {
                way: Way::ByHand,
                ..link()
            },
        )
    });
    let mut desk = desk(vec![by_hand]);
    let applied = desk
        .human(Command::FollowInstances(vec![to(ONE, NEW, link())]))
        .unwrap();
    assert_eq!(keeps(&desk), Keeps::Nothing);
    assert_eq!(config_of(&desk, ONE), postgres(NEW, link()));
    assert!(applied.effects.contains(&Effect::ForgetPassword {
        source: ONE,
        may_be_stored: true,
        when: Forget::OnceSaved,
    }));
}

#[test]
fn all_follow_or_none() {
    let other = |link: InstanceLink| to(TWO, NEW, link);
    let without_a_link = Source {
        config: SourceConfig::Postgres(postgres(OLD, None)),
        ..found(2)
    };
    let without_an_id = Source {
        config: SourceConfig::Postgres(postgres(OLD, InstanceLink { id: None, ..link() })),
        ..found(2)
    };
    for (what, second, address, expected) in [
        (
            "another instance",
            found(2),
            other(InstanceLink {
                name: name("read-db"),
                ..link()
            }),
            Rejection::OtherInstance,
        ),
        (
            "made again under its name",
            found(2),
            other(InstanceLink {
                id: Some("2026-12-24T09:00:00Z".into()),
                ..link()
            }),
            Rejection::OtherInstance,
        ),
        (
            "nobody knows which",
            without_an_id,
            other(InstanceLink { id: None, ..link() }),
            Rejection::OtherInstance,
        ),
        (
            "a source of its own",
            without_a_link,
            other(link()),
            Rejection::OtherInstance,
        ),
        (
            "Google has not named it",
            found(2),
            other(InstanceLink {
                way: Way::ByHand,
                ..link()
            }),
            Rejection::OtherInstance,
        ),
        (
            "no such source",
            found(3),
            other(link()),
            Rejection::UnknownSource,
        ),
    ] {
        let mut desk = desk(vec![found(1), second]);
        let all = vec![to(ONE, NEW, link()), address];
        // `Desk` checks that a rejection has changed nothing.
        let refused = desk.human(Command::FollowInstances(all));
        assert_eq!(refused, Err(expected), "{what}");
        assert_eq!(config_of(&desk, ONE).host, OLD, "{what}");
    }

    let mut desk = desk(vec![found(1), found(2)]);
    let all = vec![to(ONE, NEW, link()), to(TWO, NEW, link())];
    let applied = desk.human(Command::FollowInstances(all)).unwrap();
    let saved = applied.effects.iter().filter_map(|effect| match effect {
        Effect::SaveSources(sources) => Some(sources.readable.len()),
        Effect::SaveSource(_) => panic!("one of them alone"),
        _ => None,
    });
    assert_eq!(saved.collect::<Vec<_>>(), [2]);
}

#[test]
fn a_source_that_is_being_removed_follows_nobody() {
    let mut desk = desk(vec![found(1)]);
    desk.human(Command::RemoveSource {
        source: ONE,
        leave_password: false,
    })
    .unwrap();
    let follow = Command::FollowInstances(vec![to(ONE, NEW, link())]);
    assert_eq!(desk.human(follow), Err(Rejection::TooLate));
}

// ------------------------------------------------------------ a human types it

fn change(config: PostgresConfig) -> Command {
    Command::ChangeSource {
        source: ONE,
        name: "test".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config),
        password: PasswordChange::Keep,
    }
}

/// Whatever the form sends, and it has read the source, so it can send all of it.
#[test]
fn whoever_types_an_address_cannot_say_that_it_is_from_google() {
    let claims = [
        link(),
        InstanceLink {
            way: Way::Public,
            ..link()
        },
        InstanceLink {
            certificate: Some(certificate("new")),
            ..link()
        },
    ];
    for claimed in claims.into_iter().map(Some).chain([None]) {
        let mut desk = desk(vec![found(1)]);
        let applied = desk.human(change(postgres(NEW, claimed.clone()))).unwrap();
        assert_eq!(keeps(&desk), Keeps::Nothing);
        // It is still a source of that instance, so "Look again" knows it, and its certificate still proves it.
        let expected = InstanceLink {
            way: Way::ByHand,
            ..link()
        };
        assert_eq!(config_of(&desk, ONE), postgres(NEW, expected));
        assert!(applied.effects.contains(&Effect::ForgetPassword {
            source: ONE,
            may_be_stored: true,
            when: Forget::OnceSaved,
        }));
        // Nor by typing the old one again.
        desk.human(change(postgres(OLD, claimed))).unwrap();
        assert_eq!(config_of(&desk, ONE).instance.unwrap().way, Way::ByHand);
    }

    let mut desk = desk(vec![Source {
        config: SourceConfig::Postgres(postgres(OLD, None)),
        ..found(1)
    }]);
    // Also for the address that is there. Otherwise the next one from Google would get its password.
    desk.human(change(postgres(OLD, link()))).unwrap();
    assert_eq!(config_of(&desk, ONE), postgres(OLD, None));
}

#[test]
fn a_form_that_changes_something_else_leaves_the_instance_alone() {
    let mut desk = desk(vec![found(1)]);
    let typed = PostgresConfig {
        schema: Some("sales".into()),
        tls: TlsMode::VerifyFull,
        ..postgres(OLD, None)
    };
    desk.human(change(typed.clone())).unwrap();
    assert_eq!(keeps(&desk), Keeps::Both);
    let expected = PostgresConfig {
        instance: Some(link().into()),
        ..typed
    };
    assert_eq!(config_of(&desk, ONE), expected);
}

// ------------------------------------------------------------ on the disk

#[test]
fn a_source_without_an_instance_is_stored_as_it_was_before_there_were_any() {
    let of_today = r#"{"Postgres":{"host":"10.20.0.5","port":5432,"database":"test","role":"test","schema":null,"tls":"Off","authority":null}}"#;
    let read: SourceConfig = serde_json::from_str(of_today).unwrap();
    assert_eq!(read, SourceConfig::Postgres(postgres(OLD, None)));
    assert_eq!(serde_json::to_string(&read).unwrap(), of_today);

    let with_one = SourceConfig::Postgres(postgres(OLD, link()));
    let stored = serde_json::to_string(&with_one).unwrap();
    assert_eq!(
        serde_json::from_str::<SourceConfig>(&stored).unwrap(),
        with_one
    );
}
