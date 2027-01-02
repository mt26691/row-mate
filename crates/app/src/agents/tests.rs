//! Connecting an agent, as a person sees it. Here and not in `tests/ui`, because only the runtime can say that an agent has
//! called.

use super::Kind;
use crate::{
    strings::{agents as text, storage::may_not_know},
    support::{Given, Opened, has_focus},
};
use gpui_kit::{ClipboardItem, ElementId, TestAppContext, test::TestWindowExt};
use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};
use tandem_core::{
    AgentMode, Caller, CheckOrder, Client, ClientId, Command, Environment, FoundColumns, MaskList,
    PasswordChange, SourceChange, SourceConfig, SourceId, StorageState, StoreError, Timestamp,
    TokenHash,
};

const PRODUCTION: SourceId = SourceId::new(1);
const STAGING: SourceId = SourceId::new(2);
const STATE: &str = "agents-state";
const COPY: &str = "agents-copy";
const AGAIN: &str = "agents-new-token";
/// How a command begins that takes the place of another entry.
const REPLACES: &str = "claude mcp remove tandem -s local; claude mcp add ";
/// What stands there before an agent is connected.
const OURS: &str = "what was copied before";

fn given() -> Given {
    Given::new()
        .source_of("prod-replica", Environment::Production)
        .source_of("staging-primary", Environment::Staging)
        .tab(2, "orders by status", "SELECT 1")
        .listens(7433)
}

/// The page is open, and the clipboard has something of somebody else.
fn page(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    cx.write_to_clipboard(ClipboardItem::new_string(OURS.into()));
    opened.click(STATE, cx);
    opened
}

fn copied_page(cx: &mut TestAppContext) -> Opened {
    let opened = page(given(), cx);
    opened.click(COPY, cx);
    opened
}

fn clipboard(cx: &TestAppContext) -> String {
    let item = cx.read_from_clipboard();
    item.and_then(|item| item.text()).unwrap()
}

/// The full token in what was copied.
#[track_caller]
fn token_in(words: &str) -> String {
    let (_, token) = words.split_once("tdm_").expect("there is no token");
    let digits = token.chars().take_while(char::is_ascii_hexdigit);
    let token: String = digits.collect();
    assert_eq!(token.len(), 64);
    format!("tdm_{token}")
}

fn says(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<String> {
    let id = id.into();
    opened.look(cx, |window, _| {
        Some(window.try_find(id)?.label()?.to_owned())
    })
}

fn there(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    let id = id.into();
    opened.look(cx, |window, _| window.try_find(id).is_some())
}

#[track_caller]
fn assert_says(opened: &Opened, id: &'static str, expected: &str, cx: &mut TestAppContext) {
    assert_eq!(says(opened, id, cx).as_deref(), Some(expected), "{id}");
}

#[track_caller]
fn assert_focus(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    let is_there = opened.look(cx, |window, _| has_focus(window, id.clone()));
    assert!(is_there, "{id:?} does not have the focus");
}

/// What somebody writes. [`Opened::press`] is for keys that write nothing.
fn write(opened: &Opened, keys: &[&str], cx: &mut TestAppContext) {
    for key in keys {
        opened.look(cx, |window, cx| window.press(key, cx));
    }
}

/// Goes with the Tab key until it is there.
#[track_caller]
fn walk_to(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    for _ in 0..60 {
        if opened.look(cx, |window, _| has_focus(window, id.clone())) {
            return;
        }
        opened.press("tab", cx);
    }
    panic!("no Tab leads to {id:?}");
}

fn clients(opened: &Opened, cx: &TestAppContext) -> Vec<Arc<Client>> {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().clients().cloned().collect())
}

fn mode(opened: &Opened, source: SourceId, cx: &TestAppContext) -> AgentMode {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().agent_mode(source))
}

fn now() -> Timestamp {
    SystemTime::now().into()
}

fn hear(opened: &Opened, command: Command, cx: &mut TestAppContext) {
    opened
        .desk
        .update(cx, |desk, cx| desk.hear(command, cx))
        .unwrap();
    opened.settle(cx);
}

fn calls(opened: &Opened, id: ClientId, token: TokenHash, cx: &mut TestAppContext) {
    let caller = Caller::Client {
        id,
        token,
        at: now(),
    };
    hear(opened, Command::ClientSeen(caller), cx);
}

