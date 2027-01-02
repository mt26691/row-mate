//! Groups are folded and stay so, and a folded one says what its sources need.

use super::*;
use crate::tabs::{self, press};
use gpui_kit::MouseButton;
use tandem_core::{ConnectCause, TabId};
use tandem_runtime::Schema;
use tandem_testkit::{connect_error, schema_list, script, table};

const PASSWORD: &str = "pa55-of-nobody";

fn shop() -> Schema {
    Schema {
        name: "public".into(),
        relations: vec![table("public", "refunds", &[("id", "int8")]).into()],
        functions: Ok(Vec::new()),
        types: Ok(Vec::new()),
    }
}

fn arrow(row: &str) -> ElementId {
    ElementId::Name(format!("arrow/{row}").into())
}

#[gpui_kit::test]
fn a_group_folds_with_the_mouse_and_the_keys_and_nothing_connects(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.click(PROD, cx);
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
    assert_eq!(folded(&opened, cx), ["prod"]);
    // From a source to its group, and then the group folds.
    go_to(&opened, REHEARSAL, cx);
    opened.press("left", cx);
    assert_on(&opened, TEST, cx);
    opened.press("left", cx);
    assert_eq!(folded(&opened, cx), ["prod", "test"]);
    opened.press("enter", cx);
    assert_eq!(folded(&opened, cx), ["prod"]);
    opened.press("up right", cx);
    assert_eq!(rows(&opened, cx), ALL);
    assert_on(&opened, PROD, cx);
    opened.click(arrow(PROD), cx);
    assert_eq!(folded(&opened, cx), ["prod"]);
    assert_eq!(opened.connector.connections(), 0);
}

#[gpui_kit::test]
fn folded_groups_are_stored_and_come_back_folded(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.click(TEST, cx);
    opened.pass(cx, Duration::from_secs(2));
    let stored = opened.store.saved().unwrap();
    assert_eq!(stored.layout.folded, [named("test")]);

    let opened = given()
        .layout(|layout| layout.folded = stored.layout.folded)
        .open(cx);
    let rows = rows(&opened, cx);
    assert_eq!(rows[1..2], ["v prod, group, 2 sources"]);
    assert_eq!(rows.last().unwrap(), "> test, group, 2 sources");
}

#[gpui_kit::test]
fn the_source_of_the_tab_on_top_may_be_in_a_folded_group(cx: &mut TestAppContext) {
    let opened = given()
        .tab(1, "captures", "SELECT 1")
        .tab(4, "refunds", "SELECT 2")
        .layout(|layout| layout.folded = vec![named("prod")])
        .open(cx);
    tabs::click(&opened, tabs::tab(1), cx);
    opened.press("secondary-1", cx);
    assert_on(&opened, PROD, cx);
}

#[gpui_kit::test]
fn a_folded_group_says_that_tandem_waits_for_a_password(cx: &mut TestAppContext) {
    let given = given()
        .tab(4, "refunds", "SELECT 1")
        .layout(|layout| layout.folded = vec![named("prod"), named("test")]);
    given.connector.demand_password(PASSWORD);
    let opened = given.open(cx);
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    assert_eq!(
        says(&opened, "group-needs", cx).as_deref(),
        Some("password")
    );
    assert_eq!(
        rows(&opened, cx)[1],
        "> prod, group, 2 sources, prod-primary, waits for its password"
    );
    // Unfolded, the source says it itself.
    opened.click(PROD, cx);
    assert!(!there(&opened, "group-needs", cx));
    assert_eq!(rows(&opened, cx)[1], "v prod, group, 2 sources");
}

#[gpui_kit::test]
fn a_folded_group_says_how_many_of_its_sources_need_the_person(cx: &mut TestAppContext) {
    let given = given().layout(|layout| layout.folded = vec![named("test")]);
    given
        .connector
        .set_catalog(schema_list(&[shop()]), vec![shop()]);
    let closed = connect_error(ConnectCause::ClosedPort);
    given.connector.on_connect(script().fail(closed));
    let opened = given.open(cx);
    opened.click(arrow(PROD), cx);
    opened.click(arrow(PROD), cx);
    for source in ["2", "4"] {
        opened.pass(cx, TOLD);
        opened.click(arrow(source), cx);
    }
    opened.settle(cx);
    opened.pass(cx, TOLD);
    opened.click(arrow("2"), cx);
    opened.click(PROD, cx);
    assert_eq!(
        says(&opened, "group-needs", cx).as_deref(),
        Some("2 need you")
    );
    assert_eq!(
        rows(&opened, cx)[1],
        "> prod, group, 2 sources, prod-replica, schema not read, prod-primary, schema not read"
    );
}

