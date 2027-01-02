//! Whoever presses Enter twice by mistake. The button or the row has gone after the first one, and what has the focus now
//! must do nothing with the second. The same if it went by itself just before somebody pressed.
//!
//! The pages of agents and of masked columns have such tests of their own.

use crate::{
    sidebar::FIRST as SOURCE,
    support::{Given, Opened, has_focus},
    tabs::{assert_focus, choose, press, press_button, says, there, three},
};
use gpui_kit::{ElementId, MouseButton, TestAppContext, test::TestWindowExt};
use std::time::Duration;
use tandem_core::{AgentMode, Command, Environment, SourceId};
use tandem_runtime::CatalogScope;
use tandem_testkit::{database_error, script};

const PASSWORD: &str = "pa55-of-nobody";
const PANE: &str = "pane";

/// Presses this with Enter, and then Enter and Space for nothing. Whatever can be seen or heard stays as it was, and
/// nothing is sent.
#[track_caller]
fn assert_once(id: impl Into<ElementId>, opened: &Opened, cx: &mut TestAppContext) {
    walk_to(id, opened, cx);
    press(opened, &["enter"], cx);
    opened.settle(cx);
    assert_no_key_acts(opened, cx);
}

#[track_caller]
fn assert_no_key_acts(opened: &Opened, cx: &mut TestAppContext) {
    let now = |cx: &mut TestAppContext| {
        let desk = opened.desk.read_with(cx, |desk, _| {
            let workspace = desk.workspace();
            let texts = workspace.tabs().iter().map(|tab| tab.text.to_string());
            let sources = workspace.sources().map(|source| format!("{source:?}"));
            (texts.collect::<Vec<_>>(), sources.collect::<Vec<_>>())
        });
        let heard = opened.for_screen_reader(cx);
        let focus = opened.look(cx, |window, cx| {
            let focus = window.focused(cx).expect("nobody has the focus");
            assert!(focus.is_rendered(window), "it is not there any more");
            focus
        });
        let focus_is_told = !heard["gpui_focus"].is_null();
        assert!(focus_is_told, "a screen reader does not know where it is");
        let sent = opened.connector.statements();
        (heard["nodes"].clone(), focus, desk, sent)
    };
    let before = now(cx);
    for key in ["enter", "space", "enter"] {
        press(opened, &[key], cx);
        opened.settle(cx);
        assert_eq!(now(cx), before, "{key} did something");
    }
}

/// With the Tab key, and out of the text and the rows without it: it means something else there.
#[track_caller]
fn walk_to(id: impl Into<ElementId>, opened: &Opened, cx: &mut TestAppContext) {
    let id = id.into();
    for _ in 0..60 {
        let is_there = opened.look(cx, |window, cx| {
            let there = window.try_find(id.clone());
            let is_there = there.is_some_and(|there| there.focused() == Some(true));
            let has_it = |id: &'static str| {
                let there = window.try_find(id);
                there.is_some_and(|there| there.focused() == Some(true))
            };
            if !is_there {
                match has_it("editor") || has_it("table") {
                    true => window.focus_next(cx),
                    false => window.press("tab", cx),
                }
            }
            is_there
        });
        if is_there {
            return;
        }
    }
    panic!("no way to {id:?}");
}

fn click(id: impl Into<ElementId>, opened: &Opened, cx: &mut TestAppContext) {
    opened.click(id, cx);
    opened.settle(cx);
}

/// Two sources, and a tab on the first one, whose password is stored.
fn given() -> Given {
    let given = Given::new()
        .source_of("staging-primary", Environment::Staging)
        .password(PASSWORD)
        .source("orders-dev")
        .tab(1, "feature flags", "SELECT 1");
    given.connector.demand_password(PASSWORD);
    given
}

/// The password was typed, and the keychain did not take it.
fn not_stored(cx: &mut TestAppContext) -> Opened {
    let given = Given::new()
        .source("orders-dev")
        .tab(1, "feature flags", "SELECT 1");
    given.connector.demand_password(PASSWORD);
    let opened = given.open(cx);
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    opened.store.lock_keychain(true);
    opened.look(cx, |window, cx| window.input(PASSWORD, cx));
    press(&opened, &["enter"], cx);
    opened.settle(cx);
    assert!(there(&opened, "unstored", cx));
    opened
}

