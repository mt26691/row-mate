//! What agents can see of the workspace: everything that they may, shared and not copied, and no trace of the rest.

use std::sync::Arc;
use std::time::Instant;

use tandem_core::*;

use crate::desk::{
    CLIENT, Desk, agents, client, edit, edit_tab, nobody_asks, open_tab, source, tally,
};

const ONE: SourceId = SourceId::new(1);

fn work(desk: &Desk, tab: TabId) -> Result<SharedWork, Reason> {
    let snapshot = desk.snapshot();
    snapshot.tab(tab).expect("it is not there").work.clone()
}

fn is_empty(snapshot: &Snapshot) -> bool {
    snapshot.sources().is_empty() && snapshot.tabs().is_empty() && snapshot.in_front().is_empty()
}

fn select(tab: TabId, selection: Selection) -> Command {
    Command::SelectionChanged { tab, selection }
}

fn text_selection(desk: &Desk, tab: TabId, start: usize, end: usize) -> Command {
    let revision = desk.tab(tab).unwrap().revision;
    let range = Some(TextRange::new(start, end));
    select(tab, Selection::Text { revision, range })
}

// ------------------------------------------------------------ what is in it

#[test]
fn a_source_that_is_off_and_its_tabs_leave_no_trace() {
    let mut desk = Desk::with(Stored {
        agents: Ok(agents(AgentMode::Draft)),
        ..vec![source(1), source(2)].into()
    });
    desk.columns_are_known(ONE, vec![]);
    desk.columns_are_known(SourceId::new(2), vec![]);
    let seen = desk.open("SELECT 1");
    let hidden = desk
        .human(Command::OpenTab {
            source: SourceId::new(2),
            title: None,
            text: "SELECT 2".into(),
        })
        .unwrap();
    let Reply::TabOpened { tab: hidden, .. } = hidden.reply else {
        panic!("{hidden:?}")
    };
    let run = desk.started(hidden);

    let snapshot = desk.snapshot();
    assert_eq!(snapshot.sources().len(), 1);
    assert_eq!(snapshot.source(ONE).unwrap().id(), ONE);
    assert!(snapshot.source(SourceId::new(2)).is_none());
    assert!(snapshot.tab(hidden).is_none() && snapshot.tab_of(run).is_none());
    let tabs: Vec<_> = snapshot.tabs().iter().map(|tab| tab.id).collect();
    assert_eq!(tabs, [seen]);
    // The human looks at the other one, and that is nobody's business.
    assert_eq!(desk.layout().on_top(Side::Left), Some(hidden));
    assert!(snapshot.in_front().is_empty());
}

#[test]
fn whoever_is_paused_stopped_or_not_connected_finds_nothing() {
    let with_tab = || {
        let mut desk = Desk::with_agent();
        desk.open("SELECT 1");
        assert!(!is_empty(&desk.snapshot()));
        desk
    };
    let mut paused = with_tab();
    paused.human(Command::PauseAgents { pause: true }).unwrap();
    assert!(is_empty(&paused.snapshot()));
    assert_eq!(paused.snapshot().state(), AgentsState::Paused);
    // It has to be known, or it would hear that it is a stranger.
    assert!(paused.snapshot().client(CLIENT).is_some());

    let mut stopped = with_tab();
    let failed = StorageState::NotSaved(StoreError::DiskFull);
    stopped
        .system(Command::AgentStorageChanged(failed))
        .unwrap();
    assert!(is_empty(&stopped.snapshot()));

    let mut alone = with_tab();
    alone
        .human(Command::ClientRevoked { client: CLIENT })
        .unwrap();
    assert!(is_empty(&alone.snapshot()));
    assert_eq!(alone.snapshot().client_with(&client().token), None);
}

