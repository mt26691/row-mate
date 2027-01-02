//! Removing a source: the question before, what the keychain and the disk say to it, and what stays.

use super::is_anywhere;
use crate::{
    sidebar::{FIRST, SECOND, assert_on, menu},
    support::{Given, Opened, has_focus},
    tabs::{self, assert_focus, press_button, says, tab, there},
};
use gpui_kit::{MouseButton, TestAppContext, test::TestWindowExt};
use std::time::Duration;
use tandem_core::{AgentMode, Command, Environment, PasswordState, SourceId, TabId};
use tandem_testkit::script;

const SOURCE: SourceId = SourceId::new(1);
const PASSWORD: &str = "pa55-of-nobody";
const QUESTION: &str = "remove-question";
const DO_IT: &str = "remove-do-it";
const KEEP: &str = "remove-keep";
const AGAIN: &str = "remove-again";
const ALL_THE_SAME: &str = "remove-all-the-same";
const LINE: (&str, u64) = ("source-removed", 1);

fn given() -> Given {
    let given = Given::new()
        .source_of("staging-primary", Environment::Staging)
        .password(PASSWORD)
        .source("orders-dev")
        .tab(1, "feature flags", "SELECT 1")
        .tab(2, "refunds", "SELECT 2")
        .tab(1, "payments", "SELECT 3");
    given.connector.demand_password(PASSWORD);
    given
}

/// "Remove…" in the menu of the first source.
fn ask(opened: &Opened, cx: &mut TestAppContext) {
    press_button(opened, FIRST, MouseButton::Right, cx);
    tabs::choose(opened, "Remove…", cx);
}

fn press(id: impl Into<gpui_kit::ElementId>, opened: &Opened, cx: &mut TestAppContext) {
    opened.click(id, cx);
    opened.settle(cx);
}

fn facts(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    (0..8)
        .map_while(|at| says(opened, ("remove-fact", at as usize), cx))
        .collect()
}

fn is_there(opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().source(SOURCE).is_some())
}

fn lower_half(opened: &Opened, cx: &mut TestAppContext) -> (String, String) {
    (
        says(opened, "run-state", cx).unwrap(),
        says(opened, "run-more", cx).unwrap(),
    )
}

