//! Another name for a group, putting two together, and taking one apart.

use super::*;
use crate::tabs::{self, assert_focus, press_button};
use gpui_kit::{MouseButton, ScrollDelta, point, px};
use tandem_core::{Command, Environment, PasswordChange, SourceConfig};

const FIELD: &str = "group-name";
const HINT: &str = "group-name-note";
const UNDO: &str = "schema-foot/0";

/// The field is open in the row of `test`.
fn renaming(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    go_to(&opened, TEST, cx);
    opened.press("shift-f6", cx);
    assert_focus(&opened, FIELD, cx);
    opened
}

fn ungroup(opened: &Opened, cx: &mut TestAppContext) {
    press_button(opened, TEST, MouseButton::Right, cx);
    tabs::choose(opened, "Ungroup, keeps 2 sources", cx);
}

#[gpui_kit::test]
fn another_name_is_written_in_its_place(cx: &mut TestAppContext) {
    let opened = renaming(given(), cx);
    write(&opened, "kho hàng", cx);
    assert!(!there(&opened, HINT, cx));
    opened.press("enter", cx);
    assert_eq!(
        rows(&opened, cx)[1..4],
        [
            "v kho hàng, group, 2 sources",
            "> staging-primary",
            "> refund-rehearsal, Production",
        ]
    );
    assert_on(&opened, "group/kho hàng", cx);
    assert_eq!(
        foot(&opened, cx).as_deref(),
        Some("“test” is called “kho hàng” now.")
    );
    opened.press("secondary-z", cx);
    assert_eq!(rows(&opened, cx), ALL);
    assert_on(&opened, TEST, cx);
}

#[gpui_kit::test]
fn a_folded_group_stays_folded_under_its_other_name(cx: &mut TestAppContext) {
    let opened = renaming(
        given().layout(|layout| layout.folded = vec![named("test")]),
        cx,
    );
    write(&opened, "trial", cx);
    opened.press("enter", cx);
    assert_eq!(rows(&opened, cx)[4], "> trial, group, 2 sources");
    opened.press("secondary-z", cx);
    assert_eq!(rows(&opened, cx)[4], "> test, group, 2 sources");
}

#[gpui_kit::test]
fn the_same_name_in_other_letters_is_the_same_group(cx: &mut TestAppContext) {
    let opened = renaming(given(), cx);
    write(&opened, "TEST", cx);
    assert!(!there(&opened, HINT, cx));
    opened.press("enter", cx);
    assert_eq!(rows(&opened, cx)[4], "v TEST, group, 2 sources");
    opened.press("secondary-z", cx);
    assert_eq!(rows(&opened, cx), ALL);
}

#[gpui_kit::test]
fn an_empty_name_and_escape_keep_the_old_one(cx: &mut TestAppContext) {
    for (text, key) in [("", "enter"), ("prod", "escape")] {
        let opened = renaming(given(), cx);
        write(&opened, text, cx);
        opened.press(key, cx);
        assert_eq!(rows(&opened, cx), ALL);
        assert_on(&opened, TEST, cx);
    }
}

#[gpui_kit::test]
fn the_name_of_another_group_puts_both_together_and_undo_takes_them_apart(cx: &mut TestAppContext) {
    let opened = renaming(
        given().layout(|layout| layout.folded = vec![named("prod")]),
        cx,
    );
    write(&opened, "Prod", cx);
    let enter = if cfg!(target_os = "macos") {
        "↩"
    } else {
        "Enter"
    };
    assert_eq!(
        says(&opened, HINT, cx),
        Some(format!(
            "prod exists already. {enter} puts both together, Esc keeps test."
        ))
    );
    assert_eq!(
        told(&opened, cx),
        "prod exists already, Enter puts both together"
    );
    opened.press("enter", cx);
    assert_eq!(
        rows(&opened, cx),
        ["> checkout_dev", "> prod, group, 4 sources"],
        "no source is lost, and the group that was there stays as it was"
    );
    assert_on(&opened, PROD, cx);
    assert_eq!(
        foot(&opened, cx).as_deref(),
        Some("“test” is part of “prod” now.")
    );

    opened.press("secondary-z", cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "> checkout_dev",
            "> prod, group, 2 sources",
            "v test, group, 2 sources",
            "> staging-primary",
            "> refund-rehearsal, Production",
        ]
    );
    assert_on(&opened, TEST, cx);
    assert_eq!(foot(&opened, cx), None);
}

