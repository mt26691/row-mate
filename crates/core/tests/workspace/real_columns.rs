//! The columns of a real database. Each of them stays the same one when it gets another name, and when a restore from a dump
//! gives all of them other numbers. The workspace cannot see that, and must not lose a mask over it.

use proptest::prelude::*;
use proptest::sample::Index;
use tandem_core::*;

use crate::desk::{Desk, column};

const ONE: SourceId = SourceId::new(1);

/// Two of them have a word in them that masks.
const NAMES: [&str; 6] = ["email", "phone", "note", "contact", "total", "remark"];

#[derive(Clone, Debug)]
enum Step {
    Rename(Index, &'static str),
    /// All of them get new numbers, in this order.
    Restore(Vec<u32>),
    Add(&'static str),
    Drop(Index),
    /// The role is not allowed to see it any more, or is again. It is missing in the list then.
    Hide(Index),
    Search,
    Mask(Index),
    Show(Index),
}

#[derive(Clone, Debug)]
struct Real {
    number: u32,
    name: &'static str,
    is_hidden: bool,
    /// Somebody wanted that, or a search has found it masked. Only the human takes that back.
    is_masked: bool,
    /// By the human, when it was called like this. With another number or another name that says nothing.
    shown_as: Option<(u32, &'static str)>,
    /// As it was when the workspace heard of it last. No number if the human has unmasked another column since that had this
    /// one: then it says that the column may be seen.
    heard: (Option<u32>, &'static str),
}

impl Real {
    fn new(number: u32, name: &'static str) -> Self {
        Self {
            number,
            name,
            is_hidden: false,
            is_masked: false,
            shown_as: None,
            heard: (Some(number), name),
        }
    }

    fn column(&self) -> ColumnRef {
        column(1, self.number, self.name)
    }

    fn is_shown(&self) -> bool {
        self.shown_as == Some((self.number, self.name))
    }

    fn is_heard(&mut self) {
        self.heard = (Some(self.number), self.name);
    }

    /// If both are others, nobody can know it.
    fn can_be_known(&self) -> bool {
        self.heard.0 == Some(self.number) || self.heard.1 == self.name
    }
}

fn step() -> impl Strategy<Value = Step> {
    let name = || prop::sample::select(NAMES.to_vec());
    let one = any::<Index>;
    prop_oneof![
        3 => (one(), name()).prop_map(|(one, name)| Step::Rename(one, name)),
        2 => Just((1..=6).collect::<Vec<u32>>()).prop_shuffle().prop_map(Step::Restore),
        2 => name().prop_map(Step::Add),
        1 => one().prop_map(Step::Drop),
        1 => one().prop_map(Step::Hide),
        5 => Just(Step::Search),
        2 => one().prop_map(Step::Mask),
        2 => one().prop_map(Step::Show),
    ]
}

fn play(steps: &[Step]) {
    let mut desk = Desk::with_agent();
    let mut all = vec![Real::new(1, "email"), Real::new(2, "note")];
    let mut next = 3;
    let mut unmasked = Vec::new();
    for step in steps {
        let count = all.len();
        let at = |one: &Index| (count > 0).then(|| one.index(count));
        match step {
            Step::Rename(one, name) => {
                let is_free = all.iter().all(|real| real.name != *name);
                if let Some(at) = at(one).filter(|_| is_free) {
                    all[at].name = name;
                }
            }
            Step::Restore(order) => {
                // The names are all different, so there are never more columns than numbers.
                for (real, number) in all.iter_mut().zip(order) {
                    real.number = *number;
                }
                next = 7;
            }
            Step::Add(name) => {
                if all.iter().all(|real| real.name != *name) {
                    all.push(Real::new(next, name));
                    next += 1;
                }
            }
            Step::Drop(one) => drop(at(one).map(|at| all.remove(at))),
            Step::Hide(one) => {
                if let Some(at) = at(one) {
                    all[at].is_hidden ^= true;
                }
            }
            Step::Search => search(&mut desk, &mut all),
            Step::Mask(one) | Step::Show(one) => {
                let Some(at) = at(one) else { continue };
                let real = &mut all[at];
                let shows = matches!(step, Step::Show(_));
                let wish = if shows {
                    MaskWish::Show
                } else {
                    MaskWish::Mask
                };
                desk.human(Command::SetMasks {
                    source: ONE,
                    columns: vec![(real.column(), wish)],
                    seen: vec![],
                })
                .unwrap();
                real.is_masked = !shows;
                real.shown_as = shows.then_some((real.number, real.name));
                unmasked.extend(real.shown_as);
                real.is_heard();
                let number = Some(real.number);
                for (_, other) in all.iter_mut().enumerate().filter(|(one, _)| *one != at) {
                    if shows && other.heard.0 == number {
                        other.heard.0 = None;
                    }
                }
                let real = &all[at];
                let masks = desk.policy(ONE).masks.clone();
                assert_eq!(masks.is_shown(&real.column()), shows);
                assert_eq!(masks.reason(&real.column()).is_none(), shows);
            }
        }
        check(&desk, &all, &unmasked);
    }
}

/// As a connector does it: each column that it can see is looked up in the masks.
fn search(desk: &mut Desk, all: &mut [Real]) {
    let masks = desk.policy(ONE).masks.clone();
    let mut found = Vec::new();
    for real in all.iter_mut().filter(|real| !real.is_hidden) {
        let column = real.column();
        let why = masks.reason(&column);
        // One that nobody can know again starts over as a new one.
        real.is_masked = why.is_some() || real.is_masked && real.can_be_known();
        if let Some(why) = why {
            found.push(MaskedColumn {
                column,
                why: vec![why],
            });
        }
        real.is_heard();
    }
    desk.columns_are_known(ONE, found);
}

/// `unmasked` is everything that the human ever said yes to.
fn check(desk: &Desk, all: &[Real], unmasked: &[(u32, &'static str)]) {
    let masks = desk.policy(ONE).masks.clone();
    for real in all.iter().filter(|real| real.can_be_known()) {
        let column = real.column();
        let is_open = masks.reason(&column).is_none();
        let has_a_word = ["email", "phone"].contains(&real.name);
        // A new column can have the number and the name of one that the human has unmasked. Nobody can tell the two apart,
        // unless the new one was known to be masked before.
        let is_like_one = unmasked.contains(&(real.number, real.name));
        let may_be_shown = real.is_shown() || !real.is_masked && is_like_one;
        let must_be_masked = (real.is_masked || has_a_word) && !may_be_shown;
        assert!(!is_open || !must_be_masked, "{real:?} is open");
        // A copy of something masked would be open too.
        assert!(!masks.is_shown(&column) || may_be_shown, "{real:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn a_masked_column_stays_masked_whatever_happens_to_it(
        steps in prop::collection::vec(step(), 1..40)
    ) {
        play(&steps);
    }
}
