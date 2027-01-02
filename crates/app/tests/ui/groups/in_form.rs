//! The group in the form of a source, and the groups in the list of sources above a tab.

use super::*;
use crate::tabs::{self, assert_focus, press_button};
use gpui_kit::MouseButton;
use tandem_core::Command;

const FIELD: &str = "group";

fn edit(opened: &Opened, source: (&'static str, u64), entry: &str, cx: &mut TestAppContext) {
    press_button(opened, source, MouseButton::Right, cx);
    tabs::choose(opened, entry, cx);
}

fn value(opened: &Opened, cx: &mut TestAppContext) -> String {
    opened.look(cx, |window, _| {
        window.find(FIELD).value().unwrap_or_default().to_owned()
    })
}

fn note(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    says(opened, "group-note", cx)
}

fn is_listed(opened: &Opened, cx: &mut TestAppContext) -> bool {
    there(opened, "group-list", cx)
}

#[gpui_kit::test]
fn a_new_source_gets_its_group_and_unfolds_it(cx: &mut TestAppContext) {
    let opened = given()
        .layout(|layout| layout.folded = vec![named("prod")])
        .open(cx);
    opened.click("sidebar-add", cx);
    for (field, text) in [
        ("form-label", "orders-dev"),
        ("form-host", "localhost"),
        ("form-database", "orders"),
        ("form-role", "tester"),
    ] {
        opened.click(field, cx);
        write(&opened, text, cx);
    }
    opened.click("form-label", cx);
    opened.press("tab", cx);
    assert_focus(&opened, FIELD, cx);
    assert!(
        !is_listed(&opened, cx),
        "who only passes by is not disturbed"
    );
    assert_eq!(note(&opened, cx), None);
    opened.press("down", cx);
    assert!(is_listed(&opened, cx));
    opened.press("down", cx);
    opened.press("enter", cx);
    assert!(!is_listed(&opened, cx));
    assert_eq!(value(&opened, cx), "prod");
    assert_eq!(
        note(&opened, cx).as_deref(),
        Some(
            "A group only sorts the list. The environment decides what Tandem asks before it runs."
        )
    );
    // Now it is the Enter of the form.
    opened.press("enter", cx);
    assert_eq!(
        newest(&opened, cx),
        ("orders-dev".into(), Some("prod".into()))
    );
    assert!(folded(&opened, cx).is_empty());
    assert_eq!(
        value(&opened, cx),
        "prod",
        "the form is that of the source now"
    );
}

/// Whoever stands in a group means it, and can still write another one.
#[gpui_kit::test]
fn a_new_source_begins_in_the_group_of_the_row_that_is_selected(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    for (row, group) in [
        (ElementId::from(PROD), "prod"),
        (STAGING.into(), "test"),
        (LOOSE.into(), ""),
    ] {
        go_to(&opened, row, cx);
        opened.click("sidebar-add", cx);
        assert_eq!(value(&opened, cx), group);
        // Nobody has typed it, so nobody would miss it.
        opened.press("secondary-w", cx);
        assert!(!there(&opened, FIELD, cx), "{group}");
    }
    opened.click("sidebar-add", cx);
    opened.click(FIELD, cx);
    write(&opened, "mine", cx);
    go_to(&opened, PROD, cx);
    opened.click("sidebar-add", cx);
    assert_eq!(value(&opened, cx), "mine");
}

#[gpui_kit::test]
fn a_source_gets_another_group_in_its_form(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    edit(&opened, STAGING, "Edit…", cx);
    assert_eq!(value(&opened, cx), "test");
    opened.look(cx, |window, _| {
        assert_eq!(window.find("form-save").disabled(), Some(true));
    });
    opened.click(FIELD, cx);
    assert!(is_listed(&opened, cx));
    write(&opened, "trial", cx);
    assert_eq!(
        note(&opened, cx).as_deref(),
        Some("The group is made when you save the source.")
    );
    opened.press("enter", cx);
    assert_eq!(
        group_of(&opened, 3, cx).as_deref(),
        Some("test"),
        "not before Save"
    );
    opened.click("form-save", cx);
    assert_eq!(group_of(&opened, 3, cx).as_deref(), Some("trial"));
    opened.look(cx, |window, _| {
        assert_eq!(window.find("form-save").disabled(), Some(true));
    });
}

#[gpui_kit::test]
fn a_field_that_nobody_touched_follows_the_source(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    edit(&opened, STAGING, "Edit…", cx);
    let to = |group: &str| Command::SetGroup {
        sources: vec![SourceId::new(3)],
        group: Some(named(group)),
    };
    opened.send(cx, to("prod")).unwrap();
    assert_eq!(value(&opened, cx), "prod");
    // What the person has typed stays.
    opened.click(FIELD, cx);
    write(&opened, "trial", cx);
    opened.send(cx, to("test")).unwrap();
    assert_eq!(value(&opened, cx), "trial");
}

#[gpui_kit::test]
fn a_copy_is_in_the_same_group(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    edit(&opened, REHEARSAL, "Copy…", cx);
    assert_eq!(value(&opened, cx), "test");
    opened.click("form-save", cx);
    let copy = ("refund-rehearsal copy".into(), Some("test".into()));
    assert_eq!(newest(&opened, cx), copy);
}

#[gpui_kit::test]
fn a_name_that_cannot_be_one_is_not_saved(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    edit(&opened, STAGING, "Edit…", cx);
    opened.click(FIELD, cx);
    write(&opened, &"a".repeat(41), cx);
    opened.click("form-label", cx);
    opened.click("form-save", cx);
    assert_eq!(group_of(&opened, 3, cx).as_deref(), Some("test"));
    assert_focus(&opened, FIELD, cx);
    assert_eq!(
        note(&opened, cx).as_deref(),
        Some("This name is too long. It can have 40 characters.")
    );
}

#[gpui_kit::test]
fn escape_closes_the_list_and_not_the_form(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    edit(&opened, STAGING, "Edit…", cx);
    opened.click("group-open", cx);
    assert!(is_listed(&opened, cx));
    opened.press("escape", cx);
    assert!(!is_listed(&opened, cx));
    assert_focus(&opened, FIELD, cx);
    opened.click("group-open", cx);
    opened.click("group-open", cx);
    assert!(!is_listed(&opened, cx));
}

#[gpui_kit::test]
fn the_list_of_sources_above_a_tab_has_the_same_groups(cx: &mut TestAppContext) {
    let given = given()
        .tab(1, "refunds", "SELECT 1")
        .layout(|layout| layout.folded = vec![named("prod")]);
    let opened = given.open(cx);
    opened.click("editor-source", cx);
    let entries = crate::sidebar::menu::entries(&opened, cx);
    let names: Vec<_> = entries
        .iter()
        .map(|(name, can)| (name.as_str(), *can))
        .collect();
    assert_eq!(
        names[..7],
        [
            ("checkout_dev, Local", true),
            ("prod", false),
            ("prod-replica, Production", true),
            ("prod-primary, Production", true),
            ("test", false),
            ("staging-primary, Staging", true),
            ("refund-rehearsal, Production", true),
        ]
    );
    // The arrow keys go past the names.
    opened.press("down enter", cx);
    let source = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].source);
    assert_eq!(source, SourceId::new(2));
}
