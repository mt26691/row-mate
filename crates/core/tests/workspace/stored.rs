//! What a start makes of what was stored, whatever it is.

use std::sync::Arc;

use tandem_core::*;

use crate::desk::{Desk, edit, edit_tab, nobody_asks, open_tab, source, tally};

fn tab(id: u64) -> Tab {
    Tab {
        id: TabId::new(id),
        source: SourceId::new(1),
        title: None,
        from_text: Some("orders".into()),
        side: Side::Left,
        text: "TABLE orders".into(),
        revision: Revision::new(12),
        run: None,
        no_run: NoRun::Never,
        opened_by: None,
    }
}

fn closed(id: u64) -> ClosedTab {
    ClosedTab {
        tab: tab(id).into(),
        closed_at: Timestamp::from_micros(0),
        index: 0,
    }
}

fn workspace(tabs: Vec<Tab>, layout: Layout) -> Workspace {
    Workspace::new(Stored {
        sources: vec![source(1)].into(),
        workspace: StoredWorkspace {
            tabs: tabs.into_iter().map(Arc::new).collect(),
            layout,
            ..StoredWorkspace::default()
        },
        ..Stored::default()
    })
}

#[test]
fn everything_is_there_again_and_no_id_is_given_twice() {
    let unreadable = UnreadableSource {
        id: SourceId::new(4),
        name: "reports-archive".into(),
        environment: Some(Environment::Production),
        group: GroupName::new("prod").ok(),
        why: Unreadable::Config,
    };
    let stored = Stored {
        sources: StoredSources {
            readable: vec![source(1)],
            unreadable: vec![unreadable.clone()],
        },
        workspace: StoredWorkspace {
            tabs: vec![tab(2).into()],
            closed: vec![closed(3)],
            layout: Layout {
                left: Some(TabId::new(2)),
                ..Layout::default()
            },
            ..StoredWorkspace::default()
        },
        ..Stored::default()
    };
    let mut desk = Desk::with(stored.clone());
    assert_eq!(desk.id(), WorkspaceId::FIRST);
    assert_eq!(desk.tabs(), stored.workspace.tabs);
    assert_eq!(desk.closed_tabs(), stored.workspace.closed);
    assert_eq!(*desk.layout(), stored.workspace.layout);
    assert_eq!(desk.unreadable_sources(), [unreadable]);
    assert!(desk.source(SourceId::new(4)).is_none());
    for taken in 1..=4 {
        let result = desk.send_as(taken, Actor::Human, open_tab(""));
        assert_eq!(result, Err(Rejection::IdTaken), "{taken}");
    }
}

/// TAB-2: "Results are not kept after a restart. Run again." But only where there was one.
#[test]
fn a_tab_that_had_run_says_why_it_has_no_rows() {
    let (mut desk, ran) = Desk::with_tab("SELECT 1");
    let run = desk.started(ran);
    desk.finish(run, RunEnd::Succeeded(Extent::All), tally(3))
        .unwrap();
    let saved = desk.human(open_tab("SELECT 2")).unwrap();
    let after = desk.restarted(&saved);
    let no_run = |at: usize| {
        let tab = &after.tabs()[at];
        (tab.run, tab.no_run)
    };
    assert_eq!(no_run(0), (None, NoRun::Restarted));
    assert_eq!(no_run(1), (None, NoRun::Never));
    assert!(after.run(run).is_none());
}

/// "The text is back. Run again." would ask the human to run nothing.
#[test]
fn a_tab_without_any_text_does_not_speak_of_what_had_run() {
    for blank in ["", " \n\t"] {
        let (mut desk, tab) = Desk::with_tab("SELECT 1");
        let run = desk.started(tab);
        desk.finish(run, RunEnd::Succeeded(Extent::All), tally(3))
            .unwrap();
        let revision = desk.tab(tab).unwrap().revision;
        let saved = desk
            .human(edit_tab(tab, revision, vec![edit(0, 8, blank)]))
            .unwrap();
        let after = desk.restarted(&saved);
        assert_eq!(after.tabs()[0].no_run, NoRun::Never, "{blank:?}");
        desk.human(Command::CloseTab { tab }).unwrap();
        desk.human(Command::ReopenTab { tab }).unwrap();
        assert_eq!(desk.tab(tab).unwrap().no_run, NoRun::Never, "{blank:?}");
    }
}

/// Its text was emptied after it had lost its run. What is here and what comes back after a restart must agree.
#[test]
fn a_tab_that_is_emptied_later_does_not_speak_of_it_either() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.finish(run, RunEnd::Succeeded(Extent::All), tally(3))
        .unwrap();
    desk.human(Command::CloseTab { tab }).unwrap();
    desk.human(Command::ReopenTab { tab }).unwrap();
    assert_eq!(desk.tab(tab).unwrap().no_run, NoRun::Reopened);

    let revision = desk.tab(tab).unwrap().revision;
    desk.human(edit_tab(tab, revision, vec![edit(0, 8, "")]))
        .unwrap();
    let saved = desk.human(Command::CloseTab { tab }).unwrap();
    assert_eq!(desk.closed_tabs()[0].tab.no_run, NoRun::Never);
    assert_eq!(desk.restarted(&saved).closed_tabs(), desk.closed_tabs());
}