#[gpui_kit::test]
fn a_press_elsewhere_keeps_a_new_name_but_puts_nothing_together(cx: &mut TestAppContext) {
    let given = || given().tab(1, "refunds", "SELECT 1");
    let opened = renaming(given(), cx);
    write(&opened, "prod", cx);
    opened.click("editor", cx);
    assert_eq!(rows(&opened, cx), ALL);
    assert_focus(&opened, "editor", cx);

    let opened = renaming(given(), cx);
    write(&opened, "trial", cx);
    opened.click("editor", cx);
    assert_eq!(rows(&opened, cx)[4], "v trial, group, 2 sources");
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_name_that_cannot_be_one_says_why_and_stays(cx: &mut TestAppContext) {
    let opened = renaming(given(), cx);
    write(&opened, &"a".repeat(41), cx);
    assert_eq!(
        says(&opened, HINT, cx).as_deref(),
        Some("This name is too long. It can have 40 characters.")
    );
    opened.press("enter", cx);
    assert_focus(&opened, FIELD, cx);
    opened.press("escape", cx);
    assert_eq!(rows(&opened, cx), ALL);
}

/// The row is not drawn any more, and with it the field that has the keyboard.
#[gpui_kit::test]
fn a_name_that_is_scrolled_away_is_kept_and_the_keyboard_stays_here(cx: &mut TestAppContext) {
    let given = Given::new().source("staging-primary").in_group("a");
    let given = (0..60).fold(given, |given, at| {
        given.source(&format!("orders-{at}")).in_group("prod")
    });
    let opened = given.open(cx);
    go_to(&opened, "group/a", cx);
    opened.press("shift-f6", cx);
    write(&opened, "b", cx);
    opened.look(cx, |window, cx| {
        let down = ScrollDelta::Pixels(point(px(0.), px(-900.)));
        window.scroll("sources", down, cx);
    });
    opened.pass(cx, TOLD);
    assert_eq!(group_of(&opened, 1, cx).as_deref(), Some("b"));
    opened.press("home", cx);
    assert_on(&opened, "group/b", cx);
}

#[gpui_kit::test]
fn on_anything_but_a_group_the_key_is_for_the_tab(cx: &mut TestAppContext) {
    let opened = given().tab(1, "refunds", "SELECT 1").open(cx);
    go_to(&opened, STAGING, cx);
    opened.press("shift-f6", cx);
    assert_focus(&opened, "tab-name", cx);
}

#[gpui_kit::test]
fn a_group_that_is_taken_apart_keeps_its_sources_and_comes_back(cx: &mut TestAppContext) {
    let opened = given()
        .layout(|layout| layout.folded = vec![named("test")])
        .open(cx);
    let before = rows(&opened, cx);
    ungroup(&opened, cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "> checkout_dev",
            "> staging-primary",
            "> refund-rehearsal, Production",
            "v prod, group, 2 sources",
            "> prod-replica, Production",
            "> prod-primary, Production",
        ]
    );
    assert_on(&opened, STAGING, cx);
    assert_eq!(
        foot(&opened, cx).as_deref(),
        Some("“test” is no longer a group. Its 2 sources stand above the groups now.")
    );
    assert_eq!(
        told(&opened, cx),
        "test is no longer a group, its 2 sources stay"
    );
    opened.click(UNDO, cx);
    assert_eq!(rows(&opened, cx), before);
    assert_on(&opened, TEST, cx);
}

#[gpui_kit::test]
fn undo_is_there_until_the_next_change_or_escape(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    ungroup(&opened, cx);
    opened.press("escape", cx);
    assert_eq!(foot(&opened, cx), None);
    assert_on(&opened, STAGING, cx);
    opened.press("secondary-z", cx);
    assert_eq!(
        group_of(&opened, 3, cx),
        None,
        "nothing is offered any more"
    );

    let opened = given().open(cx);
    ungroup(&opened, cx);
    opened
        .send(
            cx,
            Command::AddSource {
                name: "billing-dev".into(),
                environment: Environment::Local,
                config: SourceConfig::Postgres(crate::support::config("localhost")),
                password: None,
                group: None,
            },
        )
        .unwrap();
    assert_eq!(foot(&opened, cx), None);
}