fn remove(opened: &Opened, cx: &mut TestAppContext) {
    press_button(opened, SOURCE, MouseButton::Right, cx);
    choose(opened, "Remove…", cx);
}

// ------------------------------------------------------------ removing a source

#[gpui_kit::test]
fn a_source_is_removed_and_the_next_one_is_only_beside_it(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    remove(&opened, cx);
    assert_once("remove-do-it", &opened, cx);
    assert!(!there(&opened, SOURCE, cx));
    assert_focus(&opened, "sources", cx);
    // The first arrow key chooses the row that stands there.
    press(&opened, &["down", "delete"], cx);
    let asks = says(&opened, "remove-question", cx);
    assert_eq!(asks.as_deref(), Some("Remove orders-dev?"));
}

#[gpui_kit::test]
fn a_source_whose_password_stays_goes_only_once(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.store.lock_keychain(true);
    remove(&opened, cx);
    click("remove-do-it", &opened, cx);
    assert_once("remove-all-the-same", &opened, cx);
    assert!(!there(&opened, SOURCE, cx));
    assert_once(("removed-hide", 1_u64), &opened, cx);
    assert_focus(&opened, PANE, cx);
}

/// The row goes while somebody reads what is beside it.
#[gpui_kit::test]
fn a_row_that_goes_by_itself_leaves_the_keys_to_none(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press(&opened, &["secondary-1"], cx);
    for source in [1, 2] {
        let gone = Command::RemoveSource {
            source: SourceId::new(source),
            leave_password: true,
        };
        opened.send(cx, gone).unwrap();
        opened.settle(cx);
        assert_no_key_acts(&opened, cx);
    }
    assert_focus(&opened, "sidebar", cx);
}

#[gpui_kit::test]
fn sources_that_nobody_understands_go_one_by_one(cx: &mut TestAppContext) {
    let opened = given()
        .unreadable("reports-archive", Some(Environment::Production))
        .unreadable("loyalty-dev", None)
        .open(cx);
    click("sources-unusable", &opened, cx);
    for source in [3_u64, 4] {
        click(("unusable-remove", source), &opened, cx);
        assert_once("remove-do-it", &opened, cx);
    }
    assert!(!there(&opened, "unusable-sources", cx));
    assert_focus(&opened, PANE, cx);
}

// ------------------------------------------------------------ the lines above the tabs

#[gpui_kit::test]
fn that_agents_do_not_see_it_any_more_is_hidden_once(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    for mode in [AgentMode::Draft, AgentMode::Off] {
        let set = Command::SetAgentMode {
            source: SourceId::new(1),
            mode,
            for_production: false,
        };
        opened.send(cx, set).unwrap();
        opened.settle(cx);
    }
    assert!(there(&opened, "agents-off", cx));
    press(&opened, &["secondary-1"], cx);
    assert_once("agents-off-hide", &opened, cx);
    assert!(!there(&opened, "agents-off", cx));
    assert_focus(&opened, PANE, cx);
}