/// What was typed in the last half second is lost after a crash, and an agent may have read it. If its number came
/// again for another text, the agent would change or run something that it has never seen.
#[test]
fn a_revision_that_a_crash_lost_does_not_come_again() {
    let (mut desk, tab) = Desk::with_tab("");
    let saved = desk.human(open_tab("")).unwrap();
    let type_one = |desk: &mut Desk, letter| {
        let revision = desk.tab(tab).unwrap().revision;
        desk.human(edit_tab(tab, revision, vec![edit(0, 0, letter)]))
            .unwrap();
        desk.tab(tab).unwrap().revision
    };
    let mut after = desk.restarted(&saved);
    let before = after.tab(tab).unwrap().revision;
    assert_eq!(before, Revision::FIRST, "the text is the same");
    let lost: Vec<_> = (0..50).map(|_| type_one(&mut desk, "a")).collect();
    let first = type_one(&mut after, "b");
    assert!(lost.iter().all(|lost| *lost < first), "{first:?}");
    assert_eq!(type_one(&mut after, "b"), first.next(), "only once");
}

#[test]
fn a_layout_that_does_not_fit_the_tabs_is_made_to_fit() {
    let (one, two) = (TabId::new(1), TabId::new(2));
    let right = |id| Tab {
        side: Side::Right,
        ..tab(id)
    };
    let gone = Some(TabId::new(404));
    let layout = |left, right| Layout {
        left,
        right,
        focused: Side::Right,
        ..Layout::default()
    };
    let (l, r) = (Side::Left, Side::Right);
    for (tabs, stored, expected) in [
        (vec![], layout(gone, gone), (None, None, l)),
        (vec![tab(1)], layout(None, None), (Some(one), None, l)),
        (
            vec![tab(1)],
            layout(Some(one), Some(one)),
            (Some(one), None, l),
        ),
        (
            vec![tab(1), tab(2)],
            layout(gone, gone),
            (Some(one), None, l),
        ),
        (
            vec![tab(1), right(2)],
            layout(gone, None),
            (Some(one), Some(two), r),
        ),
        (
            vec![tab(1), right(2)],
            layout(Some(two), Some(one)),
            (Some(one), Some(two), r),
        ),
        (
            vec![right(1), right(2)],
            layout(None, Some(two)),
            (Some(two), None, l),
        ),
    ] {
        let workspace = workspace(tabs, stored.clone());
        let layout = workspace.layout();
        let now = (layout.left, layout.right, layout.focused);
        assert_eq!(now, expected, "{stored:?}");
        for tab in workspace.tabs() {
            assert!(tab.side == Side::Left || layout.right.is_some());
        }
    }
}

/// Otherwise every start would write all tabs again, whoever touches one of them.
#[test]
fn what_did_not_change_is_still_the_one_that_was_read() {
    let stored: Vec<_> = [tab(2), tab(3)].map(Arc::new).into();
    let mut workspace = Workspace::new(Stored {
        sources: vec![source(1)].into(),
        workspace: StoredWorkspace {
            tabs: stored.clone(),
            ..StoredWorkspace::default()
        },
        ..Stored::default()
    });
    let now = Timestamp::from_micros(0);
    let typed = edit_tab(stored[0].id, stored[0].revision, vec![edit(0, 0, "x")]);
    let envelope = Envelope::new(CommandId::new(9), Actor::Human, now, typed);
    let applied = workspace.apply(envelope, &nobody_asks()).unwrap();
    let [Effect::SaveWorkspace(saved)] = &applied.effects[..] else {
        panic!("{applied:?}")
    };
    assert!(!Arc::ptr_eq(&saved.tabs[0], &stored[0]));
    assert!(Arc::ptr_eq(&saved.tabs[1], &stored[1]));
}

#[test]
fn a_damaged_file_cannot_give_more_closed_tabs_than_there_are() {
    let many = (10..10 + 2 * ClosedTab::MOST as u64).map(closed).collect();
    let workspace = Workspace::new(Stored {
        workspace: StoredWorkspace {
            closed: many,
            ..StoredWorkspace::default()
        },
        ..Stored::default()
    });
    assert_eq!(workspace.closed_tabs().len(), ClosedTab::MOST);
}

/// The interface shows a line as long as this is so, and hears of it once.
#[test]
fn whether_saving_works_is_known() {
    let mut desk = Desk::new();
    assert_eq!(desk.storage(), StorageState::Works);
    let fails = StorageState::NotSaved(StoreError::DiskFull);
    for (state, news) in [
        (fails, true),
        (fails, false),
        (StorageState::Works, true),
        (StorageState::Works, false),
    ] {
        let applied = desk.system(Command::StorageChanged(state)).unwrap();
        assert_eq!(desk.storage(), state);
        assert_eq!(applied.events.contains(&Event::StorageChanged), news);
        assert_eq!(applied.effects, [], "trying again is for the runtime");
    }
}