/// An agent or a form can do that. Undo would take away what came after it.
#[gpui_kit::test]
fn undo_is_gone_as_soon_as_a_group_changes_in_another_way(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    ungroup(&opened, cx);
    assert!(there(&opened, UNDO, cx));
    let other = Command::SetGroup {
        sources: vec![SourceId::new(3)],
        group: Some(named("prod")),
    };
    opened.send(cx, other).unwrap();
    assert_eq!(foot(&opened, cx), None);
    go_to(&opened, STAGING, cx);
    opened.press("secondary-z", cx);
    assert_eq!(group_of(&opened, 3, cx).as_deref(), Some("prod"));
    assert_eq!(group_of(&opened, 5, cx), None);

    // Another name of a source has nothing to do with it.
    let opened = given().open(cx);
    ungroup(&opened, cx);
    let other = Command::ChangeSource {
        source: SourceId::new(3),
        name: "staging-2".into(),
        environment: Environment::Staging,
        config: SourceConfig::Postgres(crate::support::config("localhost")),
        password: PasswordChange::Keep,
    };
    opened.send(cx, other).unwrap();
    assert!(there(&opened, UNDO, cx));
    opened.press("secondary-z", cx);
    assert_eq!(group_of(&opened, 3, cx).as_deref(), Some("test"));
}

/// Whoever types wants their letters back, and does not think of a group.
#[gpui_kit::test]
fn undo_in_a_field_belongs_to_the_field(cx: &mut TestAppContext) {
    let rows: [(ElementId, _, _); 2] = [
        (PROD.into(), "shift-f6", FIELD),
        (REPLICA.into(), "secondary-g", "group"),
    ];
    for (row, key, field) in rows {
        let opened = given().open(cx);
        ungroup(&opened, cx);
        go_to(&opened, row, cx);
        opened.press(key, cx);
        assert_focus(&opened, field, cx);
        let value = |cx: &mut TestAppContext| {
            opened.look(cx, |window, _| {
                window.find(field).value().map(str::to_owned)
            })
        };
        let before = value(cx);
        opened.look(cx, |window, cx| window.input("x", cx));
        assert_ne!(value(cx), before);
        opened.press("secondary-z", cx);
        assert_eq!(value(cx), before, "{field}");
        assert_eq!(group_of(&opened, 3, cx), None, "{field}");
        // And nothing is removed by the key that takes a letter away.
        opened.press("backspace delete", cx);
        assert!(!there(&opened, "remove-question", cx), "{field}");
        assert_focus(&opened, field, cx);
    }

    // Also while the field has nothing to take back: a letter in the tree opens the filter with it.
    let opened = given().open(cx);
    ungroup(&opened, cx);
    go_to(&opened, REPLICA, cx);
    opened.look(cx, |window, cx| window.input("r", cx));
    opened.press("secondary-z", cx);
    assert_focus(&opened, "schema-filter", cx);
    assert_eq!(group_of(&opened, 3, cx), None);
}

#[gpui_kit::test]
fn while_one_of_its_sources_is_being_removed_a_group_stays(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.without_runtime(cx, |cx, opened| {
        remove(opened, 3, cx);
        ungroup(opened, cx);
        assert_eq!(group_of(opened, 5, cx).as_deref(), Some("test"));
        assert_eq!(
            foot(opened, cx).as_deref(),
            Some(
                "The groups were not changed. staging-primary is being removed. \
                 Try again when it is gone."
            )
        );
        assert!(!there(opened, UNDO, cx));
    });
}

#[gpui_kit::test]
fn what_cannot_be_read_goes_with_its_group(cx: &mut TestAppContext) {
    let opened = given()
        .unreadable("billing-next", None)
        .in_group("test")
        .open(cx);
    ungroup(&opened, cx);
    let has_group = opened.desk.read_with(cx, |desk, _| {
        desk.workspace().unreadable_sources()[0].group.is_some()
    });
    assert!(!has_group, "no old name comes back with a newer Tandem");
}