#[gpui_kit::test]
fn the_question_says_what_uses_the_source_and_nothing_goes_by_mistake(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened
        .connector
        .on("SELECT 1", script().wait(Duration::from_secs(600)));
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    ask(&opened, cx);
    assert_eq!(
        says(&opened, QUESTION, cx).as_deref(),
        Some("Remove staging-primary?")
    );
    assert_eq!(
        says(&opened, "question-environment", cx).as_deref(),
        Some("Staging")
    );
    assert_eq!(
        facts(&opened, cx),
        [
            "2 open tabs: Keep their text and ask for another source",
            "1 running statement: “feature flags” is cancelled",
            "Its password: Is deleted from the keychain",
        ]
    );
    // What uses it can change in the meantime.
    opened
        .send(
            cx,
            Command::CloseTab {
                tab: TabId::new(1003),
            },
        )
        .unwrap();
    assert_eq!(
        facts(&opened, cx)[0],
        "1 open tab: Keeps its text and asks for another source"
    );

    assert_focus(&opened, KEEP, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(!there(&opened, QUESTION, cx));
    assert!(is_there(&opened, cx));
    assert!(opened.store.has_password(SOURCE, PASSWORD));
    assert_eq!(opened.connector.cancels(), 0);
    assert_on(&opened, FIRST, cx);
}

#[gpui_kit::test]
fn a_source_goes_with_its_password_and_its_tabs_keep_their_text(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened
        .connector
        .on("SELECT 1", script().wait(Duration::from_secs(600)));
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    assert!(!is_there(&opened, cx));
    assert!(!opened.store.has_any_password(SOURCE));
    assert!(!there(&opened, QUESTION, cx) && !there(&opened, LINE, cx));
    assert!(!there(&opened, FIRST, cx));
    // The row next to it, because the one that had it is gone.
    assert_on(&opened, SECOND, cx);
    assert_eq!(opened.connector.open_sessions(), 0);

    assert_eq!(
        lower_half(&opened, cx),
        (
            "Source removed. Choose another.".into(),
            "The statement was cancelled. The text is unchanged. Nothing runs until you choose."
                .into()
        )
    );
    assert_eq!(
        says(&opened, "editor-source", cx).as_deref(),
        Some("Choose a source")
    );
    opened.look(cx, |window, _| {
        assert_eq!(window.find("editor-run").disabled(), Some(true));
    });
    // In the other one nothing had run.
    opened.click(tab(2), cx);
    assert_eq!(
        lower_half(&opened, cx).1,
        "The text is unchanged. Nothing runs until you choose."
    );
    opened.click("editor-source", cx);
    tabs::choose(&opened, "orders-dev, Development", cx);
    opened.look(cx, |window, _| {
        assert_ne!(window.find("editor-run").disabled(), Some(true));
    });
}

#[gpui_kit::test]
fn the_keyboard_alone_removes_a_source(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.press("secondary-1", cx);
    for key in ["delete", "backspace"] {
        opened.press(key, cx);
        assert_focus(&opened, KEEP, cx);
        opened.press("escape", cx);
        assert!(!there(&opened, QUESTION, cx));
        assert_on(&opened, FIRST, cx);
    }
    opened.press("delete", cx);
    // Around in the question, and nowhere else.
    for id in [DO_IT, KEEP, DO_IT] {
        opened.press("tab", cx);
        assert_focus(&opened, id, cx);
    }
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(!is_there(&opened, cx));
    assert_on(&opened, SECOND, cx);
}

#[gpui_kit::test]
fn what_is_said_of_the_password_is_true(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev").tab(1, "", "SELECT 1");
    given.connector.demand_password(PASSWORD);
    let opened = given.open(cx);
    ask(&opened, cx);
    assert_eq!(facts(&opened, cx)[1], "Its password: Tandem has none");
    opened.press("escape", cx);

    opened.click("editor", cx);
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    opened.look(cx, |window, cx| window.input(PASSWORD, cx));
    opened.click(("password-keep", 1usize), cx);
    press("password-connect", &opened, cx);
    ask(&opened, cx);
    assert_eq!(
        facts(&opened, cx)[1],
        "Its password: Is forgotten. It is not in the keychain"
    );
}

/// Whether the sidebar says that the system may have a question.
fn warns(opened: &Opened, cx: &mut TestAppContext) -> bool {
    let foot = says(opened, "schema-foot", cx).unwrap_or_default();
    foot.contains("may ask you now whether Tandem may use its password.")
}

/// The system may have a window of its own open then, and it does not say what for.
#[gpui_kit::test]
fn while_the_keychain_is_asked_the_sidebar_says_why(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    ask(&opened, cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click(DO_IT, cx);
        assert!(!there(opened, QUESTION, cx), "nothing covers the window");
        assert_on(opened, FIRST, cx);
        assert_eq!(
            says(opened, FIRST, cx).as_deref(),
            Some("staging-primary, removing")
        );
        // It cannot be asked twice, and nothing can start on it.
        opened.press("delete", cx);
        assert!(!there(opened, QUESTION, cx));
        opened.look(cx, |window, _| {
            assert_eq!(window.find("editor-run").disabled(), Some(true));
        });
        assert!(!warns(opened, cx), "most are faster");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        assert!(warns(opened, cx));
        // The rest goes on.
        opened.click(SECOND, cx);
        assert!(there(opened, "editor", cx));
    });
    opened.settle(cx);
    assert!(!warns(&opened, cx));
    assert!(!is_there(&opened, cx));
}

