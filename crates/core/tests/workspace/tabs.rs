//! Tabs open, move, close and come back, as TAB-1 and the design of tabs and split say it.

use tandem_core::*;

use crate::desk::{Desk, agent, edit, edit_tab, open_tab, run_tab, source, tally, work};

const LEFT: Side = Side::Left;
const RIGHT: Side = Side::Right;

/// Where the last tab is on top, and has the focus.
fn desk_with(tabs: usize) -> (Desk, Vec<TabId>) {
    let mut desk = Desk::with(vec![source(1), source(2)]);
    let tabs = (1..=tabs).map(|number| desk.open(&format!("SELECT {number}")));
    let tabs = tabs.collect();
    (desk, tabs)
}

impl Desk {
    fn on(&self, side: Side) -> Vec<TabId> {
        let tabs = self.tabs().iter().filter(|tab| tab.side == side);
        tabs.map(|tab| tab.id).collect()
    }

    fn top(&self) -> (Option<TabId>, Option<TabId>, Side) {
        let layout = self.layout();
        (layout.left, layout.right, layout.focused)
    }

    fn move_to(&mut self, tab: TabId, side: Side, index: usize) -> Applied {
        self.human(Command::MoveTab { tab, side, index }).unwrap()
    }

    fn close(&mut self, tab: TabId) -> Applied {
        self.human(Command::CloseTab { tab }).unwrap()
    }

    fn reopen(&mut self, tab: TabId) -> Applied {
        self.human(Command::ReopenTab { tab }).unwrap()
    }

    fn name(&self, tab: TabId) -> Option<String> {
        let name = self.tab(tab).unwrap().name()?;
        Some(name.to_string())
    }

    fn no_run(&self, tab: TabId) -> NoRun {
        self.tab(tab).unwrap().no_run
    }

    fn rename(&mut self, tab: TabId, title: Option<&str>) -> Applied {
        let title = title.map(|title| title.to_owned().into());
        self.human(Command::RenameTab { tab, title }).unwrap()
    }
}

// ---------------------------------------------------------------- opening

#[test]
fn a_tab_opens_at_the_end_with_its_first_revision() {
    let (mut desk, first) = Desk::with_tab("one");
    let applied = desk
        .human(Command::OpenTab {
            source: SourceId::new(1),
            title: Some(" Đối soát ".into()),
            text: "two".into(),
        })
        .unwrap();
    let Reply::TabOpened { tab, revision } = applied.reply else {
        panic!("{applied:?}")
    };
    assert_eq!(revision, Revision::FIRST);
    assert_eq!(
        applied.events,
        [Event::TabOpened(tab), Event::LayoutChanged]
    );
    assert_eq!(work(&applied), []);
    assert_eq!(desk.on(LEFT), [first, tab]);
    assert_eq!(
        desk.top(),
        (Some(tab), None, LEFT),
        "a human wants to see it"
    );
    let opened = desk.tab(tab).unwrap();
    assert_eq!(opened.title, Some("Đối soát".into()));
    assert_eq!(opened.run, None);
}

#[test]
fn what_an_agent_opens_stays_behind_what_the_human_looks_at() {
    let mut desk = Desk::with_agent();
    let tabs = [desk.open("SELECT 1"), desk.open("SELECT 2")];
    let before = desk.top();
    let applied = desk.send(agent(), open_tab("SELECT 1")).unwrap();
    assert_eq!(desk.top(), before);
    assert!(!applied.events.contains(&Event::LayoutChanged));
    assert_eq!(desk.on(LEFT)[..2], tabs);

    let mut empty = Desk::with_agent();
    empty.send(agent(), open_tab("SELECT 1")).unwrap();
    let only = empty.tabs()[0].id;
    assert_eq!(
        empty.top(),
        (Some(only), None, LEFT),
        "nothing else is there"
    );
}

#[test]
fn a_new_tab_opens_where_the_focus_is() {
    let (mut desk, tabs) = desk_with(2);
    desk.move_to(tabs[1], RIGHT, 0);
    let new = desk.open("");
    assert_eq!(desk.on(RIGHT), [tabs[1], new]);
    assert_eq!(desk.top(), (Some(tabs[0]), Some(new), RIGHT));
}

