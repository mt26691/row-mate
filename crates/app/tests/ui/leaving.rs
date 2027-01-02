//! What the human has closed to agents and the disk did not take: the line that says so, and the question before quitting.

use crate::{
    support::{Given, Opened, has_focus},
    tabs::{FIRST, click, press, says, there, three},
};
use gpui_kit::{TestAppContext, component::WindowExt};
use std::time::Duration;
use tandem_app::strings::storage as text;
use tandem_core::{
    AgentMode, ClientId, ColumnRef, Command, MaskWish, RelationRef, Reply, SourceId, TokenHash,
};

const ONE: SourceId = SourceId::new(1);
const AGAIN: Duration = Duration::from_secs(5);

/// Three tabs, and an agent that is connected and sees the first source. All of it is on the disk.
fn with_agent(cx: &mut TestAppContext) -> (Opened, ClientId) {
    with_agent_in(three(), cx)
}

fn with_agent_in(given: Given, cx: &mut TestAppContext) -> (Opened, ClientId) {
    let opened = given.open(cx);
    let add = Command::AddClient {
        name: "Claude Code".into(),
        token: TokenHash::new([7; 32]),
    };
    let Ok(Reply::ClientAdded(client)) = opened.send(cx, add) else {
        panic!("it was not added");
    };
    let see = Command::SetAgentMode {
        source: ONE,
        mode: AgentMode::Draft,
        for_production: false,
    };
    opened.send(cx, see).unwrap();
    opened.settle(cx);
    assert!(opened.store.agents_saved().clients.contains_key(&client));
    (opened, client)
}

fn revoked_on_a_full_disk(cx: &mut TestAppContext) -> Opened {
    let (opened, client) = with_agent(cx);
    opened.store.fill_disk(true);
    opened.send(cx, Command::ClientRevoked { client }).unwrap();
    opened.settle(cx);
    opened
}

