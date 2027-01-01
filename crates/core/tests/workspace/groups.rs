//! Sources in groups (SRC-8): renaming, joining, ungrouping, and Undo of both, always for all of them or none.

use proptest::prelude::*;
use tandem_core::*;

use crate::desk::{Desk, add_source, source, work};

fn name(typed: &str) -> GroupName {
    GroupName::new(typed).unwrap()
}

fn readable(id: u64, group: Option<&str>) -> Source {
    Source {
        group: group.map(name),
        ..source(id)
    }
}

fn unreadable(id: u64, group: Option<&str>) -> UnreadableSource {
    UnreadableSource {
        id: SourceId::new(id),
        name: "reports-archive".into(),
        environment: None,
        group: group.map(name),
        why: Unreadable::Config,
    }
}

/// 1, 5 and 4 in "prod", 3 and 6 in "test", 2 in none. Those with an even number from 4 on cannot be read.
fn desk() -> Desk {
    Desk::with(StoredSources {
        readable: vec![
            readable(1, Some("prod")),
            readable(2, None),
            readable(3, Some("test")),
            readable(5, Some("prod")),
        ],
        unreadable: vec![unreadable(4, Some("prod")), unreadable(6, Some("test"))],
    })
}

fn ids(numbers: &[u64]) -> Vec<SourceId> {
    numbers.iter().copied().map(SourceId::new).collect()
}

impl Desk {
    fn set_group(&mut self, sources: &[u64], group: Option<&str>) -> Result<Applied, Rejection> {
        self.human(Command::SetGroup {
            sources: ids(sources),
            group: group.map(name),
        })
    }

    fn rename_group(&mut self, from: &str, to: &str) -> Result<Applied, Rejection> {
        self.human(Command::RenameGroup {
            from: name(from),
            to: name(to),
        })
    }

    fn fold(&mut self, groups: &[&str]) {
        let layout = Layout {
            folded: groups.iter().map(|group| name(group)).collect(),
            ..self.layout().clone()
        };
        self.human(Command::SetLayout(layout)).unwrap();
    }

    fn spelled(&self, source: u64) -> Option<String> {
        let id = SourceId::new(source);
        let unreadable = self.unreadable_sources().iter().find(|one| one.id == id);
        let group = match self.source(id) {
            Some(source) => source.group.as_ref(),
            None => unreadable.unwrap().group.as_ref(),
        };
        Some(group?.as_str().to_owned())
    }

    /// All that the human sees of groups, and all that is saved of them.
    fn groups(&self) -> (Vec<Source>, Vec<UnreadableSource>, Layout) {
        let readable = self.sources().map(|source| Source::clone(source)).collect();
        let layout = self.layout().clone();
        (readable, self.unreadable_sources().to_vec(), layout)
    }
}

// ---------------------------------------------------------------- putting in and taking out

#[test]
fn a_source_goes_into_a_group_and_out_of_it() {
    let mut desk = desk();
    let applied = desk.set_group(&[2], Some("test")).unwrap();
    let id = SourceId::new(2);
    assert_eq!(desk.spelled(2).as_deref(), Some("test"));
    assert_eq!(applied.events, [Event::SourceChanged(id)]);
    let now = Source::clone(desk.source(id).unwrap());
    assert_eq!(applied.effects, [Effect::SaveSources(vec![now].into())]);
    let same = desk.set_group(&[2], Some("TEST")).unwrap();
    assert_eq!((same.events, same.effects), (vec![], vec![]));

    desk.set_group(&[2], None).unwrap();
    assert_eq!(desk.spelled(2), None);
}

