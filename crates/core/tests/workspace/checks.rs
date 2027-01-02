//! What agents get of a result that the human has loaded: nothing until it was checked with the masks of now.

use tandem_core::*;

use crate::desk::{CLIENT, Desk, column, open_tab, relation, source};

const ONE: SourceId = SourceId::new(1);

fn facts() -> StatementFacts {
    StatementFacts::not_known(UnknownPart::Tree)
}

fn answer(desk: &mut Desk, run: RunId, order: u64) -> Result<Applied, Rejection> {
    let facts = Some(Box::new(facts()));
    desk.system(Command::ResultChecked { run, order, facts })
}

fn for_agents(desk: &Desk, run: RunId) -> Result<MaskPlan, Reason> {
    let checked = desk.run(run).unwrap().for_agents();
    checked.map(|checked| checked.masks.clone())
}

fn mask_a_column(desk: &mut Desk) -> Applied {
    desk.human(Command::SetMasks {
        source: ONE,
        columns: vec![(column(1, 1, "note"), MaskWish::Mask)],
        seen: vec![],
    })
    .unwrap()
}

#[test]
fn a_result_that_was_loaded_while_the_source_was_off_is_never_shared() {
    let mut desk = Desk::with(vec![source(1)]);
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    assert_eq!(for_agents(&desk, run), Err(Reason::LoadedBefore));
    desk.set_mode(1, AgentMode::Draft).unwrap();
    assert_eq!(for_agents(&desk, run), Err(Reason::LoadedBefore));
    assert_eq!(answer(&mut desk, run, 1), Err(Rejection::TooLate));
    let again = desk.human(Command::CheckResult { run });
    assert_eq!(again, Err(Rejection::TooLate));
    // Running it again is what shares it.
    let run = desk.started(tab);
    assert_eq!(for_agents(&desk, run), Err(Reason::BeingChecked));
}

#[test]
fn the_gate_decides_what_agents_get_and_hears_who_ran_it() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    assert_eq!(for_agents(&desk, run), Err(Reason::BeingChecked));
    assert!(desk.gate.asked.lock().unwrap().is_empty());

    let plan = MaskPlan::Columns(vec![ColumnMask::Open]);
    desk.gate.verdict = Verdict::Allow(plan.clone());
    let applied = desk.checked(run).unwrap();
    assert_eq!(applied.events, [Event::RunChanged { run, tab }]);
    assert_eq!(for_agents(&desk, run), Ok(plan));
    let policy = SourcePolicy::clone(&desk.policy(ONE));
    let asked = desk.gate.asked.lock().unwrap().clone();
    assert_eq!(asked, [(Actor::Human, policy, facts())]);
}

/// The rows are there already, so a "no" can only mean that nothing of them leaves.
#[test]
fn a_gate_that_refuses_masks_everything() {
    let mut desk = Desk::with_agent();
    desk.gate.verdict = Verdict::Deny(Reason::NotBuilt);
    let tab = desk.open("SELECT 1");
    let run = desk.started(tab);
    desk.checked(run).unwrap();
    assert_eq!(for_agents(&desk, run), Ok(MaskPlan::Everything));
}

#[test]
fn other_masks_take_the_result_back_until_it_was_checked_with_them() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    let first = desk.order(run).unwrap();
    desk.checked(run).unwrap();

    let applied = mask_a_column(&mut desk);
    assert_eq!(for_agents(&desk, run), Err(Reason::BeingChecked));
    let checks = applied.effects.iter().filter_map(|effect| match effect {
        Effect::CheckResult { run, source } => Some((run, source)),
        _ => None,
    });
    let [(sent, _)] = checks.collect::<Vec<_>>()[..] else {
        panic!("{applied:?}")
    };
    assert_eq!(sent, desk.run(run).unwrap());
    let ResultCheck::UnderWay(order) = &sent.check else {
        panic!("{sent:?}")
    };
    assert!(order.masks.reason(&column(1, 1, "note")).is_some());

    // An answer that was on its way was found with the old masks.
    assert_eq!(answer(&mut desk, run, first), Err(Rejection::TooLate));
    desk.checked(run).unwrap();
    assert!(for_agents(&desk, run).is_ok());
    assert_eq!(answer(&mut desk, run, first), Err(Rejection::TooLate));
}

/// The one that is under way looks with masks that do not hold any more.
#[test]
fn other_masks_order_another_check_also_while_one_is_under_way() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    let first = desk.order(run).unwrap();
    let applied = mask_a_column(&mut desk);
    let is_check = |effect: &&Effect| matches!(effect, Effect::CheckResult { .. });
    assert_eq!(applied.effects.iter().filter(is_check).count(), 1);
    assert!(desk.order(run).unwrap() > first);
    assert_eq!(answer(&mut desk, run, first), Err(Rejection::TooLate));
    assert_eq!(for_agents(&desk, run), Err(Reason::BeingChecked));
}

