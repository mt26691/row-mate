use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use super::Asker::{Agent, Human};
use super::{Asker, Budgets};

const PROJECT: &str = "shop-dev";

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// How many calls for one page each get through at this moment.
fn all_that_is_left(budgets: &Budgets, asker: Asker, now: Instant) -> u64 {
    let calls = (0..100).filter(|_| budgets.take(PROJECT, asker, 1_000, now).is_ok());
    calls.count() as u64
}

#[test]
fn the_41st_request_waits_until_the_first_is_a_minute_old() {
    let (budgets, start) = (Budgets::default(), Instant::now());
    assert_eq!(budgets.left(PROJECT, Human, start), 40);
    for second in 0..40 {
        let now = start + seconds(second);
        assert_eq!(budgets.take(PROJECT, Human, 1_000, now), Ok(()));
        assert_eq!(budgets.left(PROJECT, Human, now), 39 - second);
    }
    let now = start + seconds(45);
    assert_eq!(
        budgets.take(PROJECT, Human, 1_000, now),
        Err(start + seconds(60))
    );
    // Asking is free.
    assert_eq!(
        budgets.take(PROJECT, Human, 3_000, now),
        Err(start + seconds(62))
    );

    let just_before = start + seconds(60) - Duration::from_nanos(1);
    assert_eq!(budgets.left(PROJECT, Human, just_before), 0);
    assert!(budgets.take(PROJECT, Human, 1_000, just_before).is_err());
    let now = start + seconds(60);
    assert_eq!(budgets.left(PROJECT, Human, now), 1);
    assert_eq!(budgets.take(PROJECT, Human, 1_000, now), Ok(()));
    assert_eq!(
        budgets.take(PROJECT, Human, 1_000, now),
        Err(start + seconds(61))
    );
    assert_eq!(
        budgets.left(PROJECT, Human, now + seconds(60)),
        40,
        "after a minute without a call"
    );
}

#[test]
fn a_call_costs_one_request_for_each_1_000_entries() {
    for (entries, requests) in [
        (0, 1),
        (1, 1),
        (1_000, 1),
        (1_001, 2),
        (2_500, 3),
        (39_001, 40),
    ] {
        let (budgets, now) = (Budgets::default(), Instant::now());
        assert_eq!(budgets.take(PROJECT, Human, entries, now), Ok(()));
        assert_eq!(budgets.left(PROJECT, Human, now), 40 - requests);
    }
}

/// So many entries can have one timestamp. Then no smaller call goes on from there.
#[test]
fn a_call_that_is_larger_than_the_budget_gets_all_of_it() {
    for (asker, requests) in [(Human, 40), (Agent, 20)] {
        let (budgets, start) = (Budgets::default(), Instant::now());
        assert_eq!(budgets.take(PROJECT, asker, 1, start), Ok(()));
        let later = start + seconds(60);
        assert_eq!(budgets.take(PROJECT, asker, u64::MAX, start), Err(later));
        assert_eq!(budgets.take(PROJECT, asker, u64::MAX, later), Ok(()));
        assert_eq!(budgets.left(PROJECT, asker, later), 0);
        assert_eq!(budgets.left(PROJECT, Human, later), 40 - requests);
    }
}

#[test]
fn the_21st_request_of_agents_is_refused_and_the_human_has_20() {
    let (budgets, start) = (Budgets::default(), Instant::now());
    assert_eq!(budgets.left(PROJECT, Agent, start), 20);
    assert_eq!(all_that_is_left(&budgets, Agent, start), 20);
    assert_eq!(budgets.left(PROJECT, Agent, start), 0);
    assert_eq!(
        budgets.take(PROJECT, Agent, 1_000, start + seconds(5)),
        Err(start + seconds(60))
    );
    assert_eq!(budgets.left(PROJECT, Human, start), 20);
    assert_eq!(all_that_is_left(&budgets, Human, start), 20);
}

/// Nothing is kept for agents.
#[test]
fn agents_get_only_what_the_human_leaves() {
    let (budgets, start) = (Budgets::default(), Instant::now());
    assert_eq!(budgets.take(PROJECT, Human, 35_000, start), Ok(()));
    assert_eq!(budgets.left(PROJECT, Agent, start), 5);
    assert_eq!(all_that_is_left(&budgets, Agent, start), 5);

    let (budgets, start) = (Budgets::default(), Instant::now());
    assert_eq!(all_that_is_left(&budgets, Human, start), 40);
    assert_eq!(
        budgets.take(PROJECT, Agent, 1_000, start),
        Err(start + seconds(60))
    );
}

