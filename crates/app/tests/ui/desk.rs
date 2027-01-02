//! The link between the interface, the workspace and the runtime.

use crate::support::{Given, Opened};
use gpui_kit::TestAppContext;
use std::{cell::RefCell, rc::Rc};
use tandem_app::desk::{AT_ONCE, PAUSE};
use tandem_core::{
    Command, Event, Extent, Reason, Rejection, Reply, Revision, RunEnd, RunLimits, RunState,
    RunTarget, SourceId, TabId,
};
use tandem_runtime::{AgentError, new_token};
use tandem_testkit::script;

fn open_tab(opened: &Opened, text: &str, cx: &mut TestAppContext) -> TabId {
    let command = Command::OpenTab {
        source: SourceId::new(1),
        title: None,
        text: text.into(),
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

#[gpui_kit::test]
fn what_comes_of_a_command_is_applied_and_told(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.connector.on("SELECT 1", script().rows(3));
    let tab = open_tab(&opened, "SELECT 1", cx);
    let events = heard(&opened, cx);
    let Ok(Reply::RunStarted(run)) = opened.send(cx, run(tab)) else {
        panic!("the run was refused");
    };
    assert_eq!(*events.borrow(), [Event::RunChanged { run, tab }]);
    opened.settle(cx);
    assert!(events.borrow().len() > 1, "nobody heard of the end");
    opened.desk.read_with(cx, |desk, _| {
        let run = desk.workspace().run(run).unwrap();
        let all = RunState::Finished(RunEnd::Succeeded(Extent::All));
        assert_eq!((&run.state, run.tally.rows), (&all, 3));
    });
}

/// Everything that an agent may see goes out through there, and nothing in this window shows that it does.
#[gpui_kit::test]
fn agents_see_each_change_at_once(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    let view = opened
        .desk
        .read_with(cx, |desk, _| desk.runtime().agent_view());
    let (token, hash) = new_token().unwrap();
    let stranger = Err(AgentError::from(Reason::UnknownClient));
    assert_eq!(view.identify(&token), stranger, "from the start on");
    let add = Command::AddClient {
        name: "an agent".into(),
        token: hash,
    };
    let Ok(Reply::ClientAdded(client)) = opened.send(cx, add) else {
        panic!("it was not added");
    };
    assert_eq!(view.identify(&token).unwrap().client(), client);
    opened.send(cx, Command::ClientRevoked { client }).unwrap();
    assert_eq!(view.identify(&token), stranger);
}

#[gpui_kit::test]
fn many_answers_leave_room_for_a_key_press(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    let count = AT_ONCE * 2 + 10;
    for _ in 0..count {
        // Without a statement, all that comes back from a run is its end.
        let tab = open_tab(&opened, "", cx);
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
