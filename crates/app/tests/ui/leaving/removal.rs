//! A source that is being removed while somebody quits. Until the keychain and the disk have answered, the next start has it
//! again.

use super::{SAVED_AFTER, asks};
use crate::{
    support::{Opened, config},
    tabs::{click, press, says, there, three},
};
use gpui_kit::TestAppContext;
use std::time::Duration;
use tandem_core::{
    AgentMode, Command, Environment, Reply, Secret, SourceConfig, SourceId, SourceStore, Stored,
    TokenHash, Workspace,
};

/// Longer than anybody waits for the question.
const ASKED_AFTER: Duration = Duration::from_millis(301);
const TITLE: &str = "“customers” is not removed yet";

/// An agent sees it, and its password is in the keychain. The disk has all of that.
fn with_a_source(cx: &mut TestAppContext) -> (Opened, SourceId) {
    let opened = three().open(cx);
    let client = Command::AddClient {
        name: "Claude Code".into(),
        token: TokenHash::new([7; 32]),
    };
    opened.send(cx, client).unwrap();
    let add = Command::AddSource {
        name: "customers".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config("localhost")),
        password: Some(Secret::new("abc")),
        group: None,
    };
    let Ok(Reply::SourceAdded(source)) = opened.send(cx, add) else {
        panic!("it was not added");
    };
    opened.pass(cx, SAVED_AFTER);
    let open = Command::SetAgentMode {
        source,
        mode: AgentMode::Draft,
        for_production: false,
    };
    opened.send(cx, open).unwrap();
    opened.pass(cx, SAVED_AFTER);
    assert!(opened.store.has_password(source, "abc"));
    assert_eq!(mode_after_a_start(&opened, source), Some(AgentMode::Draft));
    (opened, source)
}

fn remove(source: SourceId) -> Command {
    Command::RemoveSource {
        source,
        leave_password: false,
    }
}

/// `None` if the source is not there any more.
fn mode_after_a_start(opened: &Opened, source: SourceId) -> Option<AgentMode> {
    let next = Workspace::new(Stored {
        agents: Ok(opened.store.agents_saved()),
        ..Stored::from(opened.store.sources().unwrap())
    });
    next.source(source)?;
    Some(next.agent_mode(source))
}

/// The keychain asks the human, and somebody quits meanwhile.
fn quit_while_it_is_removed(opened: &Opened, source: SourceId, cx: &mut TestAppContext) {
    opened.store.keychain_gate.close_after(0);
    opened.send(cx, remove(source)).unwrap();
    opened.begin(20);
    press(opened, &["ctrl-q"], cx);
    opened.until(cx, "the rules are saved", |_| {
        mode_after_a_start(opened, source) == Some(AgentMode::Off)
    });
    opened.begin(20);
    cx.run_until_parked();
    assert!(opened.is_open(cx));
    assert_eq!(asks(opened, cx), None, "most are faster");
    cx.executor().advance_clock(ASKED_AFTER);
    cx.run_until_parked();
    assert_eq!(asks(opened, cx).as_deref(), Some(TITLE));
}

#[gpui_kit::test]
fn a_source_that_is_being_removed_asks_until_it_is_gone(cx: &mut TestAppContext) {
    let (opened, source) = with_a_source(cx);
    opened.without_runtime(cx, |cx, opened| {
        quit_while_it_is_removed(opened, source, cx);
        assert!(!there(opened, "quit-try-again", cx), "it is still trying");
        let why = says(opened, "quit-why", cx).unwrap();
        assert!(why.contains("keychain"), "{why}");
        press(opened, &["escape"], cx);
        assert!(opened.is_open(cx));
        press(opened, &["ctrl-q"], cx);
        cx.executor().advance_clock(ASKED_AFTER);
        cx.run_until_parked();
        assert_eq!(asks(opened, cx).as_deref(), Some(TITLE));
        opened.store.keychain_gate.open();
    });
    opened.settle(cx);
    assert!(!opened.is_open(cx));
    assert_eq!(mode_after_a_start(&opened, source), None);
    assert!(!opened.store.has_any_password(source));
}

/// Also after a crash.
#[gpui_kit::test]
fn whoever_does_not_wait_finds_it_again_and_closed_to_agents(cx: &mut TestAppContext) {
    let (opened, source) = with_a_source(cx);
    opened.without_runtime(cx, |cx, opened| {
        quit_while_it_is_removed(opened, source, cx);
        click(opened, "quit-all-the-same", cx);
        assert!(!opened.is_open(cx));
        assert_eq!(mode_after_a_start(opened, source), Some(AgentMode::Off));
        opened.store.keychain_gate.open();
    });
}

/// The window would go as if the source had gone too.
#[gpui_kit::test]
fn a_removal_that_fails_after_all_is_said_before_the_window_goes(cx: &mut TestAppContext) {
    let (opened, source) = with_a_source(cx);
    opened.without_runtime(cx, |cx, opened| {
        quit_while_it_is_removed(opened, source, cx);
        opened.store.lock_keychain(true);
        opened.store.keychain_gate.open();
    });
    opened.settle(cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("“customers” was not removed"));
    assert!(
        !there(&opened, "quit-then", cx),
        "there is nothing to wait for"
    );
    press(&opened, &["escape", "ctrl-q"], cx);
    assert!(!opened.is_open(cx), "they know it by now");
    assert_eq!(mode_after_a_start(&opened, source), Some(AgentMode::Off));
}

#[gpui_kit::test]
fn a_removal_that_ends_at_once_asks_nobody(cx: &mut TestAppContext) {
    let (opened, source) = with_a_source(cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.send(cx, remove(source)).unwrap();
        press(opened, &["ctrl-q"], cx);
        assert!(opened.is_open(cx));
        assert_eq!(asks(opened, cx), None);
    });
    opened.settle(cx);
    assert!(!opened.is_open(cx));
    assert_eq!(mode_after_a_start(&opened, source), None);
}

/// The disk takes neither the removal nor that it is closed.
#[gpui_kit::test]
fn on_a_full_disk_the_question_says_what_agents_could_see_again(cx: &mut TestAppContext) {
    let (opened, source) = with_a_source(cx);
    opened.store.fill_disk(true);
    opened.without_runtime(cx, |cx, opened| {
        opened.send(cx, remove(source)).unwrap();
        press(opened, &["ctrl-q"], cx);
    });
    opened.settle(cx);
    let title = asks(&opened, cx);
    let expected = "What you decided about “customers” and 1 more are not saved";
    assert_eq!(title.as_deref(), Some(expected));
    let rows = [0, 1].map(|at: usize| says(&opened, ("quit-decided", at), cx).unwrap());
    assert!(
        rows[0].starts_with("Agents see less of customers."),
        "{rows:?}"
    );
    assert!(
        rows[1].starts_with("“customers” was not removed."),
        "{rows:?}"
    );
    click(&opened, "quit-all-the-same", cx);
    assert_eq!(mode_after_a_start(&opened, source), Some(AgentMode::Draft));
}
