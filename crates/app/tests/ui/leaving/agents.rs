//! What the human has decided about agents and the disk did not take: the line that says so, and the question before quitting.

use super::{AGAIN, SAVED_AFTER, asks, type_into};
use crate::{
    support::{Given, Opened, has_focus},
    tabs::{FIRST, click, press, says, there, three},
};
use gpui_kit::{TestAppContext, component::WindowExt};
use std::time::Duration;
use tandem_app::{commands::window::Quit, strings::storage as text};
use tandem_core::{
    AgentMode, ClientId, ColumnRef, Command, MaskWish, RelationRef, Reply, SourceId, TokenHash,
};

const ONE: SourceId = SourceId::new(1);
/// Longer than anybody waits for the question.
const ASKED_AFTER: Duration = Duration::from_millis(301);

/// Three tabs, and an agent that is connected and sees the first source. All of it is on the disk.
fn with_agent(cx: &mut TestAppContext) -> (Opened, ClientId) {
    let opened = three().open(cx);
    let add = Command::AddClient {
        name: "Claude Code".into(),
        token: TokenHash::new([7; 32]),
    };
    let Ok(Reply::ClientAdded(client)) = opened.send(cx, add) else {
        panic!("it was not added");
    };
    opened.send(cx, mode(AgentMode::Draft)).unwrap();
    opened.pass(cx, SAVED_AFTER);
    assert!(opened.store.agents_saved().clients.contains_key(&client));
    (opened, client)
}

fn mode(mode: AgentMode) -> Command {
    Command::SetAgentMode {
        source: ONE,
        mode,
        for_production: false,
    }
}

fn change(client: ClientId, name: &str, token: Option<u8>) -> Command {
    Command::ChangeClient {
        client,
        name: name.into(),
        token: token.map(|byte| TokenHash::new([byte; 32])),
    }
}

fn on_a_full_disk(decide: impl FnOnce(ClientId) -> Command, cx: &mut TestAppContext) -> Opened {
    let (opened, client) = with_agent(cx);
    opened.store.fill_disk(true);
    opened.send(cx, decide(client)).unwrap();
    opened.settle(cx);
    opened
}

fn revoked_on_a_full_disk(cx: &mut TestAppContext) -> Opened {
    on_a_full_disk(|client| Command::ClientRevoked { client }, cx)
}

fn line(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    says(opened, "storage-says", cx)
}

fn decided(opened: &Opened, at: usize, cx: &mut TestAppContext) -> Option<String> {
    there(opened, ("quit-decided", at), cx)
        .then(|| says(opened, ("quit-decided", at), cx))
        .flatten()
}

#[gpui_kit::test]
fn a_revoked_agent_that_could_come_back_is_named_until_it_cannot(cx: &mut TestAppContext) {
    let opened = revoked_on_a_full_disk(cx);
    let expected = "Claude Code is revoked, but this could not be saved. The disk is full. After the next start this \
                    agent could connect again.";
    assert_eq!(line(&opened, cx).as_deref(), Some(expected));
    click(&opened, "storage-again", cx);
    opened.settle(cx);
    let still = line(&opened, cx).unwrap();
    assert!(
        still.contains("but this still could not be saved."),
        "{still}"
    );

    // The same disk has the tabs.
    press(&opened, &["ctrl-end", "x"], cx);
    opened.pass(cx, Duration::from_secs(1));
    let both = line(&opened, cx).unwrap();
    assert!(both.starts_with("Claude Code is revoked"), "{both}");
    assert!(both.ends_with(text::TABS_NEITHER), "{both}");

    opened.store.fill_disk(false);
    opened.pass(cx, AGAIN);
    opened.pass(cx, AGAIN);
    assert!(!there(&opened, "storage", cx));
    assert!(opened.store.agents_saved().clients.is_empty());
}

/// The disk refuses the tabs and has not answered about the agent.
#[gpui_kit::test]
fn an_error_about_the_tabs_says_nothing_about_agents(cx: &mut TestAppContext) {
    let (opened, client) = with_agent(cx);
    opened.store.leave_room_for(0);
    press(&opened, &["ctrl-end", "x"], cx);
    opened.pass(cx, Duration::from_secs(1));
    let tabs = line(&opened, cx).unwrap();
    assert!(tabs.starts_with(text::NOT_SAVED), "{tabs}");
    opened.store.agents_gate.close_after(0);
    opened.without_runtime(cx, |cx, opened| {
        opened.send(cx, Command::ClientRevoked { client }).unwrap();
        opened.begin(20);
        cx.run_until_parked();
        assert_eq!(line(opened, cx).as_deref(), Some(&*tabs));
        press(opened, &["ctrl-q"], cx);
        opened.begin(20);
        cx.executor().advance_clock(ASKED_AFTER);
        cx.run_until_parked();
        let title = asks(opened, cx);
        let expected = "Saving what you decided about “Claude Code” and 1 more…";
        assert_eq!(title.as_deref(), Some(expected));
        let why = says(opened, "quit-why", cx).unwrap();
        assert!(why.starts_with(text::DISK_IS_SLOW), "{why}");
        press(opened, &["escape"], cx);
        opened.store.agents_gate.open();
    });
    opened.settle(cx);
    assert!(opened.store.agents_saved().clients.is_empty());
    assert_eq!(line(&opened, cx).as_deref(), Some(&*tabs));
}