#[test]
fn a_duplicate_stands_behind_its_original_and_has_not_run() {
    let (mut desk, tabs) = desk_with(2);
    desk.rename(tabs[0], Some("payments"));
    let run = desk.started(tabs[0]);
    let applied = desk.human(Command::DuplicateTab { tab: tabs[0] }).unwrap();
    let Reply::TabOpened { tab, revision } = applied.reply else {
        panic!("{applied:?}")
    };
    assert_eq!(revision, Revision::FIRST);
    assert_eq!(work(&applied), []);
    assert_eq!(desk.on(LEFT), [tabs[0], tab, tabs[1]]);
    assert_eq!(desk.top().0, Some(tab));
    assert_eq!(desk.text(tab), "SELECT 1");
    assert_eq!(desk.name(tab).as_deref(), Some("payments"));
    assert_eq!(desk.tab(tab).unwrap().run, None);
    assert_eq!(desk.no_run(tab), NoRun::Never);
    assert_eq!(desk.state(run), RunState::Queued, "the original goes on");
}

// ---------------------------------------------------------------- names

/// TAB-1: after a comment on the first line, else the main table, until somebody renames it.
#[test]
fn a_tab_is_named_after_its_text_until_someone_names_it() {
    let (mut desk, tab) = Desk::with_tab("SELECT * FROM payments");
    assert_eq!(desk.name(tab).as_deref(), Some("payments"));
    let revision = desk.tab(tab).unwrap().revision;
    let typed = desk
        .human(edit_tab(tab, revision, vec![edit(0, 0, "-- Hoàn tiền\n")]))
        .unwrap();
    assert!(matches!(typed.events[..], [Event::TabEdited { .. }]));
    assert_eq!(desk.name(tab).as_deref(), Some("Hoàn tiền"));

    let applied = desk.rename(tab, Some("  refunds today "));
    assert_eq!(applied.events, [Event::TabChanged(tab)]);
    assert_eq!(desk.name(tab).as_deref(), Some("refunds today"));
    let revision = desk.tab(tab).unwrap().revision;
    desk.human(edit_tab(tab, revision, vec![edit(0, 3, "-- x")]))
        .unwrap();
    assert_eq!(desk.name(tab).as_deref(), Some("refunds today"));
    assert_eq!(desk.rename(tab, Some("refunds today")).events, []);

    for nothing in [None, Some(""), Some(" \u{a0}\t")] {
        desk.rename(tab, Some("again"));
        desk.rename(tab, nothing);
        assert_eq!(desk.name(tab).as_deref(), Some("xHoàn tiền"), "{nothing:?}");
    }
}

// ---------------------------------------------------------------- moving, and the split

#[test]
fn a_tab_moves_within_its_side() {
    let (mut desk, tabs) = desk_with(3);
    let [a, b, c] = tabs[..] else { unreachable!() };
    for (tab, index, order) in [
        (a, 1, [b, a, c]),
        (a, 2, [b, c, a]),
        (a, 0, [a, b, c]),
        (b, 99, [a, c, b]),
    ] {
        let applied = desk.move_to(tab, LEFT, index);
        assert_eq!(desk.on(LEFT), order);
        assert_eq!(applied.events, [Event::TabChanged(tab)]);
        assert_eq!(desk.top().0, Some(c), "the one on top stays");
    }
    let same = desk.move_to(a, LEFT, 0);
    assert_eq!((same.events, same.effects), (vec![], vec![]));
}

#[test]
fn a_tab_that_goes_to_the_other_side_splits_the_window() {
    let (mut desk, tabs) = desk_with(3);
    let [a, b, c] = tabs[..] else { unreachable!() };
    let applied = desk.move_to(c, RIGHT, 0);
    assert_eq!(applied.events, [Event::TabChanged(c), Event::LayoutChanged]);
    assert_eq!((desk.on(LEFT), desk.on(RIGHT)), (vec![a, b], vec![c]));
    assert_eq!(desk.top(), (Some(b), Some(c), RIGHT));

    desk.move_to(a, RIGHT, 0);
    assert_eq!((desk.on(LEFT), desk.on(RIGHT)), (vec![b], vec![a, c]));
    assert_eq!(desk.top(), (Some(b), Some(a), RIGHT));
}

#[test]
fn a_side_without_tabs_ends_the_split() {
    for last_goes_to in [LEFT, RIGHT] {
        let (mut desk, tabs) = desk_with(2);
        let [a, b] = tabs[..] else { unreachable!() };
        desk.move_to(b, RIGHT, 0);
        // The last one of its side joins the other.
        let (last, other) = match last_goes_to {
            LEFT => (b, a),
            RIGHT => (a, b),
        };
        desk.move_to(last, last_goes_to, 9);
        assert_eq!(desk.on(LEFT), [other, last]);
        assert_eq!(desk.top(), (Some(last), None, LEFT));
    }
}

