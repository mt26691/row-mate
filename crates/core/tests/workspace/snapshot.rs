//! What agents can see of the workspace: everything that they may, shared and not copied, and no trace of the rest.

use std::sync::Arc;
use std::time::Instant;

use tandem_core::*;

use crate::desk::{
    CLIENT, Desk, agent, agents, client, edit, edit_tab, nobody_asks, open_tab, source, tally,
};

const ONE: SourceId = SourceId::new(1);

fn work(desk: &Desk, tab: TabId) -> Result<SharedWork, Reason> {
    let snapshot = desk.snapshot();
    let tab = snapshot.tab(CLIENT, tab).expect("it is not there");
    tab.work.clone()
}

fn is_empty(snapshot: &Snapshot) -> bool {
    snapshot.sources().is_empty() && tabs(snapshot).is_empty() && snapshot.in_front().is_empty()
}

fn tabs(snapshot: &Snapshot) -> Vec<TabId> {
    snapshot.tabs(CLIENT).map(|tab| tab.id).collect()
}

/// Why this agent does not get a tab.
fn no_tab(desk: &Desk, client: ClientId, tab: TabId) -> Option<Reason> {
    desk.snapshot().tab(client, tab).err()
}

fn no_run(desk: &Desk, client: ClientId, run: RunId) -> Option<Reason> {
    desk.snapshot().run(client, run).err()
}

/// Runs it to the end.
fn ran(desk: &mut Desk, tab: TabId) -> RunId {
    let run = desk.started(tab);
    desk.finish(run, RunEnd::Cancelled(CancelReason::ByHuman), tally(0))
        .unwrap();
    run
}