#[gpui_kit::test]
fn a_line_that_is_hidden_leaves_the_keys_beside_the_text(cx: &mut TestAppContext) {
    let opened = not_stored(cx);
    press(&opened, &["secondary-1"], cx);
    assert_once("unstored-hide", &opened, cx);
    assert!(!there(&opened, "unstored", cx));
    assert_focus(&opened, PANE, cx);
    press(&opened, &["down"], cx);
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_password_that_is_stored_at_last_takes_its_line_away(cx: &mut TestAppContext) {
    let opened = not_stored(cx);
    opened.store.lock_keychain(false);
    press(&opened, &["secondary-1"], cx);
    assert_once("unstored-again", &opened, cx);
    assert!(!there(&opened, "unstored", cx));
    assert!(opened.store.has_password(SourceId::new(1), PASSWORD));
    assert_focus(&opened, PANE, cx);
}

#[gpui_kit::test]
fn the_line_about_the_disk_goes_as_soon_as_there_is_room(cx: &mut TestAppContext) {
    for by_key in [true, false] {
        let given = three();
        given.store.fill_disk(true);
        let opened = given.open(cx);
        opened.pass(cx, Duration::from_millis(600));
        // The way there leads through the results, so they have the keys afterwards and not the text.
        walk_to("storage-again", &opened, cx);
        opened.store.fill_disk(false);
        match by_key {
            true => assert_once("storage-again", &opened, cx),
            false => {
                opened.pass(cx, Duration::from_secs(5));
                assert_no_key_acts(&opened, cx);
            }
        }
        assert!(!there(&opened, "storage", cx));
        assert_focus(&opened, "grid", cx);
        opened.close_window(cx);
    }
}

// ------------------------------------------------------------ the form of a source

fn write(field: &'static str, text: &str, opened: &Opened, cx: &mut TestAppContext) {
    opened.click(field, cx);
    opened.look(cx, |window, cx| {
        window.press("secondary-a", cx);
        window.input(text, cx);
    });
}

/// A form in which everything is filled that is needed.
fn form(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    opened.click("sidebar-add", cx);
    for (field, text) in [
        ("form-label", "billing-dev"),
        ("form-host", "db.example.com"),
        ("form-database", "billing"),
        ("form-role", "tester"),
    ] {
        write(field, text, &opened, cx);
    }
    opened.click(("form-environment", 0_usize), cx);
    opened
}

fn edit(opened: &Opened, cx: &mut TestAppContext) {
    press_button(opened, SOURCE, MouseButton::Right, cx);
    choose(opened, "Edit…", cx);
}

#[gpui_kit::test]
fn a_source_is_saved_once_and_nothing_runs_or_opens_by_it(cx: &mut TestAppContext) {
    let opened = form(given(), cx);
    assert_once("form-save", &opened, cx);
    assert!(there(&opened, "form-added", cx));
    // It is greyed, and the Tab key goes on from there.
    assert_focus(&opened, "form-save", cx);
    press(&opened, &["tab"], cx);
    opened.look(cx, |window, _| assert!(!has_focus(window, "form-save")));

    let opened = given().open(cx);
    edit(&opened, cx);
    write("form-database", "billing", &opened, cx);
    assert_once("form-save", &opened, cx);
    assert_eq!(opened.connector.connections(), 0);
}

#[gpui_kit::test]
fn what_goes_from_the_form_leaves_the_keys_in_it(cx: &mut TestAppContext) {
    // The password is stored at last.
    let opened = form(given(), cx);
    opened.store.lock_keychain(true);
    write("form-password", PASSWORD, &opened, cx);
    click("form-save", &opened, cx);
    opened.store.lock_keychain(false);
    assert_once("form-store", &opened, cx);
    assert!(!there(&opened, "form-store", cx));
    assert_focus(&opened, "form-password-row", cx);

    // What is said about an old password is hidden.
    let opened = given().open(cx);
    opened.store.lock_keychain(true);
    edit(&opened, cx);
    opened.click("form-forget", cx);
    click("form-save", &opened, cx);
    assert_once("form-saved-hide", &opened, cx);
    assert_focus(&opened, "form", cx);

    // The connections from before are closed.
    let opened = given().open(cx);
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    edit(&opened, cx);
    write("form-database", "billing", &opened, cx);
    click("form-save", &opened, cx);
    assert_once("form-connections", &opened, cx);
    assert_eq!(opened.connector.open_sessions(), 0);
    assert_focus(&opened, "form", cx);
}

#[gpui_kit::test]
fn a_form_that_closes_leaves_the_keys_beside_the_text(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    edit(&opened, cx);
    assert_once("form-close", &opened, cx);
    assert_focus(&opened, PANE, cx);

    edit(&opened, cx);
    write("form-database", "billing", &opened, cx);
    press(&opened, &["secondary-w"], cx);
    assert_once("leave-without-saving", &opened, cx);
    assert!(!there(&opened, "form", cx));
    assert_focus(&opened, PANE, cx);

    // Without a tab below it there is the start, whose button opens one.
    let opened = Given::new().source("orders-dev").open(cx);
    edit(&opened, cx);
    assert_once("form-close", &opened, cx);
    assert_focus(&opened, "start", cx);
}

// ------------------------------------------------------------ the tree

#[gpui_kit::test]
fn a_message_in_the_tree_is_read_again_once(cx: &mut TestAppContext) {
    let given = given();
    let fails = script().fail(database_error("57014", "canceling statement"));
    given.connector.on_catalog(CatalogScope::Schemas, fails);
    let opened = given.open(cx);
    press(&opened, &["secondary-1", "right"], cx);
    opened.settle(cx);
    let again = "1/message/0";
    let is_wrong = |cx: &mut TestAppContext| {
        let source = says(&opened, SOURCE, cx).unwrap();
        source.ends_with("could not be read")
    };
    assert!(is_wrong(cx));
    opened.connector.on_catalog(CatalogScope::Schemas, script());
    assert_once(again, &opened, cx);
    assert!(!is_wrong(cx));
    assert_focus(&opened, "sources", cx);
}

fn in_groups() -> Given {
    Given::new()
        .source_of("checkout_dev", Environment::Local)
        .source_of("prod-replica", Environment::Production)
        .in_group("prod")
        .source_of("staging-primary", Environment::Staging)
        .in_group("test")
        .tab(1, "feature flags", "SELECT 1")
}

fn group_of(source: u64, opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().source(SourceId::new(source)).unwrap();
        source.group.as_ref().map(|group| group.as_str().to_owned())
    })
}

