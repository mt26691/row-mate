//! What other crates rely on in the types themselves.
#![cfg(test)]

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tandem_core::*;

fn known_read() -> StatementFacts {
    StatementFacts {
        class: StatementClass::Read,
        unknown: BTreeSet::new(),
        relations: BTreeSet::new(),
        outputs: Outputs::Columns(vec![Output::Clean]),
        other_uses: BTreeSet::new(),
        fills: BTreeMap::new(),
        parameters: BTreeMap::new(),
        undo: Answer::Yes,
        side_effects: BTreeSet::new(),
        missing_where: Answer::No,
    }
}

#[test]
fn one_unknown_part_is_enough_not_to_be_a_read() {
    assert!(known_read().is_read());

    let mut facts = known_read();
    facts.unknown.insert(UnknownPart::Function(CodeRef {
        number: 20_001,
        signature: "public.wipe(users)".into(),
    }));
    assert!(!facts.is_read());
}

#[test]
fn a_statement_nobody_could_follow_looks_harmless_nowhere() {
    let facts = StatementFacts::not_known(UnknownPart::Tree);
    assert!(!facts.is_read());
    assert_eq!(facts.class, StatementClass::Unknown);
    assert_eq!(facts.outputs, Outputs::NotKnown);
    assert_eq!(facts.undo, Answer::CannotTell);
    assert_eq!(facts.missing_where, Answer::CannotTell);
    assert!(!facts.unknown.is_empty());
}

#[test]
fn a_value_nobody_reported_is_not_taken_for_a_harmless_one() {
    assert_eq!(known_read().parameter(1), &ParameterUse::Other);
}

#[test]
fn two_checks_that_find_the_same_in_another_order_are_equal() {
    let part = |name: &str| UnknownPart::Syntax(name.into());
    let (mut one, mut other) = (known_read(), known_read());
    one.unknown.extend([part("a"), part("b")]);
    other.unknown.extend([part("b"), part("a"), part("b")]);
    assert_eq!(one, other);
}

#[test]
fn a_range_that_does_not_fit_is_found_before_the_rope_panics() {
    let text = Rope::from("Tổng");
    assert!(TextRange::new(0, text.len()).fits(&text));
    assert!(TextRange::new(text.len(), text.len()).fits(&text));
    assert!(
        !TextRange::new(0, 2).fits(&text),
        "ổ has three bytes, and 2 is inside it"
    );
    assert!(!TextRange::new(0, text.len() + 1).fits(&text));
    assert!(!TextRange::new(50, 99).fits(&text));
}

#[test]
fn a_range_selected_backwards_is_the_same_range() {
    let text = Rope::from("select 1");
    assert_eq!(TextRange::new(8, 7), TextRange::new(7, 8));
    assert_eq!(text.slice(TextRange::new(8, 7)).to_string(), "1");
}

#[test]
fn a_run_has_a_sensible_limit_whatever_was_asked() {
    assert_eq!(RunLimits::default().max_rows(), 500);
    assert_eq!(RunLimits::rows(0).max_rows(), 1);
    assert_eq!(RunLimits::rows(u64::MAX).max_rows(), 1_000_000);
}

#[test]
fn a_rerun_for_more_rows_keeps_the_size_of_a_page() {
    let first = RunLimits::default();
    let again = first.with_another_page(1_000).with_another_page(2_500);
    assert_eq!((again.max_rows(), again.page()), (3_000, 500));
    assert_eq!(first.with_another_page(999_900).max_rows(), 1_000_000);
    assert_eq!(first.with_another_page(u64::MAX).max_rows(), 1_000_000);
}

#[test]
fn a_clock_that_was_set_back_gives_no_time_instead_of_a_huge_one() {
    let (early, late) = (Timestamp::from_micros(1_000), Timestamp::from_micros(3_000));
    assert_eq!(late.since(early), Duration::from_millis(2));
    assert_eq!(early.since(late), Duration::ZERO);
    assert_eq!(early + Duration::from_millis(2), late);
    assert_eq!(late + Duration::MAX, Timestamp::from_micros(i64::MAX));
}

#[test]
fn a_moment_before_1970_keeps_its_sign() {
    let before: SystemTime = UNIX_EPOCH - Duration::from_secs(1);
    assert_eq!(Timestamp::from(before), Timestamp::from_micros(-1_000_000));
}

#[test]
fn what_a_command_creates_is_named_after_it() {
    let id = CommandId::new(42);
    assert_eq!(RunId::from(id).to_string(), "run_42");
    assert_eq!(TabId::from(id), TabId::new(42));
}

fn tab(id: u64) -> Tab {
    Tab {
        id: TabId::new(id),
        source: SourceId::new(1),
        title: None,
        from_text: None,
        side: Side::Left,
        text: "SELECT 1".into(),
        revision: Revision::FIRST,
        run: None,
        no_run: NoRun::Never,
        opened_by: None,
    }
}