/// The agent that was connected last calls with the token that it has.
fn first_call(opened: &Opened, cx: &mut TestAppContext) {
    let client = clients(opened, cx).pop().unwrap();
    calls(opened, client.id, client.token, cx);
}

fn a_stranger_calls(opened: &Opened, cx: &mut TestAppContext) {
    let caller = Caller::Strangers {
        times: 1,
        at: now(),
    };
    hear(opened, Command::ClientSeen(caller), cx);
}

/// The columns of this source are read, whatever its number in the order is.
fn columns_are_read(opened: &Opened, source: SourceId, cx: &mut TestAppContext) {
    let masks = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().policy(source).masks.clone());
    for number in 1..100 {
        let order = CheckOrder {
            number,
            masks: masks.clone(),
        };
        let list = MaskList {
            at: now(),
            masked: Vec::new(),
            tables: Vec::new(),
        };
        let found = Ok(FoundColumns::new(&order, list));
        let change = SourceChange::MaskedColumns {
            order: number,
            found,
        };
        let command = Command::SourceChanged { source, change };
        let heard = opened.desk.update(cx, |desk, cx| desk.hear(command, cx));
        if heard.is_ok() {
            return opened.settle(cx);
        }
    }
    panic!("nobody looks for its columns");
}

// ------------------------------------------------------------ before there is an agent

#[gpui_kit::test]
fn closing_the_page_before_the_copy_leaves_nothing(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    assert_says(&opened, "agents-title", text::CONNECT, cx);
    assert_says(&opened, "agents-leaves", text::LEAVES_NOTHING, cx);
    opened.press("secondary-w", cx);
    assert!(!there(&opened, "agents-connect", cx), "and nobody asks");
    assert!(clients(&opened, cx).is_empty());
    assert_eq!(clipboard(cx), OURS);
    assert_says(&opened, STATE, text::NONE, cx);
}

#[gpui_kit::test]
fn a_name_is_needed_and_no_two_agents_have_the_same(cx: &mut TestAppContext) {
    let opened = page(given().agents(&["Claude Code"]), cx);
    assert_says(&opened, "agents-title", text::CONNECT_ANOTHER, cx);
    let others = "Claude Code is connected already. This one gets its own token and its own name.";
    assert_says(&opened, "agents-others", others, cx);
    assert_focus(&opened, "agents-name", cx);
    let suggested = says(&opened, "agents-name", cx);
    assert_eq!(suggested.as_deref(), Some(text::NAME));
    for (keys, problem) in [
        (&["end", "backspace", "backspace"][..], text::name_taken()),
        (&["ctrl-a", "backspace"], text::nameless()),
        (&["space"], text::nameless()),
    ] {
        write(&opened, keys, cx);
        assert!(!there(&opened, "agents-problem", cx), "it is being typed");
        opened.press("enter", cx);
        let problem = format!("{} {}", problem.0, problem.1);
        assert_says(&opened, "agents-problem", &problem, cx);
        assert_focus(&opened, "agents-name", cx);
        let name = says(&opened, "agents-name", cx).unwrap();
        assert!(name.contains(&problem), "{name}");
    }
    assert_eq!(clients(&opened, cx).len(), 1);
    assert_eq!(clipboard(cx), OURS);
}

/// Otherwise the title bar has two agents that nobody can tell apart.
#[gpui_kit::test]
fn a_name_that_looks_like_another_is_that_one(cx: &mut TestAppContext) {
    for (there_is, pasted) in [
        ("Claude Code", "claude  code"),
        ("Claude Code", "Claude\u{a0}Code"),
        (
            "\u{110}\u{1ed1}i so\u{e1}t",
            "\u{110}o\u{302}\u{301}i soa\u{301}t",
        ),
    ] {
        let opened = page(given().agents(&[there_is]), cx);
        paste_name(&opened, pasted, cx);
        opened.press("enter", cx);
        let (what, then) = text::name_taken();
        assert_says(&opened, "agents-problem", &format!("{what} {then}"), cx);
        opened.close_window(cx);
    }
    let opened = page(given(), cx);
    paste_name(&opened, " \u{110}o\u{302}\u{301}i\u{2003} soa\u{301}t ", cx);
    opened.press("enter", cx);
    let name = clients(&opened, cx)[0].name.clone();
    assert_eq!(name.as_str(), "\u{110}\u{1ed1}i so\u{e1}t");
}