/// The disk never had what they have taken back.
#[gpui_kit::test]
fn whoever_changes_their_mind_on_a_full_disk_is_asked_nothing(cx: &mut TestAppContext) {
    let (opened, client) = with_agent(cx);
    opened.store.fill_disk(true);
    for command in [
        Command::PauseAgents { pause: true },
        Command::PauseAgents { pause: false },
        change(client, "another", None),
        change(client, "Claude Code", None),
    ] {
        opened.send(cx, command).unwrap();
        opened.settle(cx);
    }
    assert_eq!(line(&opened, cx), None);
    press(&opened, &["ctrl-q"], cx);
    assert!(!opened.is_open(cx));
}

#[gpui_kit::test]
fn each_decision_is_named_in_the_line_and_in_the_question(cx: &mut TestAppContext) {
    let mask = || Command::SetMasks {
        source: ONE,
        columns: vec![(
            ColumnRef {
                relation: RelationRef {
                    number: Some(1),
                    schema: None,
                    name: "orders".into(),
                },
                number: Some(1),
                name: "note".into(),
            },
            MaskWish::Mask,
        )],
        seen: vec![],
    };
    let add = || Command::AddClient {
        name: "Codex".into(),
        token: TokenHash::new([9; 32]),
    };
    let about = |name: &str| format!("What you decided about “{name}” is not saved");
    let commands = |client| {
        [
            (
                change(client, "Claude Code", Some(8)),
                "Claude Code has a new token",
                about("Claude Code"),
                "After the next start the old one would work again.",
            ),
            (
                Command::PauseAgents { pause: true },
                "Agents are paused",
                "What you decided about agents is not saved".to_owned(),
                "After the next start they could go on.",
            ),
            (
                mode(AgentMode::Off),
                "Agents see less of orders-dev",
                about("orders-dev"),
                "After the next start they could see as much as before.",
            ),
            (
                mask(),
                "Agents see less of orders-dev",
                about("orders-dev"),
                "After the next start they could see as much as before.",
            ),
            (
                change(client, "Claude", None),
                "Claude has a new name",
                about("Claude"),
                "After the next start it would have the old one.",
            ),
            (
                add(),
                "Codex is connected",
                about("Codex"),
                "After the next start Tandem would not know this agent.",
            ),
        ]
    };
    for at in 0..6 {
        let (opened, client) = with_agent(cx);
        let (command, what, title, then) = commands(client).into_iter().nth(at).unwrap();
        opened.store.fill_disk(true);
        opened.send(cx, command).unwrap();
        opened.settle(cx);
        let expected = format!("{what}, but this could not be saved. The disk is full. {then}");
        assert_eq!(line(&opened, cx), Some(expected));
        press(&opened, &["ctrl-q"], cx);
        assert_eq!(asks(&opened, cx), Some(title));
        assert_eq!(
            decided(&opened, 0, cx),
            Some(format!("{what}. {then}")),
            "what it means is said too"
        );
        assert_eq!(decided(&opened, 1, cx), None);
        let why = says(&opened, "quit-why", cx);
        assert_eq!(why.as_deref(), Some("The disk is full."));
        opened.close_window(cx);
    }

    let (opened, client) = with_agent(cx);
    opened.store.fill_disk(true);
    opened.send(cx, Command::ClientRevoked { client }).unwrap();
    let pause = Command::PauseAgents { pause: true };
    opened.send(cx, pause).unwrap();
    opened.settle(cx);
    let two = line(&opened, cx).unwrap();
    assert!(two.contains("but this and 1 more decision could"), "{two}");
}