#[test]
fn a_check_without_an_answer_shares_nothing_and_can_be_tried_again() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    let order = desk.order(run).unwrap();
    let nothing = Command::ResultChecked {
        run,
        order,
        facts: None,
    };
    desk.system(nothing).unwrap();
    assert_eq!(for_agents(&desk, run), Err(Reason::CheckFailed));

    let again = desk.human(Command::CheckResult { run }).unwrap();
    assert!(matches!(&again.effects[..], [Effect::CheckResult { .. }]));
    assert_eq!(for_agents(&desk, run), Err(Reason::BeingChecked));
    // Twice is once.
    let twice = desk.human(Command::CheckResult { run }).unwrap();
    assert_eq!((twice.events, twice.effects), (vec![], vec![]));
    desk.checked(run).unwrap();
    let too_late = desk.human(Command::CheckResult { run });
    assert_eq!(too_late, Err(Rejection::TooLate));
}

#[test]
fn a_source_that_is_turned_off_takes_its_results_with_it_for_good() {
    let mut desk = Desk::with_agent();
    let (done, waits) = (desk.open("SELECT 1"), desk.open("SELECT 2"));
    let (done, waits) = (desk.started(done), desk.started(waits));
    desk.checked(done).unwrap();
    let order = desk.order(waits).unwrap();

    desk.set_mode(1, AgentMode::Off).unwrap();
    desk.set_mode(1, AgentMode::Draft).unwrap();
    for run in [done, waits] {
        assert_eq!(for_agents(&desk, run), Err(Reason::LoadedBefore));
    }
    assert_eq!(answer(&mut desk, waits, order), Err(Rejection::TooLate));
}

#[test]
fn rows_that_are_gone_are_gone_for_agents_too() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.started(tab);
    desk.checked(run).unwrap();
    desk.system(Command::ResultEvicted { run }).unwrap();
    assert_eq!(for_agents(&desk, run), Err(Reason::RowsGone));
    // And nobody checks them again.
    let applied = mask_a_column(&mut desk);
    let checks = |effect: &Effect| matches!(effect, Effect::CheckResult { .. });
    assert!(!applied.effects.iter().any(checks));
}

/// A plan that fits another number of columns could open the wrong one.
#[test]
fn a_plan_for_another_number_of_columns_masks_all_of_them() {
    let origin = Origin::Column(column(1, 1, "email"));
    let masked = ColumnMask::Masked([origin].into());
    let plan = MaskPlan::Columns(vec![ColumnMask::Open, masked.clone()]);
    assert_eq!(plan.column(0, 2), &ColumnMask::Open);
    assert_eq!(plan.column(1, 2), &masked);
    for (at, of) in [(0, 1), (0, 3), (1, 3), (2, 2), (9, 2)] {
        assert_eq!(plan.column(at, of), &ColumnMask::NotKnown);
    }
    assert!(MaskPlan::Everything.column(0, 1).hides_all());
}

#[test]
fn every_reason_has_a_word_of_the_protocol() {
    let of = |reason: Reason| reason.code().as_str();
    let relation = UnknownPart::Relation(relation(1));
    for (reason, word) in [
        (Reason::UnknownClient, "not_allowed"),
        (Reason::Paused, "paused_by_human"),
        (Reason::Stopped, "source_unavailable"),
        (Reason::NoSuchThing, "not_found"),
        (Reason::Mode(AgentMode::Draft), "not_allowed"),
        (Reason::NotBuilt, "not_allowed"),
        (Reason::WorkIsHidden, "not_shared"),
        (Reason::LoadedBefore, "not_shared"),
        (Reason::BeingChecked, "not_checked_yet"),
        (Reason::CheckFailed, "not_shared"),
        (Reason::ColumnsNotKnown, "source_unavailable"),
        (Reason::RowsGone, "stale_result"),
        (Reason::TabClosed, "stale_result"),
        (Reason::OlderRun, "stale_result"),
        (Reason::NotKnown([relation].into()), "not_allowed"),
    ] {
        assert_eq!(of(reason), word);
    }
}

#[test]
fn the_human_never_waits_for_a_check() {
    let mut desk = Desk::with_agent();
    desk.human(open_tab("")).unwrap();
    let tab = desk.open("SELECT 1");
    let run = desk.started(tab);
    desk.report(run, Progress::Started).unwrap();
    let end = RunEnd::Succeeded(Extent::All);
    desk.finish(run, end.clone(), Tally::default()).unwrap();
    assert_eq!(desk.state(run), RunState::Finished(end));
    assert_eq!(for_agents(&desk, run), Err(Reason::BeingChecked));
    // And the answer may come after the end.
    desk.checked(run).unwrap();
    assert!(for_agents(&desk, run).is_ok());
    assert!(!desk.has_called(CLIENT));
}