/// Two things under one id would be taken for each other, in the history too. A tab can be the last one that names a
/// source that was removed, or a run whose record is gone.
#[test]
fn every_number_that_was_ever_given_counts_for_the_next_one() {
    let with = |one: Tab| Stored {
        workspace: StoredWorkspace {
            tabs: vec![tab(7).into(), one.into()],
            ..StoredWorkspace::default()
        },
        ..Stored::default()
    };
    assert_eq!(Stored::default().highest_number(), None);
    let client = Client {
        id: ClientId::new(30),
        name: "an agent".into(),
        token: TokenHash::new([0; 32]),
        token_since: Timestamp::from_micros(0),
    };
    let agents = StoredAgents {
        clients: [(client.id, client.into())].into(),
        policies: [(SourceId::new(20), SourcePolicy::at_first().into())].into(),
        ..StoredAgents::default()
    };
    let only_policies = StoredAgents {
        clients: [].into(),
        ..agents.clone()
    };
    for (agents, highest) in [(agents, 30), (only_policies, 20)] {
        let stored = Stored {
            agents: Ok(agents),
            ..with(tab(9))
        };
        assert_eq!(stored.highest_number(), Some(highest));
    }
    let revoked = Stored {
        last_calls: [(ClientId::new(40), Timestamp::from_micros(0))].into(),
        ..with(tab(9))
    };
    assert_eq!(revoked.highest_number(), Some(40));
    assert_eq!(with(tab(9)).highest_number(), Some(9));
    let ran = Tab {
        run: Some(RunId::new(20)),
        ..tab(9)
    };
    assert_eq!(with(ran).highest_number(), Some(20));
    let orphan = Tab {
        source: SourceId::new(30),
        ..tab(9)
    };
    assert_eq!(with(orphan).highest_number(), Some(30));
    let opened = Tab {
        opened_by: Some(ClientId::new(20)),
        ..tab(9)
    };
    assert_eq!(with(opened).highest_number(), Some(20));

    let mut stored = with(tab(9));
    stored.workspace.closed.push(ClosedTab {
        tab: tab(40).into(),
        closed_at: Timestamp::from_micros(0),
        index: 0,
    });
    assert_eq!(stored.highest_number(), Some(40));
    stored.sources.unreadable.push(UnreadableSource {
        id: SourceId::new(50),
        name: "reports-archive".into(),
        environment: None,
        group: None,
        why: Unreadable::Config,
    });
    assert_eq!(stored.highest_number(), Some(50));
}

#[test]
fn a_name_that_someone_gave_wins_over_the_one_in_the_text() {
    let mut tab = tab(1);
    assert_eq!(tab.name(), None);
    tab.from_text = Some("orders".into());
    assert_eq!(tab.name(), Some(&"orders".into()));
    tab.title = Some("Stuck payments".into());
    assert_eq!(tab.name(), Some(&"Stuck payments".into()));
}

#[test]
fn a_source_starts_without_tls_only_on_this_machine() {
    for here in [
        "localhost",
        "LocalHost",
        "127.0.0.1",
        "127.9.9.9",
        "::1",
        "::ffff:127.0.0.1",
        "/var/run/postgresql",
    ] {
        assert_eq!(TlsMode::at_first(here), TlsMode::Off, "{here}");
    }
    for elsewhere in [
        "",
        "db.example.com",
        "localhost.example.com",
        "127.0.0.1.example.com",
        "10.0.0.1",
        "::2",
    ] {
        assert_eq!(
            TlsMode::at_first(elsewhere),
            TlsMode::VerifyFull,
            "{elsewhere}"
        );
    }
}

struct Looked<'a>(&'a str);

impl Masked for Looked<'_> {
    fn masked(&self) -> &str {
        self.0
    }
}

/// Agents can write as fast as they like, and nobody deletes it.
#[test]
fn the_log_keeps_the_beginning_of_a_text_and_says_how_long_it_was() {
    let shown = |noted: &Noted| {
        let texts = noted.texts().iter();
        texts.map(|text| text.to_string()).collect::<Vec<_>>()
    };
    for odd in ["a", "ế", "🐘", "\"", "\n", "\u{1}"] {
        let long = odd.repeat(100_000);
        for texts in [
            vec![&*long],
            vec!["orders", &long, "never seen"],
            vec![odd; 5_000],
        ] {
            let all: Vec<_> = texts.iter().copied().map(Looked).collect();
            let noted = Noted::of(&all);
            let length: usize = texts.iter().map(|text| text.chars().count()).sum();
            assert_eq!((noted.all(), noted.characters()), (texts.len(), length));
            assert!(!noted.is_whole());
            let begins = shown(&noted).into_iter().zip(&texts);
            assert!({ begins }.all(|(shown, text)| text.starts_with(&shown)));
            let json = serde_json::to_string(noted.texts()).unwrap();
            assert!((190..=202).contains(&json.len()), "{}: {json}", json.len());
            let read: Noted =
                serde_json::from_str(&serde_json::to_string(&noted).unwrap()).unwrap();
            assert_eq!(read, noted);
        }
    }
    let noted = Noted::of(&[Looked("sales.orders"), Looked("")]);
    assert_eq!(shown(&noted), ["sales.orders", ""]);
    assert!(noted.is_whole());
    assert!(Noted::of(&[] as &[Looked<'_>]).is_whole());
}

/// Whoever reads the number believes that there was something, and that it is not shown.
#[test]
fn a_text_that_nobody_has_looked_into_leaves_its_length_only() {
    let noted = Noted::lengths(["password=hunter2zq", "ế"].into_iter());
    assert_eq!((noted.all(), noted.characters()), (2, 19));
    assert_eq!((noted.texts().len(), noted.is_whole()), (0, false));
}