#[test]
fn every_project_has_its_own() {
    let (budgets, now) = (Budgets::default(), Instant::now());
    assert_eq!(all_that_is_left(&budgets, Human, now), 40);
    budgets.used_up("shop-test", now);
    assert_eq!(budgets.left("billing-dev", Human, now), 40);
    assert_eq!(budgets.take("billing-dev", Human, 1_000, now), Ok(()));
    assert_eq!(budgets.left("shop-test", Human, now), 0);
}

#[test]
fn nothing_is_left_for_a_minute_if_google_says_so() {
    let (budgets, start) = (Budgets::default(), Instant::now());
    assert_eq!(budgets.take(PROJECT, Human, 1_000, start), Ok(()));
    let said = start + seconds(35);
    budgets.used_up(PROJECT, said);
    let free = said + seconds(60);
    for asker in [Human, Agent] {
        assert_eq!(budgets.left(PROJECT, asker, said), 0);
        assert_eq!(budgets.left(PROJECT, asker, free - seconds(1)), 0);
        assert_eq!(budgets.take(PROJECT, asker, 1_000, said), Err(free));
    }
    // Another call ran at the same time and hears the same a little later.
    budgets.used_up(PROJECT, said + seconds(2));
    // And the time of one that was slow to say so is no reason to begin earlier.
    budgets.used_up(PROJECT, said);
    let free = free + seconds(2);
    assert_eq!(budgets.take(PROJECT, Human, 1_000, said), Err(free));
    assert_eq!(budgets.left(PROJECT, Human, free), 40);
    assert_eq!(all_that_is_left(&budgets, Human, free), 40);
}

/// What was taken just before Google said so still counts when the minute is over.
#[test]
fn the_end_of_googles_minute_does_not_forget_our_own_count() {
    let (budgets, start) = (Budgets::default(), Instant::now());
    budgets.used_up(PROJECT, start);
    let free = start + seconds(60);
    assert_eq!(all_that_is_left(&budgets, Human, free), 40);
    assert_eq!(
        budgets.take(PROJECT, Human, 1_000, free),
        Err(free + seconds(60))
    );
}

#[test]
fn two_at_the_same_time_do_not_get_the_same_request() {
    let (budgets, now) = (Budgets::default(), Instant::now());
    let barrier = Barrier::new(8);
    let taken: u64 = thread::scope(|scope| {
        let tabs: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    all_that_is_left(&budgets, Human, now)
                })
            })
            .collect();
        tabs.into_iter().map(|tab| tab.join().unwrap()).sum()
    });
    assert_eq!(taken, 40);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn no_minute_has_more_than_it_may(
        calls in vec((0..20_000_u64, select(vec![Human, Agent]), 0..8_000_u64, 0..20_u8), 0..80),
    ) {
        let budgets = Budgets::default();
        let mut now = Instant::now();
        let mut through: Vec<(Instant, u64, Asker)> = Vec::new();
        let mut closed = None;
        for (wait, asker, entries, chance) in calls {
            now += Duration::from_millis(wait);
            if chance == 0 {
                budgets.used_up(PROJECT, now);
                closed = Some(now + seconds(60));
            }
            let requests = entries.div_ceil(1_000).max(1);
            let used = |at: Instant, only_agents: bool| -> u64 {
                let calls = through.iter().filter(|(then, _, asker)| {
                    *then + seconds(60) > at && (*asker == Agent || !only_agents)
                });
                calls.map(|(_, requests, _)| requests).sum()
            };
            let fits = |at: Instant| {
                closed.is_none_or(|closed| closed <= at)
                    && used(at, false) + requests <= 40
                    && (asker == Human || used(at, true) + requests <= 20)
            };
            match budgets.take(PROJECT, asker, entries, now) {
                Ok(()) => {
                    prop_assert!(fits(now));
                    through.push((now, requests, asker));
                }
                Err(free) => {
                    prop_assert!(free > now && !fits(free - Duration::from_nanos(1)) && fits(free));
                }
            }
        }
    }
}