#[gpui_kit::test]
fn if_the_keychain_refuses_nothing_is_removed(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.store.lock_keychain(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    assert!(is_there(&opened, cx));
    assert_eq!(
        says(&opened, QUESTION, cx).as_deref(),
        Some("staging-primary was not removed")
    );
    let trouble = says(&opened, "remove-trouble", cx).unwrap();
    assert!(trouble.starts_with("Keychain refused. "), "{trouble}");
    assert!(
        trouble.ends_with(
            "did not let Tandem delete the password. Nothing was removed, and the source works as before."
        ),
        "{trouble}"
    );
    let facts = facts(&opened, cx);
    assert_eq!(
        facts[0],
        "If you still remove it: The password of tester stays in the keychain"
    );
    assert!(facts[1].starts_with("Delete it by hand: In "), "{facts:?}");
    assert!(facts[1].ends_with(", entry “Tandem”"), "{facts:?}");
    assert_eq!(facts[2], "Its account: 3f00c9/source_1");
    assert!(!is_anywhere(PASSWORD, &opened, cx));
    assert_focus(&opened, KEEP, cx);

    // It comes back as often as the keychain refuses.
    press(AGAIN, &opened, cx);
    assert_eq!(
        says(&opened, QUESTION, cx).as_deref(),
        Some("staging-primary was not removed")
    );
    opened.press("escape", cx);
    assert!(!there(&opened, QUESTION, cx));
    assert_on(&opened, FIRST, cx);

    // Whoever asks anew is asked as at first.
    opened.press("delete", cx);
    assert_eq!(
        says(&opened, QUESTION, cx).as_deref(),
        Some("Remove staging-primary?")
    );
    press(DO_IT, &opened, cx);
    opened.store.lock_keychain(false);
    press(AGAIN, &opened, cx);
    assert!(!is_there(&opened, cx));
    assert!(!opened.store.has_any_password(SOURCE));
    assert!(!there(&opened, LINE, cx));
    assert_on(&opened, SECOND, cx);
}

/// It was closed before the keychain was asked, and nobody opens it again by themselves.
#[gpui_kit::test]
fn if_agents_saw_the_source_it_says_that_they_do_not_any_more(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    let open = Command::SetAgentMode {
        source: SOURCE,
        mode: AgentMode::Draft,
        for_production: true,
    };
    opened.send(cx, open).unwrap();
    opened.store.lock_keychain(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    let closed = "Agents: They do not see this source any more";
    assert_eq!(facts(&opened, cx).last().unwrap(), closed);
    press(AGAIN, &opened, cx);
    assert_eq!(facts(&opened, cx).last().unwrap(), closed);
}

#[gpui_kit::test]
fn a_password_that_stays_is_named_until_somebody_hides_it(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.store.lock_keychain(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    press(ALL_THE_SAME, &opened, cx);
    assert!(!is_there(&opened, cx));
    assert!(opened.store.has_password(SOURCE, PASSWORD));
    assert_eq!(
        says(&opened, LINE, cx).as_deref(),
        Some("staging-primary is removed.")
    );
    let all = says(&opened, "line-says", cx).unwrap();
    assert!(
        all.contains("Its password is still in the keychain. Delete it in "),
        "{all}"
    );
    assert!(all.ends_with("entry “Tandem”, account 3f00c9/source_1."));

    // Nobody else knows the name any more, so it stays wherever the person goes.
    opened.click(tab(1), cx);
    assert!(there(&opened, LINE, cx));
    opened
        .send(
            cx,
            Command::CloseTab {
                tab: TabId::new(1002),
            },
        )
        .unwrap();
    assert!(there(&opened, LINE, cx));
    press(("removed-account", 1u64), &opened, cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(copied.as_deref(), Some("3f00c9/source_1"));
    assert_eq!(
        says(&opened, ("removed-account", 1u64), cx).as_deref(),
        Some("Copied")
    );
    opened.press("secondary-1", cx);
    opened.look(cx, |window, cx| {
        for _ in 0..30 {
            if has_focus(window, ("removed-hide", 1u64)) {
                return;
            }
            window.press("tab", cx);
        }
        panic!("no way to the cross");
    });
    opened.press("enter", cx);
    assert!(!there(&opened, LINE, cx));
    opened.look(cx, |window, cx| assert!(window.focused(cx).is_some()));
    assert!(!is_anywhere(PASSWORD, &opened, cx));
}

/// The system would put its question once more to somebody who has just said no to it.
#[gpui_kit::test]
fn who_leaves_the_password_is_not_asked_for_it_again(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.store.lock_keychain(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    opened.store.lock_keychain(false);
    press(ALL_THE_SAME, &opened, cx);
    assert!(!is_there(&opened, cx));
    assert!(opened.store.has_password(SOURCE, PASSWORD));
    assert!(there(&opened, LINE, cx), "it says what is left");
}

/// A Linux without a keychain refuses always, and nobody has ever put a password there.
#[gpui_kit::test]
fn without_a_keychain_a_source_can_go_too(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .tab(1, "", "SELECT 1")
        .open(cx);
    opened.store.lock_keychain(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    let trouble = says(&opened, "remove-trouble", cx).unwrap();
    assert!(
        trouble.contains("Tandem knows of none."),
        "it does not claim that one is there: {trouble}"
    );
    assert!(facts(&opened, cx).is_empty());
    assert_eq!(
        says(&opened, ALL_THE_SAME, cx).as_deref(),
        Some("Remove the source")
    );
    press(ALL_THE_SAME, &opened, cx);
    assert!(!is_there(&opened, cx));
    assert!(!there(&opened, LINE, cx), "there is nothing to delete");
}

#[gpui_kit::test]
fn if_the_disk_refuses_the_same_question_says_so(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.store.fill_disk(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    assert!(is_there(&opened, cx));
    let trouble = says(&opened, "remove-trouble", cx).unwrap();
    assert!(
        trouble.ends_with(
            "The source is still there, but its password is deleted already. Tandem asks for it when it needs it."
        ),
        "{trouble}"
    );
    assert!(!there(&opened, ALL_THE_SAME, cx), "it would not help");
    assert!(facts(&opened, cx).is_empty());
    // Once more, and it is as true as before.
    press(AGAIN, &opened, cx);
    assert_eq!(says(&opened, "remove-trouble", cx).unwrap(), trouble);
    press(KEEP, &opened, cx);
    let password = opened.desk.read_with(cx, |desk, _| {
        desk.workspace().source(SOURCE).unwrap().password
    });
    assert_eq!(password, PasswordState::NotGiven);
    assert_on(&opened, FIRST, cx);

    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    opened.store.fill_disk(false);
    press(AGAIN, &opened, cx);
    assert!(!is_there(&opened, cx));
}

/// Somebody has typed it a moment ago, so Tandem does not ask for it before the next start.
#[gpui_kit::test]
fn if_the_disk_refuses_a_typed_password_works_until_the_end(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev").tab(1, "", "SELECT 1");
    given.connector.demand_password(PASSWORD);
    let opened = given.open(cx);
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    opened.look(cx, |window, cx| window.input(PASSWORD, cx));
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(opened.store.has_password(SOURCE, PASSWORD));
    opened.store.fill_disk(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    let expected = "The source is still there, but its password is deleted from the keychain already. Tandem keeps it until you quit. After that it asks when you use the source.";
    for _ in 0..2 {
        let trouble = says(&opened, "remove-trouble", cx).unwrap();
        assert!(trouble.ends_with(expected), "{trouble}");
        press(AGAIN, &opened, cx);
    }
    press(KEEP, &opened, cx);
    opened.store.fill_disk(false);
    opened
        .desk
        .update(cx, |desk, cx| desk.save_sources_again(cx));
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    let (password, asks) = opened.desk.read_with(cx, |desk, _| {
        let workspace = desk.workspace();
        let asks = workspace.password_question(SOURCE).is_some();
        (workspace.source(SOURCE).unwrap().password, asks)
    });
    assert_eq!((password, asks), (PasswordState::OnlyThisSession, false));
    assert!(!opened.store.has_any_password(SOURCE), "it stays deleted");
}

#[gpui_kit::test]
fn a_password_that_was_not_there_is_not_called_deleted(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.store.fill_disk(true);
    ask(&opened, cx);
    press(DO_IT, &opened, cx);
    let trouble = says(&opened, "remove-trouble", cx).unwrap();
    assert!(
        trouble.ends_with("The source is still there and works as before."),
        "{trouble}"
    );
}

/// The question covers one tab, and the person may look at another one first.
#[gpui_kit::test]
fn the_question_belongs_to_its_tab(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    ask(&opened, cx);
    opened.click(tab(1), cx);
    assert!(!there(&opened, QUESTION, cx));
    assert_focus(&opened, "editor", cx);
    opened.click(tab(0), cx);
    assert!(there(&opened, QUESTION, cx));
    assert_focus(&opened, KEEP, cx);

    // Asked again in another tab, it is there and not here.
    opened.click(tab(1), cx);
    ask(&opened, cx);
    assert!(there(&opened, QUESTION, cx));
    opened.click(tab(0), cx);
    assert!(!there(&opened, QUESTION, cx));

    // Whoever closes the tab has not said that the source may go.
    opened.click(tab(1), cx);
    opened.press("secondary-w", cx);
    opened.settle(cx);
    assert!(!there(&opened, QUESTION, cx));
    assert!(is_there(&opened, cx));
    opened.look(cx, |window, cx| assert!(window.focused(cx).is_some()));
}

/// It is about something that the person wants to know, wherever they are by then.
#[gpui_kit::test]
fn a_refusal_comes_where_the_person_is_now(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.store.lock_keychain(true);
    ask(&opened, cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click(DO_IT, cx);
        opened.click(tab(1), cx);
        assert_focus(opened, "editor", cx);
    });
    opened.settle(cx);
    assert_eq!(
        says(&opened, QUESTION, cx).as_deref(),
        Some("staging-primary was not removed")
    );
    assert_focus(&opened, KEEP, cx);
    // Also if the tab goes: nobody has read it yet.
    opened.press("secondary-w", cx);
    assert!(there(&opened, QUESTION, cx));
    assert_focus(&opened, KEEP, cx);
    opened.press("escape", cx);
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn it_lies_over_the_question_for_a_password(cx: &mut TestAppContext) {
    let given = given().source("logs-dev").tab(3, "logs", "SELECT 4");
    let opened = given.open(cx);
    opened.click(tab(3), cx);
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    assert!(there(&opened, "password-question", cx));
    ask(&opened, cx);
    assert!(!there(&opened, "password-question", cx));
    assert_focus(&opened, KEEP, cx);
    opened.press("escape", cx);
    assert!(there(&opened, "password-question", cx));
    assert_on(&opened, FIRST, cx);

    // Without the source nobody has to answer it any more.
    press_button(&opened, ("source", 3u64), MouseButton::Right, cx);
    tabs::choose(&opened, "Remove…", cx);
    press(DO_IT, &opened, cx);
    assert!(!there(&opened, "password-question", cx));
    assert_eq!(lower_half(&opened, cx).0, "Source removed. Choose another.");
}

#[gpui_kit::test]
fn with_two_sides_it_covers_one(cx: &mut TestAppContext) {
    let given = given().on_the_right();
    let opened = given.open(cx);
    opened.store.lock_keychain(true);
    ask(&opened, cx);
    let on = |side: &'static str, id: gpui_kit::ElementId, cx: &mut TestAppContext| {
        opened.look(cx, |window, _| window.within(side).try_find(id).is_some())
    };
    assert!(on("side-left", QUESTION.into(), cx));
    assert!(!on("side-right", QUESTION.into(), cx));
    press(DO_IT, &opened, cx);
    press(ALL_THE_SAME, &opened, cx);
    assert!(on("side-left", LINE.into(), cx));
    assert!(!on("side-right", LINE.into(), cx));
    // The side goes, and the line does not.
    for _ in 0..2 {
        opened.press("secondary-w", cx);
    }
    assert!(there(&opened, LINE, cx));
}

#[gpui_kit::test]
fn the_menu_names_what_it_does(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    let entries = menu::entries(&opened, cx);
    let (last, can) = entries.last().unwrap();
    assert!(last.starts_with("Remove…") && *can, "{entries:?}");
}