#[gpui_kit::test]
fn what_was_opened_again_is_named_too(cx: &mut TestAppContext) {
    let pause = |pause| Command::PauseAgents { pause };
    for (close, open, expected) in [
        (
            pause(true),
            pause(false),
            "Agents may go on. After the next start they would be paused again.",
        ),
        (
            mode(AgentMode::Off),
            mode(AgentMode::Draft),
            "Agents have other rules for orders-dev. After the next start the old ones would hold again.",
        ),
    ] {
        let (opened, _) = with_agent(cx);
        opened.send(cx, close).unwrap();
        opened.settle(cx);
        opened.store.fill_disk(true);
        opened.send(cx, open).unwrap();
        press(&opened, &["ctrl-q"], cx);
        assert_eq!(decided(&opened, 0, cx).as_deref(), Some(expected));
        opened.close_window(cx);
    }
}

/// Nobody knows who and what was there.
#[gpui_kit::test]
fn after_starting_over_on_a_full_disk_all_that_was_there_could_come_back(cx: &mut TestAppContext) {
    let opened = three().agents_not_readable().open(cx);
    opened.pass(cx, SAVED_AFTER);
    assert!(
        !there(&opened, "storage", cx),
        "the human has decided nothing"
    );
    opened.store.fill_disk(true);
    opened.send(cx, Command::StartAgentsOver).unwrap();
    opened.settle(cx);
    let expected = "All agents are disconnected, but this could not be saved. The disk is full. After the next start \
                    those from before could be there again, and see what they saw.";
    assert_eq!(line(&opened, cx).as_deref(), Some(expected));
    press(&opened, &["ctrl-q"], cx);
    let closed = decided(&opened, 0, cx).unwrap();
    assert!(
        closed.starts_with("All agents are disconnected. "),
        "{closed}"
    );
}

/// Nobody could save anything about them, and nothing is lost by that.
#[gpui_kit::test]
fn rules_that_cannot_be_read_keep_nobody_from_quitting(cx: &mut TestAppContext) {
    let opened = three().agents_not_readable().open(cx);
    opened.pass(cx, SAVED_AFTER);
    press(&opened, &["ctrl-q"], cx);
    assert!(!opened.is_open(cx));
}