fn line(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    says(opened, "storage-says", cx)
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

#[gpui_kit::test]
fn what_else_was_closed_is_named_too(cx: &mut TestAppContext) {
    let other_token = |client| Command::ChangeClient {
        client,
        name: "Claude Code".into(),
        token: Some(TokenHash::new([8; 32])),
    };
    let off = Command::SetAgentMode {
        source: ONE,
        mode: AgentMode::Off,
        for_production: false,
    };
    let mask = Command::SetMasks {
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
    let commands = |client| {
        vec![
            (other_token(client), "Claude Code has a new token, but this"),
            (
                Command::PauseAgents { pause: true },
                "Agents are paused, but this",
            ),
            (off.clone(), "Agents see less of orders-dev, but this"),
            (mask.clone(), "Agents see less of orders-dev, but this"),
        ]
    };
    for at in 0..4 {
        let (opened, client) = with_agent(cx);
        let (command, begins) = commands(client).remove(at);
        opened.store.fill_disk(true);
        opened.send(cx, command).unwrap();
        opened.settle(cx);
        let line = line(&opened, cx).unwrap();
        assert!(line.starts_with(begins), "{line}");
        opened.close_window(cx);
    }
    let (opened, client) = with_agent(cx);
    opened.store.fill_disk(true);
    opened.send(cx, Command::ClientRevoked { client }).unwrap();
    opened
        .send(cx, Command::PauseAgents { pause: true })
        .unwrap();
    opened.settle(cx);
    let two = line(&opened, cx).unwrap();
    assert!(two.contains("but this and 1 more decision could"), "{two}");
}

/// Nobody knows who and what was there.
#[gpui_kit::test]
fn after_starting_over_on_a_full_disk_all_that_was_there_could_come_back(cx: &mut TestAppContext) {
    let opened = three().agents_not_readable().open(cx);
    opened.settle(cx);
    assert!(
        !there(&opened, "storage", cx),
        "the human has closed nothing"
    );
    assert!(opened.wants_to_close(cx));
    opened.store.fill_disk(true);
    opened.send(cx, Command::StartAgentsOver).unwrap();
    opened.settle(cx);
    let expected = "All agents are disconnected, but this could not be saved. The disk is full. After the next start \
                    those from before could be there again, and see what they saw.";
    assert_eq!(line(&opened, cx).as_deref(), Some(expected));
    press(&opened, &["ctrl-q"], cx);
    let closed = says(&opened, ("quit-closed", 0_u64), cx).unwrap();
    assert!(
        closed.starts_with("All agents are disconnected. "),
        "{closed}"
    );
}

#[gpui_kit::test]
fn quitting_asks_while_a_revoked_agent_could_come_back(cx: &mut TestAppContext) {
    let opened = revoked_on_a_full_disk(cx);
    press(&opened, &["ctrl-q"], cx);
    let asked = says(&opened, "quit-question", cx);
    assert_eq!(asked.as_deref(), Some(text::QUIT));
    let closed = says(&opened, ("quit-closed", 0_u64), cx);
    let expected = "Claude Code is revoked. After the next start this agent could connect again.";
    assert_eq!(closed.as_deref(), Some(expected));
    assert!(!there(&opened, "quit-tabs", cx));
    opened.look(cx, |window, _| {
        assert!(
            has_focus(window, "quit-stay"),
            "the safe answer comes first"
        );
    });

    // No key does anything to what lies below, and Tab stays in here.
    let tabs = |cx: &mut TestAppContext| {
        opened
            .desk
            .read_with(cx, |desk, _| desk.workspace().tabs().to_vec())
    };
    let before = tabs(cx);
    press(&opened, &["ctrl-w", "ctrl-t", "x", "ctrl-1"], cx);
    assert_eq!(tabs(cx), before);
    for _ in 0..5 {
        press(&opened, &["tab"], cx);
        opened.look(cx, |window, _| {
            let in_here = ["quit-stay", "quit-all-the-same"];
            assert!(in_here.iter().any(|id| has_focus(window, *id)));
        });
    }

    press(&opened, &["escape"], cx);
    assert!(!there(&opened, "quit-question", cx));
    assert!(opened.look(cx, |window, cx| window.has_focused_input(cx)));
    press(&opened, &["ctrl-end", "x"], cx);
    assert!(tabs(cx)[0].text.to_string().ends_with('x'));

    // By the button of the window, too. Twice is no answer.
    for _ in 0..2 {
        assert!(!opened.wants_to_close(cx));
        assert!(there(&opened, "quit-question", cx));
    }
    opened.pass(cx, Duration::from_secs(1));
    let tabs_too = says(&opened, "quit-tabs", cx);
    assert_eq!(tabs_too.as_deref(), Some(text::TABS_ARE_LOST));
    click(&opened, "quit-all-the-same", cx);
    assert!(!opened.is_open(cx));
}

#[gpui_kit::test]
fn the_question_goes_when_everything_is_saved(cx: &mut TestAppContext) {
    let opened = revoked_on_a_full_disk(cx);
    press(&opened, &["ctrl-q"], cx);
    assert!(there(&opened, "quit-question", cx));
    opened.store.fill_disk(false);
    opened.pass(cx, AGAIN);
    assert!(!there(&opened, "quit-question", cx));
    assert!(opened.is_open(cx), "nobody has answered");
    assert!(opened.look(cx, |window, cx| window.has_focused_input(cx)));
    let over = says(&opened, "storage-announced", cx);
    assert_eq!(over.as_deref(), Some(text::CLOSED_IS_SAVED));
    assert!(
        opened.wants_to_close(cx),
        "there is nothing to ask any more"
    );
}

#[gpui_kit::test]
fn quitting_asks_nobody_if_nothing_could_come_back(cx: &mut TestAppContext) {
    let (opened, client) = with_agent(cx);
    assert!(opened.wants_to_close(cx));
    opened.send(cx, Command::ClientRevoked { client }).unwrap();
    opened.settle(cx);
    assert!(opened.wants_to_close(cx));
    // What only opens something is lost, and that does no harm.
    opened.store.fill_disk(true);
    let add = Command::AddClient {
        name: "another".into(),
        token: TokenHash::new([9; 32]),
    };
    opened.send(cx, add).unwrap();
    opened.settle(cx);
    assert!(opened.wants_to_close(cx));
    assert!(!there(&opened, "quit-question", cx));
    assert!(there(&opened, FIRST, cx));

    let opened = Given::new().open(cx);
    assert!(opened.wants_to_close(cx), "without a source");
}