fn share(desk: &mut Desk, shares_work: bool) {
    desk.human(Command::SetSharing {
        source: ONE,
        shares_work,
    })
    .unwrap();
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
    let run = ran(&mut desk, hidden);

    let snapshot = desk.snapshot();
    assert_eq!(snapshot.sources().len(), 1);
    assert_eq!(snapshot.source(ONE).unwrap().id(), ONE);
    assert!(snapshot.source(SourceId::new(2)).is_none());
    assert_eq!(no_tab(&desk, CLIENT, hidden), Some(Reason::NoSuchThing));
    assert_eq!(no_run(&desk, CLIENT, run), Some(Reason::NoSuchThing));
    assert_eq!(tabs(&snapshot), [seen]);
    // The human looks at the other one, and that is nobody's business.
    assert_eq!(desk.layout().on_top(Side::Left), Some(hidden));
    assert!(snapshot.in_front().is_empty());
    // Not even when it is gone, or when it has run something else.
    desk.started(hidden);
    assert_eq!(no_run(&desk, CLIENT, run), Some(Reason::NoSuchThing));
    desk.human(Command::CloseTab { tab: hidden }).unwrap();
    assert_eq!(no_run(&desk, CLIENT, run), Some(Reason::NoSuchThing));
    assert_eq!(no_tab(&desk, CLIENT, hidden), Some(Reason::NoSuchThing));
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

/// The source says that there is something which it does not show. How much, or which, is the human's own.
#[test]
fn what_the_human_does_not_share_has_no_number_either() {
    let mut desk = Desk::with_agent();
    let (tab, gone) = (desk.open("SELECT 1"), desk.open("SELECT 2"));
    let (old, other) = (ran(&mut desk, tab), ran(&mut desk, gone));
    let run = ran(&mut desk, tab);
    desk.human(Command::CloseTab { tab: gone }).unwrap();
    let hidden = |desk: &Desk| {
        let no_tabs = [tab, gone].map(|tab| no_tab(desk, CLIENT, tab));
        let no_runs = [run, old, other].map(|run| no_run(desk, CLIENT, run));
        (no_tabs, no_runs)
    };
    use Reason::{NoSuchThing, OlderRun, TabClosed};
    let seen = (
        [None, Some(TabClosed)],
        [None, Some(OlderRun), Some(TabClosed)],
    );
    assert_eq!(hidden(&desk), seen);

    share(&mut desk, false);
    let nothing = || Some(NoSuchThing);
    let as_if_there_were_none = ([nothing(), nothing()], [nothing(), nothing(), nothing()]);
    assert_eq!(hidden(&desk), as_if_there_were_none);
    let snapshot = desk.snapshot();
    assert!(tabs(&snapshot).is_empty() && snapshot.in_front().is_empty());
    assert!(!snapshot.source(ONE).unwrap().shares_work());
    let shown = format!("{snapshot:?}");
    let tabs = [tab, gone].map(|tab| format!("{tab:?}"));
    let runs = [run, old, other].map(|run| format!("{run:?}"));
    for id in tabs.iter().chain(&runs) {
        assert!(!shown.contains(id), "{id} is in {shown}");
    }

    share(&mut desk, true);
    assert_eq!(hidden(&desk), seen);
}

#[test]
fn an_agent_sees_its_own_tab_also_where_the_human_shares_nothing() {
    let mut desk = Desk::with_agent();
    let another = desk.human(Command::AddClient {
        name: "another".into(),
        token: TokenHash::new([1; 32]),
    });
    let Reply::ClientAdded(another) = another.unwrap().reply else {
        panic!("nobody was added")
    };
    desk.open("SELECT 1");
    let opened = desk.send(agent(), open_tab("SELECT 2")).unwrap();
    let Reply::TabOpened { tab, .. } = opened.reply else {
        panic!("{opened:?}")
    };
    desk.human(Command::MoveTab {
        tab,
        side: Side::Right,
        index: 0,
    })
    .unwrap();
    let selected = text_selection(&desk, tab, 0, 6);
    desk.human(selected).unwrap();
    assert!(work(&desk, tab).unwrap().look.is_some());
    assert_eq!(desk.snapshot().in_front().first(), Some(&tab));
    let run = ran(&mut desk, tab);
    let selected = text_selection(&desk, tab, 0, 6);
    desk.human(selected).unwrap();

    share(&mut desk, false);
    assert_eq!(tabs(&desk.snapshot()), [tab]);
    assert_eq!(no_tab(&desk, another, tab), Some(Reason::NoSuchThing));
    // What the human did in it is the human's: that they look at it, what they have selected, and what they have run.
    let own = work(&desk, tab).unwrap();
    assert_eq!(own.tab.text.to_string(), "SELECT 2");
    assert!(own.look.is_none() && own.run.is_none() && own.tab.run.is_none());
    assert!(desk.snapshot().in_front().is_empty());
    assert_eq!(no_run(&desk, CLIENT, run), Some(Reason::NoSuchThing));
    desk.started(tab);
    assert_eq!(no_run(&desk, CLIENT, run), Some(Reason::NoSuchThing));

    // A copy is made by the human.
    let copy = desk.human(Command::DuplicateTab { tab }).unwrap();
    let Reply::TabOpened { tab: copy, .. } = copy.reply else {
        panic!("{copy:?}")
    };
    assert_eq!(no_tab(&desk, CLIENT, copy), Some(Reason::NoSuchThing));
    desk.human(Command::CloseTab { tab }).unwrap();
    assert_eq!(no_tab(&desk, CLIENT, tab), Some(Reason::TabClosed));
    assert_eq!(no_tab(&desk, another, tab), Some(Reason::NoSuchThing));
    let reopened = desk.human(Command::ReopenTab { tab }).unwrap();
    assert!(matches!(reopened.reply, Reply::TabOpened { .. }));
    assert!(work(&desk, tab).is_ok());

    desk.human(Command::ClientRevoked { client: CLIENT })
        .unwrap();
    assert!(tabs(&desk.snapshot()).is_empty());
}

/// It can have a value of a row in it, so it waits for the same check as the rows.
#[test]
fn what_the_server_said_is_shared_after_the_check_and_not_before() {
    let mut desk = Desk::with(Stored {
        agents: Ok(agents(AgentMode::Draft)),
        ..vec![source(1)].into()
    });
    desk.columns_are_known(ONE, vec![]);
    let tab = desk.open("SELECT 1");
    let run = desk.started(tab);
    let failed = || RunEnd::Failed(RunError::ConnectionLost);
    desk.finish(run, failed(), tally(0)).unwrap();
    let said = |desk: &Desk, run| {
        let snapshot = desk.snapshot();
        let (_, run) = snapshot.run(CLIENT, run).unwrap();
        assert_eq!(run.state(), SharedState::Failed);
        run.error().map(|error| error.cloned())
    };
    assert_eq!(said(&desk, run), Err(Reason::BeingChecked));
    desk.checked(run).unwrap();
    assert_eq!(said(&desk, run), Ok(Some(RunError::ConnectionLost)));
    // The rows can go, and the message stays.
    desk.system(Command::ResultEvicted { run }).unwrap();
    assert_eq!(said(&desk, run), Ok(Some(RunError::ConnectionLost)));

    let run = desk.started(tab);
    let order = desk.order(run).unwrap();
    let facts = None;
    desk.finish(run, failed(), tally(0)).unwrap();
    desk.system(Command::ResultChecked { run, order, facts })
        .unwrap();
    assert_eq!(said(&desk, run), Err(Reason::CheckFailed));

    desk.set_mode(1, AgentMode::Off).unwrap();
    let run = desk.started(tab);
    desk.finish(run, failed(), tally(0)).unwrap();
    desk.set_mode(1, AgentMode::Draft).unwrap();
    desk.columns_are_known(ONE, vec![]);
    assert_eq!(said(&desk, run), Err(Reason::LoadedBefore));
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

    let work = |snapshot: &Snapshot, tab| {
        let tab = snapshot.tab(CLIENT, tab).unwrap();
        tab.work.clone().unwrap()
    };
    let (old, new) = (work(&before, other), work(&after, other));
    assert!(Arc::ptr_eq(&old.tab, &new.tab));
    let (old_run, new_run) = (old.run.unwrap(), new.run.unwrap());
    assert!(std::ptr::eq(old_run.text(), new_run.text()));
    assert!(Arc::ptr_eq(&old.look.unwrap(), &new.look.unwrap()));
    let source = |snapshot: &Snapshot| {
        let source = snapshot.source(ONE).unwrap();
        (source.masks().clone(), source.masked.clone().unwrap())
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
    for _ in 0..58 {
        let tab = desk.open("SELECT 1");
        desk.started(tab);
    }
    let (_, short) = (desk.open(&long), desk.open("SELECT 1"));
    assert_eq!(tabs(&desk.snapshot()).len(), 60);
    for _ in 0..1_000 {
        ran(&mut desk, short);
    }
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
    println!("a snapshot of 60 tabs, one of 1 MB, and 1,000 older runs: {snapshot:?}");
    // Many times what it takes here. It fails when somebody copies the text: that takes longer than this.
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
    let there = std::thread::spawn(move || tabs(&snapshot).len()).join();
    assert_eq!(there.unwrap(), 0);
    assert_eq!(tabs(&workspace.snapshot()).len(), 1);
}
