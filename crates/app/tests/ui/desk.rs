//! The link between the interface, the workspace and the runtime.

use crate::support::{Given, Opened};
use gpui_kit::TestAppContext;
use std::{cell::RefCell, rc::Rc};
use tandem_app::desk::{AT_ONCE, PAUSE};
use tandem_core::{
    Command, Event, Rejection, Reply, Revision, RunEnd, RunError, RunLimits, RunState, RunTarget,
    SourceId, TabId,
};

fn open_tab(opened: &Opened, cx: &mut TestAppContext) -> TabId {
    let command = Command::OpenTab {
        source: SourceId::new(1),
        title: None,
        text: "SELECT 1".into(),
    };
    match opened.send(cx, command) {
        Ok(Reply::TabOpened { tab, .. }) => tab,
        other => panic!("{other:?}"),
    }
}

fn run(tab: TabId) -> Command {
    Command::RunTab {
        tab,
        revision: Revision::FIRST,
        target: RunTarget::All,
        limits: RunLimits::default(),
        reason: None,
    }
}

#[gpui_kit::test]
fn a_refusal_comes_back_at_once_and_tells_nobody(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    let events = heard(&opened, cx);
    let missing = TabId::new(7);
    assert_eq!(opened.send(cx, run(missing)), Err(Rejection::UnknownTab));
    opened.settle(cx);
    assert!(events.borrow().is_empty());
}

/// Runs are built in T107. Until then each of them ends with a fault, and that comes back as any other end does.
#[gpui_kit::test]
fn what_comes_of_a_command_is_applied_and_told(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    let tab = open_tab(&opened, cx);
    let events = heard(&opened, cx);
    let Ok(Reply::RunStarted(run)) = opened.send(cx, run(tab)) else {
        panic!("the run was refused");
    };
    assert_eq!(*events.borrow(), [Event::RunChanged { run, tab }]);
    opened.settle(cx);
    assert!(events.borrow().len() > 1, "nobody heard of the end");
    opened.desk.read_with(cx, |desk, _| {
        let state = &desk.workspace().run(run).unwrap().state;
        assert!(matches!(
            state,
            RunState::Finished(RunEnd::Failed(RunError::Broken))
        ));
    });
}

#[gpui_kit::test]
fn many_answers_leave_room_for_a_key_press(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    let count = AT_ONCE * 2 + 10;
    for _ in 0..count {
        let tab = open_tab(&opened, cx);
        opened.send(cx, run(tab)).unwrap();
    }
    opened.settle(cx);
    assert_eq!(finished(&opened, cx), AT_ONCE);
    opened.pass(cx, PAUSE);
    assert_eq!(finished(&opened, cx), AT_ONCE * 2);
    opened.pass(cx, PAUSE);
    assert_eq!(finished(&opened, cx), count);
}

fn finished(opened: &Opened, cx: &mut TestAppContext) -> usize {
    opened.desk.read_with(cx, |desk, _| {
        let workspace = desk.workspace();
        let runs = workspace
            .tabs()
            .iter()
            .filter_map(|tab| workspace.run(tab.run?));
        runs.filter(|run| matches!(run.state, RunState::Finished(_)))
            .count()
    })
}

/// Everything that a screen would hear from now on.
fn heard(opened: &Opened, cx: &mut TestAppContext) -> Rc<RefCell<Vec<Event>>> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let told = events.clone();
    cx.update(|cx| {
        cx.subscribe(&opened.desk, move |_, event, _| {
            told.borrow_mut().push(*event)
        })
        .detach();
    });
    events
}