#[test]
fn closing_the_last_tab_of_the_left_side_leaves_the_right_one_alone_in_the_window() {
    let (mut desk, tabs) = desk_with(3);
    let [a, b, c] = tabs[..] else { unreachable!() };
    desk.move_to(b, RIGHT, 0);
    desk.move_to(c, RIGHT, 9);
    let applied = desk.close(a);
    assert_eq!(desk.on(LEFT), [b, c]);
    assert_eq!(desk.top(), (Some(c), None, LEFT));
    assert_eq!(
        applied.events,
        [
            Event::TabClosed(a),
            Event::TabChanged(b),
            Event::TabChanged(c),
            Event::LayoutChanged,
        ]
    );
}

#[test]
fn the_only_tab_stays_where_it_is() {
    let (mut desk, tabs) = desk_with(1);
    let applied = desk.move_to(tabs[0], RIGHT, 0);
    assert_eq!((applied.events, applied.effects), (vec![], vec![]));
    assert_eq!(desk.top(), (Some(tabs[0]), None, LEFT));
}

// ---------------------------------------------------------------- closing and reopening

#[test]
fn the_right_neighbour_comes_up_else_the_left_one() {
    let (mut desk, tabs) = desk_with(4);
    let [a, b, c, d] = tabs[..] else {
        unreachable!()
    };
    desk.move_to(d, RIGHT, 0);
    let top = Layout {
        left: Some(b),
        ..desk.layout().clone()
    };
    desk.human(Command::SetLayout(top)).unwrap();
    desk.close(b);
    assert_eq!(desk.top().0, Some(c));
    desk.close(c);
    assert_eq!(desk.top().0, Some(a), "the other side is no neighbour");
    desk.close(d);
    desk.close(a);
    assert_eq!(desk.top(), (None, None, LEFT));
    let gone = desk.human(Command::CloseTab { tab: a });
    assert_eq!(gone, Err(Rejection::UnknownTab));
}

#[test]
fn closing_a_tab_behind_another_changes_nothing_on_the_screen() {
    let (mut desk, tabs) = desk_with(3);
    let applied = desk.close(tabs[0]);
    assert_eq!(applied.events, [Event::TabClosed(tabs[0])]);
    assert_eq!(desk.top().0, Some(tabs[2]));
}

#[test]
fn a_reopened_tab_is_the_same_one_in_the_same_place() {
    let (mut desk, tabs) = desk_with(3);
    let [a, b, c] = tabs[..] else { unreachable!() };
    desk.rename(b, Some("refunds"));
    let before = desk.tab(b).unwrap().clone();
    desk.close(b);
    assert!(desk.tab(b).is_none());
    assert_eq!(desk.closed_tabs()[0].tab, before);
    assert_eq!(desk.closed_tabs()[0].closed_at, desk.now);

    let applied = desk.reopen(b);
    let revision = before.revision;
    assert_eq!(applied.reply, Reply::TabOpened { tab: b, revision });
    assert_eq!(applied.events, [Event::TabOpened(b), Event::LayoutChanged]);
    assert_eq!(desk.tab(b), Some(&before));
    assert_eq!(desk.on(LEFT), [a, b, c]);
    assert_eq!(desk.top().0, Some(b));
    assert!(desk.closed_tabs().is_empty());
    let twice = desk.human(Command::ReopenTab { tab: b });
    assert_eq!(twice, Err(Rejection::UnknownTab));
}

#[test]
fn a_reopened_tab_goes_to_the_end_if_its_neighbours_are_gone() {
    let (mut desk, tabs) = desk_with(3);
    let [a, b, c] = tabs[..] else { unreachable!() };
    for tab in [c, b] {
        desk.close(tab);
    }
    desk.reopen(c);
    assert_eq!(desk.on(LEFT), [a, c]);
}

