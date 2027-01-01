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
    assert_eq!(RunLimits::default().max_rows(), 10_000);
    assert_eq!(RunLimits::rows(0).max_rows(), 1);
    assert_eq!(RunLimits::rows(u64::MAX).max_rows(), 1_000_000);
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
