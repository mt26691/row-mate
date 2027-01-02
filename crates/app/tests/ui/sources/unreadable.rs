//! Stored sources that this version does not understand. They are listed, and all one can do is to remove them.

use crate::{
    sidebar::FIRST,
    support::{Given, Opened},
    tabs::{assert_focus, says, tab, there},
};
use gpui_kit::{ElementId, TestAppContext, test::TestWindowExt};
use tandem_core::{Environment, SourceId};

const ROW: &str = "sources-unusable";
const LIST: &str = "unusable-sources";
const CLOSE: &str = "unusable-close";
const QUESTION: &str = "remove-question";
const ARCHIVE: SourceId = SourceId::new(2);

fn remove(source: u64) -> ElementId {
    ("unusable-remove", source).into()
}

fn given() -> Given {
    let given = Given::new()
        .source("orders-dev")
        .unreadable("reports-archive", Some(Environment::Production))
        .unreadable("loyalty-dev", None)
        .tab(1, "payments", "SELECT 1")
        .tab(2, "monthly totals", "SELECT * FROM monthly_totals");
    given.store.keep_password(ARCHIVE, "pa55-of-nobody");
    given
}

fn press(id: impl Into<ElementId>, opened: &Opened, cx: &mut TestAppContext) {
    opened.click(id, cx);
    opened.settle(cx);
}

fn how_many(opened: &Opened, cx: &mut TestAppContext) -> usize {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().unreadable_sources().len())
}

#[gpui_kit::test]
fn they_are_the_last_row_and_the_keys_lead_there(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    assert_eq!(
        says(&opened, ROW, cx).as_deref(),
        Some("Warning, 2 sources cannot be used")
    );
    opened.press("secondary-1", cx);
    opened.press("down", cx);
    assert_focus(&opened, ROW, cx);
    opened.press("down", cx);
    assert_focus(&opened, ROW, cx);
    opened.press("up", cx);
    assert_focus(&opened, FIRST, cx);
    opened.press("end", cx);
    // There is nothing behind it that could be removed with one key.
    opened.press("delete", cx);
    assert!(!there(&opened, QUESTION, cx));
    opened.press("enter", cx);
    assert_eq!(
        says(&opened, LIST, cx).as_deref(),
        Some("2 sources cannot be used")
    );
    let why = says(&opened, "unusable-why", cx).unwrap();
    assert!(
        why.starts_with("This version does not understand how they connect."),
        "{why}"
    );
    opened.look(cx, |window, _| {
        let archive = window.within(("unusable", 2u64));
        let environment = archive.find(("unusable-environment", 2u64));
        assert_eq!(environment.label(), Some("Production"));
        let other = window.within(("unusable", 3u64));
        let environment = other.try_find(("unusable-environment", 3u64));
        assert!(
            environment.is_none(),
            "it is not known, and nothing is guessed"
        );
    });
    assert_focus(&opened, CLOSE, cx);
    opened.press("escape", cx);
    assert!(!there(&opened, LIST, cx));
    assert_focus(&opened, ROW, cx);
}