#[gpui_kit::test]
fn a_name_that_nobody_can_read_to_its_end_is_refused(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    paste_name(&opened, &"\u{1ed1}".repeat(61), cx);
    opened.press("enter", cx);
    let (what, then) = text::name_too_long(60);
    assert_says(&opened, "agents-problem", &format!("{what} {then}"), cx);
    assert_eq!(clipboard(cx), "\u{1ed1}".repeat(61), "there is no token");
    paste_name(&opened, &"\u{1ed1}".repeat(60), cx);
    opened.press("enter", cx);
    assert_eq!(clients(&opened, cx).len(), 1);
}

fn paste_name(opened: &Opened, name: &str, cx: &mut TestAppContext) {
    cx.write_to_clipboard(ClipboardItem::new_string(name.into()));
    opened.look(cx, |window, cx| window.press("ctrl-a", cx));
    opened.press("secondary-v", cx);
}

/// The name of our server is taken there, so without this the command fails in the folder of the first one.
#[gpui_kit::test]
fn a_second_agent_says_what_becomes_of_the_first_one_in_its_folder(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    assert!(!there(&opened, "agents-one-in-a-folder", cx));
    let shown = says(&opened, "agents-command", cx).unwrap();
    assert!(shown.starts_with("claude mcp add "), "{shown}");
    opened.close_window(cx);

    let opened = page(given().agents(&["Claude Code"]), cx);
    assert_says(&opened, "agents-one-in-a-folder", text::ONE_IN_A_FOLDER, cx);
    let shown = says(&opened, "agents-command", cx).unwrap();
    assert!(shown.starts_with(REPLACES), "{shown}");
    opened.click(COPY, cx);
    let copied = clipboard(cx);
    assert!(copied.starts_with(REPLACES) && !copied.contains('\n'));
    assert_says(&opened, "agents-removes", &plain(text::REMOVES_FIRST), cx);
}

/// The entry of `tandem` may be the one of an agent that works.
#[test]
fn nobody_is_told_to_remove_an_entry_by_hand() {
    for kind in [Kind::ClaudeCode, Kind::Address, Kind::Program] {
        let steps = [text::when_silent(kind), text::when_strange(kind)];
        for step in steps.as_flattened() {
            assert!(!step.contains("mcp remove"), "{step}");
        }
    }
}

#[gpui_kit::test]
fn an_agent_that_cannot_be_added_gets_no_token(cx: &mut TestAppContext) {
    let opened = page(given().agents_not_readable(), cx);
    assert_says(&opened, STATE, text::STOPPED, cx);
    let way = says(&opened, "agents-in-the-way", cx).unwrap();
    let expected = "Agents are stopped. What you decided about agents could not be read.";
    assert!(way.starts_with(expected), "{way}");
    opened.click(COPY, cx);
    let (what, then) = text::not_readable();
    assert_says(&opened, "agents-problem", &format!("{what} {then}"), cx);
    assert_eq!(clipboard(cx), OURS, "the command would not work");
    opened.click(("agents-turn", 2_u64), cx);
    let problem = says(&opened, "agents-problem", cx);
    assert!(problem.is_some(), "a source cannot be opened either");
}

// ------------------------------------------------------------ the token

#[gpui_kit::test]
fn the_full_token_can_be_copied_once_and_is_nowhere_else(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    let shown = says(&opened, "agents-command", cx).unwrap();
    assert!(shown.contains("Bearer tdm_••••"), "{shown}");
    opened.click(COPY, cx);
    let copied = clipboard(cx);
    let token = token_in(&copied);
    assert_eq!(
        copied,
        format!(
            "claude mcp add --transport http tandem http://127.0.0.1:7433/mcp --header \"Authorization: Bearer {token}\""
        )
    );

    let shown = says(&opened, "agents-command", cx).unwrap();
    assert!(shown.contains("Bearer hidden"), "{shown}");
    assert!(!there(&opened, COPY, cx), "it cannot be copied again");
    let secret = &token["tdm_".len()..];
    let tree = opened.for_screen_reader(cx).to_string();
    assert!(tree.contains("Bearer hidden") && !tree.contains(secret));
    let workspace = opened
        .desk
        .read_with(cx, |desk, _| format!("{:?}", desk.workspace().snapshot()));
    assert!(!workspace.contains(secret));
    let stored = format!("{:?}", opened.store.agents_saved());
    assert!(!stored.contains(secret));

    // Whatever somebody does now, it is another one.
    cx.write_to_clipboard(ClipboardItem::new_string(OURS.into()));
    opened.press("enter enter secondary-c", cx);
    opened.press("secondary-w", cx);
    opened.click(STATE, cx);
    assert_eq!(clipboard(cx), OURS);
}