#[gpui_kit::test]
fn every_way_out_asks_while_a_revoked_agent_could_come_back(cx: &mut TestAppContext) {
    let opened = revoked_on_a_full_disk(cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    let expected = "What you decided about “Claude Code” is not saved";
    assert_eq!(title.as_deref(), Some(expected));
    opened.look(cx, |window, _| {
        assert!(
            has_focus(window, "quit-stay"),
            "the safe answer comes first"
        );
    });
    press(&opened, &["escape"], cx);
    assert_eq!(asks(&opened, cx), None);
    assert!(opened.look(cx, |window, cx| window.has_focused_input(cx)));

    // Twice is no answer.
    for _ in 0..2 {
        assert!(!opened.wants_to_close(cx));
        assert!(asks(&opened, cx).is_some());
    }
    press(&opened, &["escape"], cx);
    opened.leave_window(cx);
    cx.update(|cx| cx.dispatch_action(&Quit));
    opened.settle(cx);
    assert!(asks(&opened, cx).is_some(), "the menu of macOS");

    click(&opened, "quit-try-again", cx);
    let still = asks(&opened, cx);
    let expected = "What you decided about “Claude Code” is still not saved";
    assert_eq!(still.as_deref(), Some(expected));
    click(&opened, "quit-all-the-same", cx);
    assert!(!opened.is_open(cx));
    assert_eq!(
        opened.store.agents_saved().clients.len(),
        1,
        "it was said that it could come back"
    );
}

#[gpui_kit::test]
fn the_app_quits_by_itself_as_soon_as_the_decision_is_saved(cx: &mut TestAppContext) {
    let opened = revoked_on_a_full_disk(cx);
    press(&opened, &["ctrl-q"], cx);
    for _ in 0..2 {
        opened.pass(cx, AGAIN);
        assert!(asks(&opened, cx).is_some(), "it is still full");
    }
    opened.store.fill_disk(false);
    opened.pass(cx, AGAIN);
    assert!(!opened.is_open(cx));
    assert!(opened.store.agents_saved().clients.is_empty());
}

#[gpui_kit::test]
fn with_room_again_the_decision_is_saved_and_nobody_is_asked(cx: &mut TestAppContext) {
    let opened = revoked_on_a_full_disk(cx);
    opened.store.fill_disk(false);
    press(&opened, &["ctrl-q"], cx);
    assert!(!opened.is_open(cx));
    assert!(opened.store.agents_saved().clients.is_empty());
}

/// The disk has not answered yet, so the workspace still believes that all is well.
#[gpui_kit::test]
fn quitting_right_after_a_decision_waits_for_the_disk(cx: &mut TestAppContext) {
    for works in [true, false] {
        for steps in 0..12 {
            let (opened, client) = with_agent(cx);
            opened.store.fill_disk(!works);
            opened.without_runtime(cx, |cx, opened| {
                opened.send(cx, Command::ClientRevoked { client }).unwrap();
                opened.begin(steps);
                press(opened, &["ctrl-q"], cx);
                if !opened.is_open(cx) {
                    return;
                }
                cx.executor().advance_clock(ASKED_AFTER);
                if let Some(title) = asks(opened, cx).filter(|title| title.starts_with("Saving")) {
                    assert_eq!(title, "Saving what you decided about “Claude Code”…");
                    let why = says(opened, "quit-why", cx);
                    assert_eq!(why.as_deref(), Some(text::DISK_IS_SLOW));
                }
            });
            opened.settle(cx);
            let is_open = opened.is_open(cx);
            assert_eq!(is_open, !works, "{steps} steps");
            if is_open {
                assert!(asks(&opened, cx).is_some());
                opened.close_window(cx);
            } else {
                assert!(opened.store.agents_saved().clients.is_empty());
            }
        }
    }
}

/// What opens something to agents again is more than work that is lost.
#[gpui_kit::test]
fn what_could_come_back_is_named_before_texts_and_sources(cx: &mut TestAppContext) {
    let opened = revoked_on_a_full_disk(cx);
    type_into(&opened, &[1, 0], cx);
    opened.pass(cx, SAVED_AFTER);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    let expected = "What you decided about “Claude Code” and 2 more are not saved";
    assert_eq!(title.as_deref(), Some(expected));
    let why = says(&opened, "quit-why", cx);
    let expected = "The disk is full. If you quit now, what you typed last in “refunds today” and 1 more is lost.";
    assert_eq!(why.as_deref(), Some(expected));
    assert!(decided(&opened, 0, cx).is_some());

    // Anything else is only work, like the text before them.
    press(&opened, &["escape"], cx);
    opened.close_window(cx);
    let opened = on_a_full_disk(|client| change(client, "Claude", None), cx);
    type_into(&opened, &[0], cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    let expected = "“refunds today” and 1 more are not saved";
    assert_eq!(title.as_deref(), Some(expected));
    let why = says(&opened, "quit-why", cx).unwrap();
    assert!(why.ends_with(text::WHAT_IS_LOST), "{why}");
    let expected = "Claude has a new name. After the next start it would have the old one.";
    assert_eq!(decided(&opened, 0, cx).as_deref(), Some(expected));
}

#[gpui_kit::test]
fn of_many_decisions_the_first_are_said_and_the_rest_counted(cx: &mut TestAppContext) {
    let (opened, _) = with_agent(cx);
    opened.store.fill_disk(true);
    for byte in 20..26 {
        let add = Command::AddClient {
            name: format!("agent {byte}").into(),
            token: TokenHash::new([byte; 32]),
        };
        opened.send(cx, add).unwrap();
    }
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    let expected = "What you decided about “agent 20” and 5 more are not saved";
    assert_eq!(title.as_deref(), Some(expected));
    assert!(decided(&opened, 3, cx).is_some());
    assert_eq!(decided(&opened, 4, cx), None);
    let more = says(&opened, "quit-more", cx);
    assert_eq!(more.as_deref(), Some("And 2 more decisions about agents."));
}

#[gpui_kit::test]
fn nobody_is_asked_if_the_disk_has_every_decision(cx: &mut TestAppContext) {
    let (opened, client) = with_agent(cx);
    opened.send(cx, Command::ClientRevoked { client }).unwrap();
    opened.settle(cx);
    assert!(there(&opened, FIRST, cx));
    assert!(opened.wants_to_close(cx));

    let opened = Given::new().open(cx);
    assert!(opened.wants_to_close(cx), "without a source");
}

#[gpui_kit::test]
fn it_is_said_when_the_decision_is_saved_after_all(cx: &mut TestAppContext) {
    for asks_to_quit in [false, true] {
        let opened = revoked_on_a_full_disk(cx);
        if asks_to_quit {
            press(&opened, &["ctrl-q", "escape"], cx);
        }
        opened.store.fill_disk(false);
        opened.pass(cx, AGAIN);
        opened.pass(cx, AGAIN);
        assert!(opened.is_open(cx), "nobody wants to quit any more");
        // Whoever asks for another try learns that the tabs cannot be saved either.
        let expected = match asks_to_quit {
            true => text::ALL_SAVED_AGAIN,
            false => text::DECIDED_IS_SAVED,
        };
        let over = says(&opened, "storage-announced", cx);
        assert_eq!(over.as_deref(), Some(expected));
        opened.close_window(cx);
    }
}