#[test]
fn a_tab_of_the_right_side_brings_the_split_back() {
    let (mut desk, tabs) = desk_with(2);
    let [a, b] = tabs[..] else { unreachable!() };
    desk.move_to(b, RIGHT, 0);
    desk.close(b);
    assert_eq!(desk.top(), (Some(a), None, LEFT));
    desk.reopen(b);
    assert_eq!(desk.top(), (Some(a), Some(b), RIGHT));

    desk.close(b);
    desk.close(a);
    desk.reopen(b);
    assert_eq!(desk.top(), (Some(b), None, LEFT), "there is no left side");
    assert_eq!(desk.on(LEFT), [b]);
}

/// "The last 100 closed tabs can be reopened" (TAB-1).
#[test]
fn the_101st_closed_tab_drops_the_oldest() {
    let (mut desk, tabs) = desk_with(102);
    for tab in &tabs[..101] {
        desk.close(*tab);
    }
    let closed: Vec<_> = desk.closed_tabs().iter().map(|one| one.tab.id).collect();
    let expected: Vec<_> = tabs[1..101].iter().rev().copied().collect();
    assert_eq!(closed, expected, "the last one comes first");
    let oldest = desk.human(Command::ReopenTab { tab: tabs[0] });
    assert_eq!(oldest, Err(Rejection::UnknownTab));
    desk.reopen(tabs[1]);
    assert_eq!(desk.text(tabs[1]), "SELECT 2");
}

/// The runtime must learn of it: nobody else can end the statement or close the connection.
#[test]
fn closing_cancels_the_run_and_lets_go_of_everything() {
    let (mut desk, tabs) = desk_with(1);
    let tab = tabs[0];
    let run = desk.started(tab);
    let reason = CancelReason::TabClosed;
    let applied = desk.close(tab);
    assert_eq!(
        work(&applied),
        [
            Effect::CancelRun { run, reason },
            Effect::EndSession { tab },
        ]
    );
    assert_eq!(desk.state(run), RunState::Cancelling(reason));
    assert!(!desk.run(run).unwrap().evicted, "it can still grow");

    let applied = desk
        .finish(run, RunEnd::Cancelled(reason), tally(3))
        .unwrap();
    assert_eq!(applied.events, [Event::RunChanged { run, tab }]);
    assert_eq!(applied.effects, [Effect::DropResult { run }]);
    desk.reopen(tab);
    assert_eq!(desk.tab(tab).unwrap().run, None);
    assert_eq!(desk.no_run(tab), NoRun::Reopened);
    assert!(desk.run_all(tab).is_ok());
}

#[test]
fn a_paused_run_ends_with_its_tab_and_is_not_called_cancelled() {
    let (mut desk, tabs) = desk_with(1);
    let run = desk.paused(tabs[0]);
    let applied = desk.close(tabs[0]);
    assert_eq!(
        work(&applied),
        [
            Effect::EndPause { run },
            Effect::DropResult { run },
            Effect::EndSession { tab: tabs[0] },
        ]
    );
    let end = RunEnd::Succeeded(Extent::Limit);
    assert_eq!(desk.state(run), RunState::Finished(end));
}

// ---------------------------------------------------------------- another source

#[test]
fn another_source_runs_nothing_and_keeps_the_text() {
    let (mut desk, tabs) = desk_with(1);
    let tab = tabs[0];
    let run = desk.started(tab);
    let end = RunEnd::Succeeded(Extent::All);
    desk.finish(run, end, tally(3)).unwrap();
    desk.system(Command::SessionChanged { tab, open: true })
        .unwrap();

    let source = SourceId::new(2);
    let applied = desk.human(Command::SetTabSource { tab, source }).unwrap();
    assert_eq!(
        applied.events,
        [Event::TabChanged(tab), Event::RunChanged { run, tab }]
    );
    assert_eq!(
        work(&applied),
        [Effect::DropResult { run }, Effect::EndSession { tab }]
    );
    let changed = desk.tab(tab).unwrap();
    assert_eq!((changed.source, changed.run), (source, None));
    assert_eq!(changed.no_run, NoRun::OtherSource);
    assert_eq!(desk.text(tab), "SELECT 1");
    assert_eq!(desk.session(tab), None);

    let same = desk.human(Command::SetTabSource { tab, source }).unwrap();
    assert_eq!((same.events, same.effects), (vec![], vec![]));
    let unknown = SourceId::new(404);
    let refused = desk.human(Command::SetTabSource {
        tab,
        source: unknown,
    });
    assert_eq!(refused, Err(Rejection::UnknownSource));
}