#[test]
fn what_the_human_hides_is_held_back_with_its_reason() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.started(tab);
    assert!(work(&desk, tab).is_ok());
    desk.human(Command::SetSharing {
        source: ONE,
        shares_work: false,
    })
    .unwrap();
    assert_eq!(work(&desk, tab).err(), Some(Reason::WorkIsHidden));
    // Whoever asks for the rows hears the same.
    let snapshot = desk.snapshot();
    assert_eq!(snapshot.tab_of(run).unwrap().id, tab);
    assert!(snapshot.source(ONE).is_some());
}

/// One of them could be a copy of a masked one.
#[test]
fn nothing_is_shared_before_the_columns_are_known() {
    let mut desk = Desk::with(Stored {
        agents: Ok(agents(AgentMode::Draft)),
        ..vec![source(1)].into()
    });
    let tab = desk.open("SELECT 1");
    assert_eq!(work(&desk, tab).err(), Some(Reason::ColumnsNotKnown));
    assert!(desk.snapshot().source(ONE).unwrap().masked.is_none());
    desk.columns_are_known(ONE, vec![]);
    assert!(work(&desk, tab).is_ok());
}

#[test]
fn the_side_with_the_focus_comes_first() {
    let mut desk = Desk::with_agent();
    let (left, right) = (desk.open("SELECT 1"), desk.open("SELECT 2"));
    desk.human(Command::MoveTab {
        tab: right,
        side: Side::Right,
        index: 0,
    })
    .unwrap();
    assert_eq!(desk.snapshot().in_front(), [right, left]);
}

// ------------------------------------------------------------ what the human looks at

#[test]
fn agents_see_what_is_selected_and_on_the_screen() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    let visible = VisibleRows {
        run,
        cells: Cells::new([4, 2, 9], 0..3, 10_000),
    };
    let marked = Cells::new([2], [1], 1);
    let text = text_selection(&desk, tab, 0, 6);
    for command in [
        text,
        select(
            tab,
            Selection::Cells {
                run,
                cells: Some(marked.clone()),
            },
        ),
        Command::ViewportChanged {
            tab,
            visible: Some(visible.clone()),
        },
    ] {
        let applied = desk.human(command).unwrap();
        assert_eq!((applied.events, applied.effects), (vec![], vec![]));
    }
    let look = work(&desk, tab).unwrap().look.unwrap();
    let text = Some((Revision::FIRST, TextRange::new(0, 6)));
    let expected = Look {
        text,
        visible: Some(visible),
        cells: Some((run, marked)),
    };
    assert_eq!(*look, expected);
    assert_eq!(expected.visible.unwrap().cells.rows(), [4, 2, 9]);
}

#[test]
fn nobody_keeps_more_cells_than_an_agent_is_ever_sent() {
    let cells = Cells::new(0..1_000_000, 0..5_000, 1_000_000);
    assert_eq!(cells.rows().len(), Cells::MOST);
    assert_eq!(cells.columns().len(), Cells::MOST);
    assert_eq!(cells.all_rows, 1_000_000);
}

#[test]
fn a_place_in_an_old_text_or_an_old_result_is_forgotten() {
    let mut desk = Desk::with_agent();
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    let visible = Some(VisibleRows {
        run,
        cells: Cells::new(0..3, 0..1, 3),
    });
    let selected = text_selection(&desk, tab, 0, 6);
    desk.human(selected.clone()).unwrap();
    desk.human(Command::ViewportChanged {
        tab,
        visible: visible.clone(),
    })
    .unwrap();

    desk.human(edit_tab(tab, Revision::FIRST, vec![edit(0, 0, "-")]))
        .unwrap();
    let look = Look::clone(desk.look(tab).unwrap());
    assert_eq!((look.text, &look.visible), (None, &visible));
    let old = desk.human(selected);
    assert!(matches!(old, Err(Rejection::OldRevision { .. })));

    let next = desk.started(tab);
    assert_eq!(desk.look(tab), None);
    let old = desk.human(Command::ViewportChanged { tab, visible });
    assert_eq!(old, Err(Rejection::UnknownRun));
    desk.report(next, Progress::Rows(tally(1))).unwrap();

    let outside = text_selection(&desk, tab, 0, 900);
    assert_eq!(desk.human(outside), Err(Rejection::OutsideText));
    let again = text_selection(&desk, tab, 0, 1);
    desk.human(again).unwrap();
    desk.human(Command::CloseTab { tab }).unwrap();
    assert_eq!(desk.look(tab), None);
}

