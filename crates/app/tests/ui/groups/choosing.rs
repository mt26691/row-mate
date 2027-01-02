//! The field that gives a source its group, over the tree.

use super::*;
use crate::tabs::{self, assert_focus, press_button};
use gpui_kit::{MouseButton, component::WindowExt};

const FIELD: &str = "group";

fn entries(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.look(cx, |window, _| {
        let all = window.find_all_by_role(Role::ListBoxOption);
        let line = |entry: &ElementSnapshot| {
            let on = if entry.selected() == Some(true) {
                "* "
            } else {
                ""
            };
            format!("{on}{}", entry.label().unwrap())
        };
        all.iter().map(line).collect()
    })
}

#[gpui_kit::test]
fn the_key_opens_the_field_and_enter_puts_the_source_there(cx: &mut TestAppContext) {
    let opened = given()
        .layout(|layout| layout.folded = vec![named("prod")])
        .open(cx);
    go_to(&opened, STAGING, cx);
    opened.press("secondary-g", cx);
    assert_focus(&opened, FIELD, cx);
    assert_eq!(
        says(&opened, "group-choose", cx).as_deref(),
        Some("Group of staging-primary")
    );
    assert_eq!(
        entries(&opened, cx),
        ["No group", "prod, 2 sources", "* test, 2 sources"]
    );
    opened.press("up", cx);
    assert_eq!(
        says(&opened, "group-told", cx).as_deref(),
        Some("prod, 2 sources")
    );
    opened.press("enter", cx);
    // In the order in which they were added, and its group unfolds so that one sees it.
    assert_eq!(
        rows(&opened, cx),
        [
            "> checkout_dev",
            "v prod, group, 3 sources",
            "> prod-replica, Production",
            "> staging-primary",
            "> prod-primary, Production",
            "v test, group, 1 source",
            "> refund-rehearsal, Production",
        ]
    );
    assert_on(&opened, STAGING, cx);
    assert_eq!(told(&opened, cx), "staging-primary is in prod now");
    assert_eq!(opened.connector.connections(), 0);

    // Undo folds it again too.
    opened.press("secondary-z", cx);
    assert_eq!(group_of(&opened, 3, cx).as_deref(), Some("test"));
    assert_eq!(folded(&opened, cx), ["prod"]);
    assert_on(&opened, STAGING, cx);
    assert_eq!(foot(&opened, cx), None);
}

#[gpui_kit::test]
fn a_name_that_does_not_exist_makes_a_group(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    go_to(&opened, LOOSE, cx);
    opened.press("secondary-g", cx);
    write(&opened, "kho hàng", cx);
    assert_eq!(entries(&opened, cx), ["* New group “kho hàng”"]);
    opened.press("enter", cx);
    assert_eq!(group_of(&opened, 1, cx).as_deref(), Some("kho hàng"));
    assert_eq!(
        rows(&opened, cx)[..2],
        ["v kho hàng, group, 1 source", "> checkout_dev"]
    );
    assert_on(&opened, LOOSE, cx);
    opened.click("schema-foot/0", cx);
    assert_eq!(rows(&opened, cx), ALL);
    assert_on(&opened, LOOSE, cx);
}

#[gpui_kit::test]
fn what_is_typed_finds_the_names_that_exist_in_any_spelling(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    go_to(&opened, LOOSE, cx);
    opened.press("secondary-g", cx);
    write(&opened, "es", cx);
    assert_eq!(
        entries(&opened, cx),
        ["* test, 2 sources", "New group “es”"]
    );
    write(&opened, " TEST ", cx);
    assert_eq!(entries(&opened, cx), ["* test, 2 sources"]);
    opened.press("enter", cx);
    assert_eq!(group_of(&opened, 1, cx).as_deref(), Some("test"));
}