#[gpui_kit::test]
fn a_new_token_ends_the_old_one_and_takes_its_entry_away(cx: &mut TestAppContext) {
    let opened = copied_page(cx);
    let (first, before) = (token_in(&clipboard(cx)), clients(&opened, cx));
    opened.click(AGAIN, cx);
    let again = clipboard(cx);
    assert_ne!(token_in(&again), first);
    assert!(again.starts_with(REPLACES), "{again}");
    let after = clients(&opened, cx);
    assert_eq!((after.len(), after[0].id), (1, before[0].id));
    assert_ne!(after[0].token, before[0].token);

    calls(&opened, before[0].id, before[0].token, cx);
    assert!(there(&opened, AGAIN, cx), "the old token is no answer");
    first_call(&opened, cx);
    assert_says(&opened, "agents-title", "Claude Code is connected", cx);
}

#[gpui_kit::test]
fn on_a_full_disk_the_agent_is_named_until_it_is_saved(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    opened.store.fill_disk(true);
    opened.click(COPY, cx);
    opened.settle(cx);
    let expected = "Claude Code is connected, but this could not be saved. The disk is full. After the next start Tandem \
                    would not know this agent.";
    assert_says(&opened, "storage-says", expected, cx);
    let way = says(&opened, "agents-in-the-way", cx).unwrap();
    assert!(
        way.starts_with("Agents are stopped. The disk is full."),
        "{way}"
    );
    assert_says(&opened, STATE, text::STOPPED, cx);
}

/// Nothing of it was ever saved, so the old token would not work either.
#[gpui_kit::test]
fn a_new_token_of_an_agent_that_was_never_saved_says_what_is_sure(cx: &mut TestAppContext) {
    let says = of_a_new_token_on_a_full_disk(given(), cx);
    let expected = "Claude Code is connected, but this could not be saved. The disk is full. After the next start Tandem \
                    would not know this agent.";
    assert_eq!(says, expected);
}

#[gpui_kit::test]
fn if_the_disk_cannot_be_read_either_nobody_says_which_token_works(cx: &mut TestAppContext) {
    let given = given();
    given.store.damage_agents();
    let says = of_a_new_token_on_a_full_disk(given, cx);
    let (what, then) = may_not_know("Claude Code");
    assert!(says.contains(&what) && says.contains(&then), "{says}");
    assert!(
        !says.contains("more decision"),
        "it is one and the same: {says}"
    );
}

fn of_a_new_token_on_a_full_disk(given: Given, cx: &mut TestAppContext) -> String {
    let opened = page(given, cx);
    opened.store.fill_disk(true);
    opened.click(COPY, cx);
    opened.settle(cx);
    opened.click(AGAIN, cx);
    opened.settle(cx);
    says(&opened, "storage-says", cx).unwrap()
}

#[gpui_kit::test]
fn a_client_that_reads_json_gets_json(cx: &mut TestAppContext) {
    for (at, needs) in [
        (1_usize, "http://127.0.0.1:7433/mcp"),
        (2, "/opt/tandem/bin/tandem"),
    ] {
        let opened = page(given(), cx);
        opened.click(("agents-kind", at), cx);
        opened.click(COPY, cx);
        let copied = clipboard(cx);
        let json: serde_json::Value = serde_json::from_str(&copied).unwrap();
        let server = json["mcpServers"]["tandem"].to_string();
        assert!(server.contains(needs) && server.contains(&token_in(&copied)));
        assert_eq!(*clients(&opened, cx)[0].name, text::SOME_AGENT, "who knows");
        opened.click(AGAIN, cx);
        let again = clipboard(cx);
        assert!(again.starts_with('{'), "nothing has to be removed from it");
        assert_ne!(token_in(&again), token_in(&copied));
        opened.close_window(cx);
    }
}