// ------------------------------------------------------------ what it costs

#[test]
fn what_has_not_changed_is_the_same_in_the_next_one() {
    let mut desk = Desk::with_agent();
    let (one, other) = (desk.open("SELECT 1"), desk.open("SELECT 2"));
    desk.started(other);
    let select = text_selection(&desk, other, 0, 1);
    desk.human(select).unwrap();
    let before = desk.snapshot();
    desk.human(edit_tab(one, Revision::FIRST, vec![edit(0, 0, "-")]))
        .unwrap();
    let after = desk.snapshot();

    let work = |snapshot: &Snapshot, tab| snapshot.tab(tab).unwrap().work.clone().unwrap();
    let (old, new) = (work(&before, other), work(&after, other));
    assert!(Arc::ptr_eq(&old.tab, &new.tab));
    assert!(Arc::ptr_eq(&old.run.unwrap(), &new.run.unwrap()));
    assert!(Arc::ptr_eq(&old.look.unwrap(), &new.look.unwrap()));
    let source = |snapshot: &Snapshot| {
        let source = snapshot.source(ONE).unwrap();
        (source.policy.clone(), source.masked.clone().unwrap())
    };
    let (old, new) = (source(&before), source(&after));
    assert!(Arc::ptr_eq(&old.0, &new.0) && Arc::ptr_eq(&old.1, &new.1));
    // And the old one still says what it said.
    assert_eq!(work(&before, one).tab.text.to_string(), "SELECT 1");
    assert_eq!(work(&after, one).tab.text.to_string(), "-SELECT 1");
}

/// Made after every key, so it must not matter how long the texts are. `cargo test -- --nocapture` shows the times.
#[test]
fn sixty_tabs_with_a_megabyte_in_one_cost_no_time() {
    let mut desk = Desk::with_agent();
    let line = "SELECT 'x'; -- đối soát\n";
    let long = line.repeat((1 << 20) / line.len());
    for at in 0..60 {
        let tab = desk.open(if at == 0 { &long } else { "SELECT 1" });
        desk.started(tab);
    }
    assert_eq!(desk.snapshot().tabs().len(), 60);
    let time = |run: &mut dyn FnMut()| {
        let took = (0..200).map(|_| {
            let start = Instant::now();
            run();
            start.elapsed()
        });
        let mut took: Vec<_> = took.collect();
        took.sort();
        took[took.len() / 2]
    };
    let snapshot = time(&mut || drop(std::hint::black_box(desk.snapshot())));
    println!("a snapshot of 60 tabs, one of 1 MB: {snapshot:?}");
    // A hundred times what it takes here. It fails when somebody copies the text: that takes longer than this.
    assert!(snapshot.as_micros() < 5_000, "{snapshot:?}");
}

/// Agents are answered on other threads.
#[test]
fn it_can_be_read_without_the_thread_that_made_it() {
    fn on_any_thread<T: Send + Sync + 'static>(_: &T) {}
    let mut workspace = Workspace::new(Stored {
        agents: Ok(agents(AgentMode::Draft)),
        ..vec![source(1)].into()
    });
    let snapshot = workspace.snapshot();
    on_any_thread(&snapshot);
    let now = Timestamp::from_micros(0);
    let open = Envelope::new(CommandId::new(50), Actor::Human, now, open_tab("SELECT 1"));
    workspace.apply(open, &nobody_asks()).unwrap();
    let there = std::thread::spawn(move || snapshot.tabs().len()).join();
    assert_eq!(there.unwrap(), 0);
    assert_eq!(workspace.snapshot().tabs().len(), 1);
}