/// "Prod" and "prod" are one group, and the spelling that exists stays, whoever brings another one.
#[test]
fn the_spelling_that_is_there_stays() {
    let mut desk = desk();
    desk.set_group(&[2], Some("PROD")).unwrap();
    assert_eq!(desk.spelled(2).as_deref(), Some("prod"));
    desk.set_group(&[3], Some("TEST")).unwrap();
    assert_eq!(desk.spelled(3).as_deref(), Some("test"), "6 has it too");
    desk.set_group(&[3, 6], Some("TEST")).unwrap();
    assert_eq!(
        desk.spelled(3).as_deref(),
        Some("TEST"),
        "nobody else has it"
    );

    let Command::AddSource {
        name: called,
        environment,
        config,
        password,
        group: None,
    } = add_source(None)
    else {
        unreachable!()
    };
    let add = Command::AddSource {
        name: called,
        environment,
        config,
        password,
        group: Some(name("Prod")),
    };
    desk.send_as(50, Actor::Human, add).unwrap();
    assert_eq!(desk.spelled(50).as_deref(), Some("prod"));
}

/// A file can hold two spellings of one group, if another version wrote it.
#[test]
fn a_group_has_one_spelling_from_the_start() {
    let desk = Desk::with(StoredSources {
        readable: vec![readable(1, Some("Prod")), readable(3, Some("prod"))],
        unreadable: vec![unreadable(2, Some("PROD"))],
    });
    for source in 1..=3 {
        assert_eq!(desk.spelled(source).as_deref(), Some("Prod"));
    }
    assert_eq!(desk.in_group(&name("pROD")), ids(&[1, 3, 2]));
    assert_eq!(desk.in_group(&name("gone")), []);
}

/// It sorts the list and does nothing else: no connection is closed, no password asked for.
#[test]
fn a_group_is_no_reason_for_a_new_connection() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    desk.system(Command::SessionChanged { tab, open: true })
        .unwrap();
    let applied = desk.set_group(&[1], Some("prod")).unwrap();
    assert!(matches!(applied.effects[..], [Effect::SaveSources(_)]));
    assert_eq!(desk.session(tab), Some(SessionState::Current));
    let source = desk.source(SourceId::new(1)).unwrap();
    assert_eq!(source.environment, Environment::Local);
}

// ---------------------------------------------------------------- renaming and joining

#[test]
fn a_renamed_group_keeps_its_sources_and_stays_folded_or_open() {
    for folded in [true, false] {
        let mut desk = desk();
        // One that is gone had the new name, and was folded.
        desk.fold(if folded { &["prod"] } else { &["live"] });
        let applied = desk.rename_group("PROD", "Live").unwrap();
        for source in [1, 4, 5] {
            assert_eq!(desk.spelled(source).as_deref(), Some("Live"));
        }
        assert_eq!(desk.spelled(3).as_deref(), Some("test"));
        assert_eq!(desk.layout().is_folded(&name("live")), folded);
        assert!(!desk.layout().is_folded(&name("prod")));
        assert!(applied.events.contains(&Event::LayoutChanged));

        let [Effect::SaveSources(saved)] = &work(&applied)[..] else {
            panic!("{applied:?}")
        };
        let readable = saved.readable.iter().map(|source| source.id);
        assert_eq!(readable.collect::<Vec<_>>(), ids(&[1, 5]));
        assert_eq!(saved.unreadable[..], desk.unreadable_sources()[..1]);
    }
}

#[test]
fn another_spelling_is_a_new_name() {
    let mut desk = desk();
    desk.fold(&["prod"]);
    desk.rename_group("prod", "Prod").unwrap();
    assert_eq!(desk.spelled(5).as_deref(), Some("Prod"));
    assert_eq!(desk.layout().folded, [name("Prod")]);
    let same = desk.rename_group("prod", "Prod").unwrap();
    assert_eq!((same.events, same.effects), (vec![], vec![]));
}

#[test]
fn renaming_to_a_name_that_exists_joins_both() {
    let mut desk = desk();
    desk.fold(&["test"]);
    desk.rename_group("test", "PROD").unwrap();
    assert_eq!(desk.in_group(&name("prod")), ids(&[1, 3, 5, 4, 6]));
    for source in [3, 6] {
        assert_eq!(desk.spelled(source).as_deref(), Some("prod"));
    }
    assert!(!desk.layout().is_folded(&name("prod")), "as it was");
    let gone = desk.rename_group("test", "x");
    assert_eq!(gone, Err(Rejection::UnknownGroup));
}