#[gpui_kit::test]
fn a_folded_group_says_that_one_of_its_sources_is_being_removed(cx: &mut TestAppContext) {
    let given = given().layout(|layout| layout.folded = vec![named("prod")]);
    let opened = given.open(cx);
    opened.without_runtime(cx, |cx, opened| {
        remove(opened, 2, cx);
        assert_eq!(says(opened, "group-needs", cx).as_deref(), Some("removing"));
        assert_eq!(
            says(opened, PROD, cx).as_deref(),
            Some("prod, group, 2 sources, prod-replica, removing")
        );
    });
    opened.settle(cx);
    assert_eq!(rows(&opened, cx)[1], "> prod, group, 1 source");
}

#[gpui_kit::test]
fn a_group_without_sources_goes_without_a_word(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("staging-primary")
        .in_group("test")
        .open(cx);
    remove(&opened, 2, cx);
    opened.settle(cx);
    assert_eq!(rows(&opened, cx), ["> orders-dev"]);
    assert_eq!(foot(&opened, cx), None);
}

/// `prod-replica` and `staging-primary` are read, and both groups are folded.
fn filtered(cx: &mut TestAppContext) -> Opened {
    let given = given();
    given
        .connector
        .set_catalog(schema_list(&[shop()]), vec![shop()]);
    let opened = given.open(cx);
    for row in ["3", "3/public", "2", "2/public"] {
        opened.pass(cx, TOLD);
        opened.click(arrow(row), cx);
        opened.settle(cx);
    }
    for group in [PROD, TEST] {
        opened.pass(cx, TOLD);
        opened.click(group, cx);
    }
    for letter in ["r", "e", "f"] {
        opened.look(cx, |window, cx| window.input(letter, cx));
    }
    opened.pass(cx, TOLD);
    opened
}

#[gpui_kit::test]
fn what_a_filter_finds_is_seen_although_its_group_is_folded(cx: &mut TestAppContext) {
    let opened = filtered(cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v prod, group",
            "v prod-replica, Production",
            "v public, schema, 1 found",
            "> refunds, table",
            "v test, group",
            "v staging-primary",
            "v public, schema, 1 found",
            "> refunds, table",
        ]
    );
    // Folded in here it is only for now.
    opened.click(TEST, cx);
    assert_eq!(rows(&opened, cx).last().unwrap(), "> test, group");
    assert_eq!(folded(&opened, cx), ["prod", "test"]);
}

#[gpui_kit::test]
fn without_the_filter_the_groups_are_folded_as_before(cx: &mut TestAppContext) {
    let opened = filtered(cx);
    press(&opened, &["escape"], cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "> checkout_dev",
            "> prod, group, 2 sources",
            "> test, group, 2 sources",
        ]
    );
}

#[gpui_kit::test]
fn who_goes_to_something_that_was_found_stays_there(cx: &mut TestAppContext) {
    let opened = filtered(cx);
    press(&opened, &["down", "up", "escape"], cx);
    assert_on(&opened, "2/public/table/refunds", cx);
    assert_eq!(folded(&opened, cx), ["test"]);
}

#[gpui_kit::test]
fn all_others_fold_with_one_entry_of_the_menu(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    tabs::press_button(&opened, TEST, MouseButton::Right, cx);
    tabs::choose(&opened, "Fold all others", cx);
    assert_eq!(folded(&opened, cx), ["prod"]);
    assert_on(&opened, TEST, cx);
}

#[gpui_kit::test]
fn sources_that_cannot_be_used_stand_below_all_groups(cx: &mut TestAppContext) {
    let opened = given().unreadable("billing-next", None).open(cx);
    assert_eq!(
        rows(&opened, cx).last().unwrap(),
        "Warning, 1 source cannot be used"
    );
    opened.look(cx, |window, _| {
        assert_eq!(
            window.find("sources-unusable").bounds().size.height,
            gpui_kit::px(25.)
        );
    });
}

#[gpui_kit::test]
fn a_statement_in_a_folded_group_runs_as_ever(cx: &mut TestAppContext) {
    let given = given()
        .tab(2, "refunds", "SELECT 1")
        .layout(|layout| layout.folded = vec![named("prod")]);
    given.connector.on("SELECT 1", script());
    let opened = given.open(cx);
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    let run = opened.desk.read_with(cx, |desk, _| {
        desk.workspace().tab(TabId::new(1001)).unwrap().run
    });
    assert!(run.is_some());
}