/// The old statement may still run on the old server, and nothing has to wait for that.
#[test]
fn another_source_cancels_what_runs_and_can_run_at_once() {
    let (mut desk, tabs) = desk_with(1);
    let tab = tabs[0];
    let old = desk.started(tab);
    let source = SourceId::new(2);
    desk.human(Command::SetTabSource { tab, source }).unwrap();
    let reason = CancelReason::SourceChanged;
    assert_eq!(desk.state(old), RunState::Cancelling(reason));
    let new = desk.started(tab);
    assert_eq!(desk.run(new).unwrap().source, source);
    desk.finish(old, RunEnd::Cancelled(reason), tally(0))
        .unwrap();
    assert_eq!(desk.tab(tab).unwrap().run, Some(new));
}

#[test]
fn a_tab_that_never_ran_says_nothing_about_rows() {
    let (mut desk, tabs) = desk_with(1);
    let source = SourceId::new(2);
    let tab = tabs[0];
    desk.human(Command::SetTabSource { tab, source }).unwrap();
    assert_eq!(desk.no_run(tab), NoRun::Never);
    desk.close(tab);
    desk.reopen(tab);
    assert_eq!(desk.no_run(tab), NoRun::Never);
}

// ---------------------------------------------------------------- the layout

#[test]
fn a_layout_names_only_tabs_that_stand_there() {
    let (mut desk, tabs) = desk_with(3);
    let [a, b, c] = tabs[..] else { unreachable!() };
    desk.move_to(c, RIGHT, 0);
    let now = desk.layout().clone();
    for (left, right, focused) in [
        (Some(c), Some(c), RIGHT),
        (Some(TabId::new(404)), Some(c), LEFT),
        (None, Some(c), LEFT),
        (Some(a), None, LEFT),
    ] {
        let layout = Layout {
            left,
            right,
            focused,
            ..now.clone()
        };
        let refused = desk.human(Command::SetLayout(layout));
        assert_eq!(refused, Err(Rejection::UnknownTab), "{left:?} {right:?}");
    }
    let layout = Layout {
        left: Some(a),
        focused: LEFT,
        sidebar: Panel {
            shown: false,
            ..now.sidebar
        },
        ..now
    };
    let set = Command::SetLayout(layout.clone());
    let applied = desk.human(set.clone()).unwrap();
    assert_eq!(applied.events, [Event::LayoutChanged]);
    assert_eq!(*desk.layout(), layout);
    assert_eq!(desk.human(set).unwrap().events, []);
    assert_eq!(desk.on(LEFT), [a, b]);

    desk.close(c);
    let alone = Layout {
        focused: RIGHT,
        ..desk.layout().clone()
    };
    let refused = desk.human(Command::SetLayout(alone));
    assert_eq!(refused, Err(Rejection::UnknownTab), "nothing has the focus");
}

// ---------------------------------------------------------------- what stays as it was

#[test]
fn a_tab_that_does_not_exist_is_named_as_the_problem() {
    let (mut desk, tabs) = desk_with(2);
    desk.close(tabs[1]);
    for tab in [TabId::new(404), tabs[1]] {
        for command in [
            edit_tab(tab, Revision::FIRST, vec![]),
            run_tab(tab, Revision::FIRST, RunTarget::All),
            Command::RenameTab { tab, title: None },
            Command::MoveTab {
                tab,
                side: LEFT,
                index: 0,
            },
            Command::DuplicateTab { tab },
            Command::CloseTab { tab },
            Command::EndSession { tab },
            Command::SetTabSource {
                tab,
                source: SourceId::new(1),
            },
        ] {
            assert_eq!(desk.human(command), Err(Rejection::UnknownTab));
        }
        let report = Command::SessionChanged { tab, open: true };
        assert_eq!(desk.system(report), Err(Rejection::UnknownTab));
    }
}

/// Whoever drew the last picture still holds the old tab. It must not change under them.
#[test]
fn a_tab_that_someone_holds_stays_as_it_was() {
    let (mut desk, tab) = Desk::with_tab("old");
    let other = desk.open("other");
    let held = desk.tabs().to_vec();
    desk.human(edit_tab(tab, Revision::FIRST, vec![edit(0, 3, "new")]))
        .unwrap();
    assert_eq!(held[0].text.to_string(), "old");
    assert_eq!(desk.text(tab), "new");
    assert!(
        std::sync::Arc::ptr_eq(&held[1], desk.tab(other).unwrap()),
        "an untouched tab is shared, not copied"
    );
}