#[test]
fn a_change_of_a_group_is_for_all_of_them_or_none() {
    let mut desk = desk();
    desk.human(Command::RemoveSource {
        source: SourceId::new(5),
        leave_password: false,
    })
    .unwrap();
    // `Desk` checks that nothing has changed.
    let late = Err(Rejection::TooLate);
    assert_eq!(desk.rename_group("prod", "live"), late);
    assert_eq!(desk.set_group(&[1, 4, 5], None), late);
    let unknown = desk.set_group(&[1, 404], None);
    assert_eq!(unknown, Err(Rejection::UnknownSource));
}

// ---------------------------------------------------------------- Undo

/// What the interface keeps before it changes a whole group.
struct Undo {
    sources: Vec<SourceId>,
    group: GroupName,
}

impl Undo {
    fn of(desk: &Desk, group: &GroupName) -> Option<Self> {
        let sources = desk.in_group(group);
        let first = sources.first()?;
        let group = name(&desk.spelled(first.number())?);
        Some(Self { sources, group })
    }

    fn command(self) -> Command {
        Command::SetGroup {
            sources: self.sources,
            group: Some(self.group),
        }
    }
}

const SPELLINGS: [&str; 7] = [
    "prod",
    "Prod",
    "PROD",
    "test",
    "Test",
    "kho hàng",
    "KHO HÀNG",
];

fn some_group() -> impl Strategy<Value = Option<&'static str>> {
    prop::option::weighted(0.8, prop::sample::select(SPELLINGS.to_vec()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// Exactly the same groups, in the same spelling, folded as before. Or nothing at all.
    #[test]
    fn undo_brings_back_what_was_there(
        groups in prop::collection::vec(some_group(), 6),
        folded in prop::sample::subsequence(SPELLINGS.to_vec(), 0..4),
        of in prop::sample::select(SPELLINGS.to_vec()),
        joins in prop::option::of(prop::sample::select(SPELLINGS.to_vec())),
        removed_meanwhile in prop::option::weighted(0.2, 1..=6_u64),
    ) {
        let (all, some) = groups.split_at(4);
        let readable = all.iter().zip(1..).map(|(group, id)| readable(id, *group)).collect();
        let unreadable = some.iter().zip(5..).map(|(group, id)| unreadable(id, *group)).collect();
        let mut desk = Desk::with(StoredSources { readable, unreadable });
        desk.fold(&folded);

        let before = desk.groups();
        let of = name(of);
        let Some(undo) = Undo::of(&desk, &of) else {
            return Ok(());
        };
        let change = match joins.map(name) {
            None => Command::SetGroup { sources: undo.sources.clone(), group: None },
            // Undo is offered for a join, and a new name can be changed again.
            Some(to) if to.is_same(&of) || desk.in_group(&to).is_empty() => return Ok(()),
            Some(to) => Command::RenameGroup { from: of.clone(), to },
        };
        desk.human(change).unwrap();
        prop_assert!(desk.in_group(&of).is_empty());

        if let Some(removed) = removed_meanwhile {
            let source = SourceId::new(removed);
            desk.human(Command::RemoveSource { source, leave_password: false }).unwrap();
            let change = SourceChange::Removed(Ok(()));
            desk.system(Command::SourceChanged { source, change }).unwrap();
            let needed = undo.sources.contains(&source);
            let now = desk.groups();
            let result = desk.human(undo.command());
            prop_assert_eq!(result.is_err(), needed);
            if needed {
                prop_assert_eq!(desk.groups(), now);
            }
            return Ok(());
        }
        desk.human(undo.command()).unwrap();
        prop_assert_eq!(desk.groups(), before);
    }
}