#[gpui_kit::test]
fn a_name_of_ones_own_stays_with_every_kind(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    // All of the suggestion is selected, so it goes with the first key.
    write(&opened, &["c", "o", "d", "e", "x"], cx);
    opened.click(("agents-kind", 1_usize), cx);
    opened.click(COPY, cx);
    assert_eq!(*clients(&opened, cx)[0].name, "codex");
}

// ------------------------------------------------------------ waiting for the first call

#[gpui_kit::test]
fn the_first_call_changes_the_page(cx: &mut TestAppContext) {
    let opened = copied_page(cx);
    assert_says(&opened, "agents-title", "Connect Claude Code", cx);
    assert_says(
        &opened,
        "agents-waiting",
        "Waiting for the first call from Claude Code",
        cx,
    );
    assert_says(&opened, STATE, "Claude Code no call yet", cx);
    // Somebody is on a button that goes now.
    opened.press("tab", cx);
    assert_focus(&opened, AGAIN, cx);
    first_call(&opened, cx);
    assert_says(&opened, "agents-title", "Claude Code is connected", cx);
    assert_says(
        &opened,
        "agents-last-call",
        "Its last call came just now.",
        cx,
    );
    assert!(!there(&opened, AGAIN, cx) && !there(&opened, "agents-command", cx));
    assert_says(&opened, STATE, "Claude Code sees no source", cx);
    opened.press("tab enter", cx);
    assert!(!there(&opened, "agents-connect", cx), "it goes to the tabs");
    let text = |opened: &Opened, cx: &TestAppContext| {
        opened.desk.read_with(cx, |desk, _| {
            let tabs = desk.workspace().tabs();
            tabs[0].text.to_string()
        })
    };
    let before = text(&opened, cx);
    opened.press("enter", cx);
    assert_eq!(text(&opened, cx), before, "the second Enter is for nothing");
    opened.press("down", cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "editor")));
}

#[gpui_kit::test]
fn two_minutes_without_a_call_say_what_to_check(cx: &mut TestAppContext) {
    let opened = copied_page(cx);
    opened.pass(cx, Duration::from_secs(119));
    assert!(!there(&opened, ("agents-check", 0_usize), cx));
    for _ in 0..14 {
        opened.pass(cx, Duration::from_secs(1));
    }
    assert_says(&opened, "agents-title", "No call from Claude Code yet", cx);
    assert_says(&opened, "agents-waiting", "Still waiting, 2:13", cx);
    let first = says(&opened, ("agents-check", 0_usize), cx).unwrap();
    assert!(first.starts_with("Run claude mcp list "), "{first}");
    for at in 1..3_usize {
        assert!(there(&opened, ("agents-check", at), cx));
    }
    assert!(there(&opened, AGAIN, cx));
    first_call(&opened, cx);
    assert_says(&opened, "agents-title", "Claude Code is connected", cx);
    assert!(!there(&opened, ("agents-check", 0_usize), cx));
}

#[gpui_kit::test]
fn a_call_with_an_unknown_token_changes_what_to_check(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    a_stranger_calls(&opened, cx);
    std::thread::sleep(Duration::from_millis(2));
    opened.click(COPY, cx);
    assert!(
        !there(&opened, "agents-stranger", cx),
        "it came before the command"
    );
    std::thread::sleep(Duration::from_millis(2));
    a_stranger_calls(&opened, cx);
    let stranger = "A program called with a token that Tandem does not know, just now.";
    assert_says(&opened, "agents-stranger", stranger, cx);
    let second = says(&opened, ("agents-check", 1_usize), cx).unwrap();
    assert!(second.contains("Make a new token"), "{second}");
}

#[gpui_kit::test]
fn a_page_that_waits_is_the_same_when_it_is_opened_again(cx: &mut TestAppContext) {
    let opened = copied_page(cx);
    opened.press("secondary-w", cx);
    opened.pass(cx, Duration::from_secs(125));
    opened.click(STATE, cx);
    assert_says(&opened, "agents-waiting", "Still waiting, 2:05", cx);
    opened.press("secondary-w", cx);
    first_call(&opened, cx);
    opened.click(STATE, cx);
    assert_says(&opened, "agents-title", text::CONNECT_ANOTHER, cx);
    opened.click(COPY, cx);
    first_call(&opened, cx);
    assert_says(&opened, "agents-title", "Claude Code 2 is connected", cx);
    assert_says(&opened, STATE, "Claude Code 2 sees no source, 2 agents", cx);
    opened.click("agents-another", cx);
    assert_says(&opened, "agents-title", text::CONNECT_ANOTHER, cx);
    // In the field for the name, Enter would connect it at once.
    assert_focus(&opened, "agents-connect", cx);
    opened.press("enter space", cx);
    assert_eq!(clients(&opened, cx).len(), 2);
}