#[gpui_kit::test]
fn one_can_be_removed_and_the_list_goes_with_the_last_one(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press(ROW, &opened, cx);
    press(remove(2), &opened, cx);
    assert_eq!(
        says(&opened, QUESTION, cx).as_deref(),
        Some("Remove reports-archive?")
    );
    assert_eq!(
        says(&opened, "question-environment", cx).as_deref(),
        Some("Production")
    );
    assert_eq!(
        says(&opened, "remove-more", cx).as_deref(),
        Some("A newer Tandem will not have it any more either.")
    );
    let fact = |at: usize, cx: &mut TestAppContext| says(&opened, ("remove-fact", at), cx);
    assert_eq!(
        fact(0, cx).as_deref(),
        Some("1 open tab: Keeps its text and asks for another source")
    );
    assert_eq!(
        fact(1, cx).as_deref(),
        Some("Its password: Is deleted from the keychain")
    );
    opened.press("escape", cx);
    assert!(there(&opened, LIST, cx), "one step back");
    assert_focus(&opened, remove(2), cx);

    opened.press("enter", cx);
    press("remove-do-it", &opened, cx);
    assert_eq!(how_many(&opened, cx), 1);
    assert!(!opened.store.has_any_password(ARCHIVE));
    assert_eq!(
        says(&opened, LIST, cx).as_deref(),
        Some("1 source cannot be used")
    );
    assert_focus(&opened, CLOSE, cx);

    press(remove(3), &opened, cx);
    press("remove-do-it", &opened, cx);
    assert_eq!(how_many(&opened, cx), 0);
    assert!(!there(&opened, LIST, cx) && !there(&opened, ROW, cx));
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn while_one_goes_its_button_says_so(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press(ROW, &opened, cx);
    press(remove(2), &opened, cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("remove-do-it", cx);
        assert_eq!(how_many(opened, cx), 2);
        opened.look(cx, |window, _| {
            let button = window.find(remove(2));
            assert_eq!(button.disabled(), Some(true));
            assert!(button.label().unwrap().starts_with("Removing…"));
        });
        assert_focus(opened, remove(2), cx);
        // The focus is not lost in a button that is off.
        opened.press("escape", cx);
        assert!(!there(opened, LIST, cx));
        assert_focus(opened, ROW, cx);
    });
    opened.settle(cx);
    assert_eq!(how_many(&opened, cx), 1);
    assert_focus(&opened, ROW, cx);
}

/// Nobody knows whether it had a password, so nobody says that it had one.
#[gpui_kit::test]
fn a_refusal_says_only_what_is_known(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.store.lock_keychain(true);
    press(ROW, &opened, cx);
    press(remove(2), &opened, cx);
    press("remove-do-it", &opened, cx);
    assert_eq!(
        says(&opened, QUESTION, cx).as_deref(),
        Some("reports-archive was not removed")
    );
    assert_eq!(
        says(&opened, ("remove-fact", 0usize), cx).as_deref(),
        Some("If you still remove it: Its password stays in the keychain, if it has one")
    );
    press("remove-all-the-same", &opened, cx);
    assert_eq!(how_many(&opened, cx), 1);
    let line = says(&opened, "line-says", cx).unwrap();
    assert!(
        line.starts_with(
            "reports-archive is removed. If it had a password, that is still in the keychain."
        ),
        "{line}"
    );
}

#[gpui_kit::test]
fn a_tab_on_one_of_them_says_why_it_cannot_run(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.click(tab(1), cx);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("This version cannot use reports-archive")
    );
    assert_eq!(
        says(&opened, "run-more", cx).as_deref(),
        Some("The text is unchanged. Choose another source, or install the newest Tandem.")
    );
    assert_eq!(
        says(&opened, "editor-source", cx).as_deref(),
        Some("Choose a source")
    );
    opened.look(cx, |window, _| {
        assert_eq!(window.find("editor-run").disabled(), Some(true));
    });
}

#[gpui_kit::test]
fn they_are_listed_also_if_there_is_no_other_source(cx: &mut TestAppContext) {
    let opened = Given::new()
        .unreadable("reports-archive", Some(Environment::Production))
        .open(cx);
    assert!(there(&opened, "start-enter", cx) && there(&opened, "sources-none", cx));
    opened.press("secondary-1", cx);
    assert_focus(&opened, ROW, cx);
    opened.press("enter", cx);
    assert!(there(&opened, LIST, cx));
    opened.press("escape", cx);
    press(ROW, &opened, cx);
    press(remove(1), &opened, cx);
    press("remove-do-it", &opened, cx);
    assert!(!there(&opened, ROW, cx));
    opened.look(cx, |window, cx| assert!(window.focused(cx).is_some()));
}