#[gpui_kit::test]
fn no_group_takes_the_source_out(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press_button(&opened, REHEARSAL, MouseButton::Right, cx);
    tabs::choose(&opened, "Group…", cx);
    opened.press("up up", cx);
    opened.press("enter", cx);
    assert_eq!(group_of(&opened, 5, cx), None);
    assert_eq!(told(&opened, cx), "refund-rehearsal has no group now");
    assert_eq!(
        foot(&opened, cx).as_deref(),
        Some("refund-rehearsal has no group now.")
    );
}

#[gpui_kit::test]
fn the_mouse_chooses_too(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    go_to(&opened, LOOSE, cx);
    opened.press("secondary-g", cx);
    opened.look(cx, |window, cx| window.click(("group-entry", 2_usize), cx));
    assert_eq!(group_of(&opened, 1, cx).as_deref(), Some("test"));
    assert!(!there(&opened, "group-choose", cx));
}

#[gpui_kit::test]
fn escape_and_a_press_elsewhere_change_nothing(cx: &mut TestAppContext) {
    let opened = given().tab(1, "refunds", "SELECT 1").open(cx);
    go_to(&opened, STAGING, cx);
    opened.press("secondary-g", cx);
    write(&opened, "prod", cx);
    opened.press("escape", cx);
    assert!(!there(&opened, "group-choose", cx));
    assert_on(&opened, STAGING, cx);

    opened.press("secondary-g", cx);
    write(&opened, "prod", cx);
    opened.click("editor", cx);
    assert!(!there(&opened, "group-choose", cx));
    assert_focus(&opened, "editor", cx);
    assert_eq!(rows(&opened, cx), ALL);
}

#[gpui_kit::test]
fn a_name_that_cannot_be_one_says_why(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    go_to(&opened, LOOSE, cx);
    opened.press("secondary-g", cx);
    write(&opened, &"a".repeat(41), cx);
    assert_eq!(
        says(&opened, "group-note", cx).as_deref(),
        Some("This name is too long. It can have 40 characters.")
    );
    assert!(entries(&opened, cx).is_empty());
    opened.press("enter", cx);
    assert_focus(&opened, FIELD, cx);
    assert_eq!(group_of(&opened, 1, cx), None);
}

/// Telex: "hang" and "f" become "hàng", underlined until something ends it.
#[gpui_kit::test]
fn enter_only_ends_a_composition(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    go_to(&opened, LOOSE, cx);
    opened.press("secondary-g", cx);
    opened.look(cx, |window, cx| {
        let input = window.focused_input(cx).unwrap();
        let input = input.as_input().unwrap().clone();
        let handler = gpui_kit::ElementInputHandler::new(Default::default(), input);
        gpui_kit::test::TestInput::new(handler, window).compose_text(None, "hàng", Some(4..4), cx);
    });
    assert_eq!(entries(&opened, cx), ["* New group “hàng”"]);
    for key in ["enter", "escape"] {
        opened.press(key, cx);
        assert_focus(&opened, FIELD, cx);
    }
}

/// There the key is free for what an editor does with it.
#[gpui_kit::test]
fn in_a_statement_the_key_is_not_about_groups(cx: &mut TestAppContext) {
    let opened = given().tab(3, "refunds", "SELECT 1").open(cx);
    assert_focus(&opened, "editor", cx);
    opened.press("secondary-g", cx);
    assert!(!there(&opened, "group-choose", cx));
    assert_focus(&opened, "editor", cx);
    // Nor on a group, which is in none.
    go_to(&opened, PROD, cx);
    opened.press("secondary-g", cx);
    assert!(!there(&opened, "group-choose", cx));
}

#[gpui_kit::test]
fn a_source_that_is_being_removed_stays_where_it_is(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    go_to(&opened, STAGING, cx);
    opened.press("secondary-g", cx);
    opened.without_runtime(cx, |cx, opened| {
        remove(opened, 3, cx);
        assert!(!there(opened, "group-choose", cx), "the field goes");
        opened.look(cx, |window, _| assert!(is_on(window, STAGING)));
        opened.press("secondary-g", cx);
        assert!(
            !there(opened, "group-choose", cx),
            "and does not come again"
        );
    });
}