#[gpui_kit::test]
fn an_agent_that_is_revoked_meanwhile_is_not_waited_for(cx: &mut TestAppContext) {
    let opened = copied_page(cx);
    let client = clients(&opened, cx)[0].id;
    opened.send(cx, Command::ClientRevoked { client }).unwrap();
    assert_says(&opened, "agents-title", text::CONNECT, cx);
    assert!(there(&opened, COPY, cx));
}

// ------------------------------------------------------------ the title bar

#[gpui_kit::test]
fn the_title_bar_says_how_agents_are(cx: &mut TestAppContext) {
    let opened = given()
        .agents(&["Claude Code", "Payments terminal"])
        .open(cx);
    assert_says(
        &opened,
        STATE,
        "Payments terminal sees no source, 2 agents",
        cx,
    );
    let let_in = Command::SetAgentMode {
        source: STAGING,
        mode: AgentMode::Draft,
        for_production: false,
    };
    opened.send(cx, let_in).unwrap();
    assert_says(
        &opened,
        STATE,
        "Payments terminal no call since Tandem started, 2 agents",
        cx,
    );
    let first = clients(&opened, cx)[0].clone();
    calls(&opened, first.id, first.token, cx);
    assert_says(
        &opened,
        STATE,
        "Claude Code last call just now, 2 agents",
        cx,
    );
    let full = Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull));
    opened
        .send(cx, Command::PauseAgents { pause: true })
        .unwrap();
    assert_says(&opened, STATE, text::PAUSED, cx);
    hear(&opened, full, cx);
    assert_says(&opened, STATE, text::STOPPED, cx);
}

// ------------------------------------------------------------ what they see

#[gpui_kit::test]
fn production_asks_first_and_no_is_the_first_answer(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    let turn = ("agents-turn", 1_u64);
    assert_says(&opened, "agents-seen-means", &plain(text::SEEN_MEANS), cx);
    assert_eq!(
        says(&opened, ("agents-gets", 1_u64), cx).as_deref(),
        Some("Off")
    );
    walk_to(&opened, turn, cx);
    opened.press("enter", cx);
    assert!(there(&opened, "agents-question", cx));
    assert_says(
        &opened,
        "question-title",
        "Let agents see prod-replica?",
        cx,
    );
    let log = says(&opened, ("agents-question-fact", 3_usize), cx).unwrap();
    assert!(
        log.contains("unless tester may set log_min_messages"),
        "{log}"
    );
    assert_focus(&opened, "agents-keep-off", cx);
    opened.press("enter", cx);
    assert!(!there(&opened, "agents-question", cx));
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Off);
    assert_focus(&opened, turn, cx);

    opened.press("enter escape", cx);
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Off);
    opened.press("enter", cx);
    opened.click("agents-let-in", cx);
    assert!(!there(&opened, "agents-question", cx));
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Draft);
    assert_focus(&opened, ("agents-row", 1_u64), cx);
    opened.press("enter space", cx);
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Draft);
}

/// The button does the opposite as soon as it is pressed. Agents must not come and go with a key that is pressed twice.
#[gpui_kit::test]
fn a_second_enter_changes_nothing_about_what_agents_see(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    let (turn, row) = (("agents-turn", 2_u64), ("agents-row", 2_u64));
    for to in [AgentMode::Draft, AgentMode::Off] {
        walk_to(&opened, turn, cx);
        opened.press("enter", cx);
        assert_eq!(mode(&opened, STAGING, cx), to);
        assert_focus(&opened, row, cx);
        opened.press("enter space", cx);
        assert_eq!(mode(&opened, STAGING, cx), to);
        assert_focus(&opened, row, cx);
    }
}