/// One more Enter would fold what has just got its name.
#[gpui_kit::test]
fn what_is_done_to_a_group_is_done_once(cx: &mut TestAppContext) {
    const GROUP: &str = "group/test";
    // Another name.
    let opened = in_groups().open(cx);
    press_button(&opened, GROUP, MouseButton::Right, cx);
    choose(&opened, "Rename", cx);
    assert_focus(&opened, "group-name", cx);
    opened.look(cx, |window, cx| {
        window.press("secondary-a", cx);
        window.input("rehearsal", cx);
    });
    assert_once("group-name", &opened, cx);
    assert_eq!(group_of(3, &opened, cx).as_deref(), Some("rehearsal"));
    // And back again.
    assert_once("schema-foot/0", &opened, cx);
    assert_eq!(group_of(3, &opened, cx).as_deref(), Some("test"));

    // No group any more.
    press_button(&opened, GROUP, MouseButton::Right, cx);
    choose(&opened, "Ungroup, keeps 1 source", cx);
    assert_no_key_acts(&opened, cx);
    assert_eq!(group_of(3, &opened, cx), None);
    assert_once("schema-foot/0", &opened, cx);
    assert_eq!(group_of(3, &opened, cx).as_deref(), Some("test"));

    // A group for a source.
    press(&opened, &["home", "secondary-g"], cx);
    assert_focus(&opened, "group", cx);
    opened.look(cx, |window, cx| window.input("prod", cx));
    assert_once("group", &opened, cx);
    assert_eq!(group_of(1, &opened, cx).as_deref(), Some("prod"));
}

#[gpui_kit::test]
fn a_filter_that_is_cleared_opens_nothing(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press(&opened, &["secondary-1"], cx);
    opened.look(cx, |window, cx| window.input("o", cx));
    assert_focus(&opened, "schema-filter", cx);
    assert_once("schema-clear", &opened, cx);
    assert!(!there(&opened, "schema-filter", cx));
    assert_focus(&opened, "sources", cx);
}

// ------------------------------------------------------------ results

#[gpui_kit::test]
fn a_button_of_the_results_leaves_the_keys_in_the_rows(cx: &mut TestAppContext) {
    let given = Given::new()
        .source("orders-dev")
        .tab(1, "payments", "SELECT 1");
    given.connector.on("SELECT 1", script().rows(750));
    let opened = given.open(cx);
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, Duration::from_millis(50));
    walk_to("load-more", &opened, cx);
    press(&opened, &["enter"], cx);
    opened.pass(cx, Duration::from_millis(50));
    assert_no_key_acts(&opened, cx);
    let state = says(&opened, "run-state", cx);
    assert_eq!(state.as_deref(), Some("750 rows, all loaded"));
    assert_focus(&opened, "table", cx);
}
