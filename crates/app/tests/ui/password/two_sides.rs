//! The window shows two tabs, and one or both of them wait for a password.

use super::{PASSWORD, RUN, given, type_in};
use crate::{
    editor::sent,
    support::{Given, Opened},
    tabs::tab,
};
use gpui_kit::{TestAppContext, test::TestWindowExt};
use tandem_core::{Environment, Side, TabId};
use tandem_testkit::{Gate, script};

const LEFT: &str = "side-left";
const RIGHT: &str = "side-right";
const OTHER_SIDE: &str = "ctrl-alt-\\";

/// One tab on each side, each on a source of its own. The focus is on the left.
fn two_sources() -> Given {
    let given = Given::new()
        .source_of("prod-primary", Environment::Production)
        .source_of("staging-primary", Environment::Staging)
        .tab(1, "check order 8841", "SELECT 1")
        .tab(2, "payments", "SELECT 2")
        .on_the_right();
    given.connector.demand_password(PASSWORD);
    given
}

/// The title of the question on this side.
fn asks(opened: &Opened, side: &'static str, cx: &mut TestAppContext) -> Option<String> {
    opened.look(cx, |window, _| {
        let question = window.within(side).try_find("password-question")?;
        question.label().map(str::to_owned)
    })
}

#[track_caller]
fn assert_in(opened: &Opened, side: &'static str, id: &'static str, cx: &mut TestAppContext) {
    opened.look(cx, |window, _| {
        let element = window.within(side).find(id);
        assert_eq!(element.focused(), Some(true), "{id} on {side}");
    });
}

/// Whether the next key goes into the question of this side.
fn in_field(opened: &Opened, side: &'static str, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| {
        window.within(side).find("password").focused() == Some(true)
    })
}

fn side(opened: &Opened, cx: &mut TestAppContext) -> Side {
    let desk = &opened.desk;
    desk.read_with(cx, |desk, _| desk.workspace().layout().focused)
}

fn text(opened: &Opened, tab: u64, cx: &mut TestAppContext) -> String {
    opened.desk.read_with(cx, |desk, _| {
        let tab = desk.workspace().tab(TabId::new(tab)).unwrap();
        tab.text.to_string()
    })
}

#[gpui_kit::test]
fn each_side_asks_for_its_own_source_and_only_one_takes_the_keys(cx: &mut TestAppContext) {
    let opened = two_sources().open(cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    assert_eq!(
        asks(&opened, RIGHT, cx),
        None,
        "it covers only its own side"
    );
    opened.press(OTHER_SIDE, cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    assert_eq!(
        asks(&opened, LEFT, cx).as_deref(),
        Some("Password for prod-primary")
    );
    assert_eq!(
        asks(&opened, RIGHT, cx).as_deref(),
        Some("Password for staging-primary")
    );

    // What is typed on one side stays there.
    type_in("pa55", &opened, cx);
    opened.press(OTHER_SIDE, cx);
    assert!(in_field(&opened, LEFT, cx) && !in_field(&opened, RIGHT, cx));
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 1"]);
    assert_eq!(asks(&opened, LEFT, cx), None);
    assert!(asks(&opened, RIGHT, cx).is_some(), "it still waits");
    assert_in(&opened, LEFT, "editor", cx);

    // By the mouse, wherever on that side it is.
    opened.look(cx, |window, cx| {
        window.within(RIGHT).click("question-title", cx);
    });
    opened.settle(cx);
    assert_eq!(side(&opened, cx), Side::Right);
    assert!(in_field(&opened, RIGHT, cx));
    opened.press("end", cx);
    type_in("-of-nobody", &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(asks(&opened, RIGHT, cx), None);
    assert_eq!(sent(&opened), ["SELECT 1", "SELECT 2"]);
    assert_eq!(side(&opened, cx), Side::Right);
}

#[gpui_kit::test]
fn a_question_on_the_other_side_leaves_the_person_alone(cx: &mut TestAppContext) {
    let gate = Gate::new();
    let given = two_sources();
    given.connector.on_connect(script().hold(&gate));
    let opened = given.open(cx);
    opened.press(RUN, cx);
    opened.press(OTHER_SIDE, cx);
    gate.open();
    opened.settle(cx);
    assert!(asks(&opened, LEFT, cx).is_some());
    assert_eq!(side(&opened, cx), Side::Right);
    type_in("x", &opened, cx);
    assert_eq!(text(&opened, 1002, cx).replace("SELECT 2", ""), "x");
    assert_eq!(text(&opened, 1001, cx), "SELECT 1");
    assert!(!in_field(&opened, LEFT, cx));
}

#[gpui_kit::test]
fn the_way_to_the_question_leads_to_the_other_side(cx: &mut TestAppContext) {
    // Three tabs of one source. The one that asks is on the right, behind another.
    let opened = given()
        .on_the_right()
        .tab(1, "refunds", "SELECT 3")
        .on_the_right()
        .open(cx);
    opened.click(tab(1), cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    assert!(in_field(&opened, RIGHT, cx));
    opened.click(tab(2), cx);
    opened.press(OTHER_SIDE, cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    assert_eq!(side(&opened, cx), Side::Left);
    assert_eq!(asks(&opened, LEFT, cx), None);
    assert_eq!(asks(&opened, RIGHT, cx), None, "its tab is behind another");
    for behind in [true, false] {
        // The second time the question can be seen, and the focus alone goes there.
        assert_eq!(asks(&opened, RIGHT, cx).is_none(), behind);
        opened.click("run-password", cx);
        opened.settle(cx);
        assert_eq!(side(&opened, cx), Side::Right);
        assert!(in_field(&opened, RIGHT, cx));
        opened.press(OTHER_SIDE, cx);
        assert_eq!(side(&opened, cx), Side::Left);
    }
}

#[gpui_kit::test]
fn nobody_gets_below_the_question_from_the_other_side(cx: &mut TestAppContext) {
    let opened = two_sources().open(cx);
    opened.press(OTHER_SIDE, cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    assert!(in_field(&opened, RIGHT, cx));
    opened.press(OTHER_SIDE, cx);
    assert_in(&opened, LEFT, "editor", cx);
    // Forwards from the results, because in the text Tab is a letter, and backwards from the sidebar.
    for (from, key) in [("f6", "tab"), ("secondary-1", "shift-tab")] {
        opened.press(from, cx);
        for step in 0.. {
            assert!(step < 40, "the way does not lead there");
            opened.press(key, cx);
            opened.look(cx, |window, cx| {
                assert!(window.focused(cx).is_some(), "the focus is lost");
                for below in ["editor", "editor-run", "editor-source"] {
                    let below = window.within(RIGHT).find(below);
                    assert_ne!(below.focused(), Some(true));
                }
            });
            if in_field(&opened, RIGHT, cx) {
                break;
            }
        }
        assert_eq!(side(&opened, cx), Side::Right);
        opened.press(OTHER_SIDE, cx);
    }
    opened.press(OTHER_SIDE, cx);
    type_in("x", &opened, cx);
    assert_eq!(text(&opened, 1002, cx), "SELECT 2");
}