#[gpui_kit::test]
fn the_question_goes_with_its_source_and_with_its_page(cx: &mut TestAppContext) {
    for source_goes in [true, false] {
        let opened = page(given(), cx);
        opened.click(("agents-turn", 1_u64), cx);
        match source_goes {
            true => {
                let remove = Command::RemoveSource {
                    source: PRODUCTION,
                    leave_password: false,
                };
                opened.send(cx, remove).unwrap();
            }
            false => opened.press("secondary-w", cx),
        }
        assert!(!there(&opened, "agents-question", cx));
        opened.look(cx, |window, cx| {
            assert!(window.focused(cx).is_some(), "the next key goes somewhere");
        });
        assert_eq!(there(&opened, "agents-connect", cx), source_goes);
        opened.close_window(cx);
    }
}

/// A yes would be for a server or a role that the person has not seen in the question.
#[gpui_kit::test]
fn the_question_goes_when_its_source_is_another_one_now(cx: &mut TestAppContext) {
    for what in ["environment", "host", "role", "name"] {
        let opened = page(given(), cx);
        opened.click(("agents-turn", 1_u64), cx);
        let source = opened.desk.read_with(cx, |desk, _| {
            let source = desk.workspace().source(PRODUCTION).unwrap();
            source.as_ref().clone()
        });
        let SourceConfig::Postgres(mut config) = source.config else {
            panic!("not PostgreSQL")
        };
        let (mut name, mut environment) = (source.name, source.environment);
        match what {
            "environment" => environment = Environment::Staging,
            "host" => config.host = "other.example.com".into(),
            "role" => config.role = "admin".into(),
            _ => name = "prod-replica-2".into(),
        }
        let change = Command::ChangeSource {
            source: PRODUCTION,
            name,
            environment,
            config: SourceConfig::Postgres(config),
            password: PasswordChange::Keep,
        };
        opened.send(cx, change).unwrap();
        opened.settle(cx);
        assert_eq!(
            there(&opened, "agents-question", cx),
            what == "name",
            "{what}"
        );
        assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Off);
        opened.close_window(cx);
    }
}

#[gpui_kit::test]
fn what_agents_get_of_a_source_is_said_as_it_is(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    let gets = ("agents-gets", 2_u64);
    let turn = ("agents-turn", 2_u64);
    opened.without_runtime(cx, |cx, opened| {
        opened.click(turn, cx);
        assert_eq!(mode(opened, STAGING, cx), AgentMode::Draft, "nobody asks");
        assert_eq!(says(opened, gets, cx).as_deref(), Some(text::NOT_READ_YET));
        columns_are_read(opened, STAGING, cx);
        assert_eq!(says(opened, gets, cx).as_deref(), Some(text::SEE_YOUR_WORK));
        let hide = Command::SetSharing {
            source: STAGING,
            shares_work: false,
        };
        opened.send(cx, hide).unwrap();
        assert_eq!(says(opened, gets, cx).as_deref(), Some(text::SEE_SCHEMA));
    });
    opened.click(turn, cx);
    assert_eq!(says(&opened, gets, cx).as_deref(), Some(text::OFF));
    let off = "Agents no longer see staging-primary. What they have received cannot be taken back.";
    assert_says(&opened, "agents-off-again", off, cx);
    opened.click(turn, cx);
    assert!(!there(&opened, "agents-off-again", cx));
}

/// The runtime of this version cannot read them yet and says so.
#[gpui_kit::test]
fn without_the_columns_agents_get_nothing_and_somebody_can_try_again(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    opened.click(("agents-turn", 2_u64), cx);
    let gets = ("agents-gets", 2_u64);
    assert_eq!(says(&opened, gets, cx).as_deref(), Some(text::NOT_READ));
    opened.without_runtime(cx, |cx, opened| {
        opened.click(("agents-read-again", 2_u64), cx);
        columns_are_read(opened, STAGING, cx);
    });
    assert_eq!(
        says(&opened, gets, cx).as_deref(),
        Some(text::SEE_YOUR_WORK)
    );
    assert!(!there(&opened, ("agents-read-again", 2_u64), cx));
}

/// The button waits until the columns are there and goes with them, or as soon as somebody else has them read.
#[gpui_kit::test]
fn whoever_reads_the_columns_again_stays_at_that_source(cx: &mut TestAppContext) {
    let (again, row) = (("agents-read-again", 2_u64), ("agents-row", 2_u64));
    for by_key in [true, false] {
        let opened = page(given(), cx);
        opened.click(("agents-turn", 2_u64), cx);
        walk_to(&opened, again, cx);
        opened.without_runtime(cx, |cx, opened| {
            if by_key {
                for _ in 0..3 {
                    opened.press("enter", cx);
                    assert_focus(opened, again, cx);
                    assert_eq!(mode(opened, STAGING, cx), AgentMode::Draft);
                }
                let is_off = opened.look(cx, |window, _| window.find(again).disabled());
                assert_eq!(is_off, Some(true));
                columns_are_read(opened, STAGING, cx);
            } else {
                let command = Command::FindMasked { source: STAGING };
                opened.send(cx, command).unwrap();
            }
            assert!(!there(opened, again, cx));
            assert_focus(opened, row, cx);
            opened.press("enter space", cx);
            assert_eq!(mode(opened, STAGING, cx), AgentMode::Draft);
        });
        opened.close_window(cx);
    }
}

/// It fails once more, and whoever has pressed it can do so again at once.
#[gpui_kit::test]
fn the_columns_can_be_read_again_and_again_with_enter(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    opened.click(("agents-turn", 2_u64), cx);
    let again = ("agents-read-again", 2_u64);
    walk_to(&opened, again, cx);
    for _ in 0..3 {
        opened.press("enter", cx);
        opened.settle(cx);
        assert_focus(&opened, again, cx);
        assert_eq!(mode(&opened, STAGING, cx), AgentMode::Draft);
    }
}

/// Nobody has thought of each button that can go while somebody stands on it. Then the page itself has the keyboard, and the
/// shortcuts work.
#[gpui_kit::test]
fn what_goes_without_a_word_leaves_the_keyboard_to_the_page(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    opened.click(("agents-turn", 2_u64), cx);
    walk_to(&opened, "agents-copy-grants", cx);
    let off = Command::SetAgentMode {
        source: STAGING,
        mode: AgentMode::Off,
        for_production: false,
    };
    opened.send(cx, off).unwrap();
    opened.settle(cx);
    assert!(!there(&opened, "agents-copy-grants", cx));
    opened.press("enter space", cx);
    assert_eq!(mode(&opened, STAGING, cx), AgentMode::Off);
    opened.press("secondary-w", cx);
    assert!(!there(&opened, "agents-connect", cx));
}

#[gpui_kit::test]
fn what_an_administrator_has_to_run_is_for_what_agents_see(cx: &mut TestAppContext) {
    let opened = page(given(), cx);
    assert_says(&opened, "agents-log-means", &plain(text::LOG_MEANS), cx);
    assert!(
        !there(&opened, "agents-grants", cx),
        "nothing is asked there"
    );
    opened.click(("agents-turn", 2_u64), cx);
    opened.click("agents-copy-grants", cx);
    let expected = "-- staging-primary\nGRANT SET ON PARAMETER log_min_messages TO \"tester\";";
    assert_eq!(clipboard(cx), expected);
    assert_says(&opened, "agents-grants", expected, cx);
}

#[gpui_kit::test]
fn without_a_source_the_page_says_so(cx: &mut TestAppContext) {
    let opened = page(Given::new().listens(7433), cx);
    assert_says(&opened, "agents-no-sources", text::NO_SOURCES, cx);
    assert!(!there(&opened, "agents-log", cx));
    let status = says(&opened, ("status", 0_usize), cx);
    assert_eq!(status.as_deref(), Some("MCP server on 127.0.0.1:7433"));
}

fn plain(words: &str) -> String {
    words.replace("**", "").replace('`', "")
}

// ------------------------------------------------------------ with the keyboard

#[gpui_kit::test]
fn an_agent_is_connected_with_the_keyboard_alone(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    // In the editor Tab writes something. The sidebar is the first thing below the title bar.
    opened.press("secondary-1 shift-tab", cx);
    for _ in 0..3 {
        if !opened.look(cx, |window, _| has_focus(window, STATE)) {
            opened.press("shift-tab", cx);
        }
    }
    assert_focus(&opened, STATE, cx);
    opened.press("enter", cx);
    assert_focus(&opened, "agents-name", cx);
    opened.press("tab right", cx);
    let command = says(&opened, "agents-command", cx).unwrap();
    assert!(command.starts_with('{'), "{command}");
    opened.press("left tab", cx);
    assert_focus(&opened, COPY, cx);
    opened.press("enter", cx);
    token_in(&clipboard(cx));
    opened.press("tab", cx);
    assert_focus(&opened, AGAIN, cx);
}
