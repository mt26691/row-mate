//! New, go there, move, duplicate, close and reopen.

use super::*;
use gpui_kit::{point, px};
use std::time::Duration;

#[gpui_kit::test]
fn without_a_source_there_is_only_the_start(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    press(&opened, &["secondary-t", "secondary-w"], cx);
    assert_bar(&opened, &["Start"], 0, cx);
    assert!(!there(&opened, "tabs-new", cx), "on what would it be?");
}

#[gpui_kit::test]
fn with_a_source_and_no_tab_enter_is_enough_for_a_new_one(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    assert_bar(&opened, &[], None, cx);
    assert_eq!(
        says(&opened, "start-title", cx).as_deref(),
        Some("No tab is open")
    );
    assert_eq!(
        says(&opened, "nothing-new", cx).as_deref(),
        Some("New tab on orders-dev")
    );
    assert_focus(&opened, "nothing-new", cx);
    // There is nothing to close, and that is no fault.
    press(&opened, &["secondary-w", "secondary-shift-t", "enter"], cx);
    assert_bar(&opened, &["orders-dev"], 0, cx);
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_new_tab_goes_to_the_end_and_is_on_the_source_of_the_one_on_top(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .open(cx);
    click(&opened, SECOND, cx);
    click(&opened, FIRST, cx);
    press(&opened, &["ctrl-shift-tab", "secondary-t"], cx);
    opened.look(cx, |window, _| {
        let new = window.find("tabs-new");
        assert_eq!(
            (new.role(), new.label()),
            (Some(Role::Button), Some("New tab"))
        );
    });
    click(&opened, "tabs-new", cx);
    let names = [
        "billing-dev",
        "orders-dev",
        "billing-dev 2",
        "billing-dev 3",
    ];
    assert_bar(&opened, &names, 3, cx);
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn tabs_are_switched_with_the_mouse_and_the_keyboard(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    click(&opened, tab(1), cx);
    assert_eq!(bar(&opened, cx).1, Some(1));
    assert_focus(&opened, "editor", cx);
    for (key, on_top) in [
        ("ctrl-tab", 2),
        ("ctrl-tab", 0),
        ("ctrl-shift-tab", 2),
        ("ctrl-shift-tab", 1),
    ] {
        press(&opened, &[key], cx);
        assert_eq!(bar(&opened, cx).1, Some(on_top), "{key}");
        assert_focus(&opened, "editor", cx);
    }
}

/// What is not opened from the bar: later the history and saved queries, for example.
#[gpui_kit::test]
fn a_tab_that_comes_up_by_another_way_gets_the_focus(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    assert_focus(&opened, "editor", cx);
    open_elsewhere(&opened, "from elsewhere", cx);
    assert_eq!(bar(&opened, cx).1, Some(3));
    opened.look(cx, |window, cx| window.input("SELECT 4", cx));
    assert_eq!(text_of(&opened, 3, cx), "SELECT 4");
    assert_eq!(text_of(&opened, 0, cx), "SELECT 1");
}

/// Otherwise the next key is written into the statement.
#[gpui_kit::test]
fn a_tab_comes_back_with_the_focus_where_it_was(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    click(&opened, FIRST, cx);
    opened.look(cx, |window, cx| window.input("SELECT 1", cx));
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    press(&opened, &["f6"], cx);
    opened.look(cx, |window, cx| {
        assert!(!has_focus(window, "editor"), "it is in the rows");
        window.press("secondary-t", cx);
    });
    opened.look(cx, |window, cx| {
        assert!(has_focus(window, "editor"), "a new tab is for writing");
        window.press("ctrl-shift-tab", cx);
    });
    press(&opened, &["x"], cx);
    opened.look(cx, |window, cx| {
        assert!(!has_focus(window, "editor"), "it is in the rows again");
        window.press("f6", cx);
    });
    assert_eq!(text_of(&opened, 0, cx), "SELECT 1");
    press(&opened, &["ctrl-tab", "ctrl-tab"], cx);
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "editor"), "and the text after the text");
    });
}

#[gpui_kit::test]
fn closing_brings_the_right_neighbour_up_else_the_left_one(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    click(&opened, tab(1), cx);
    press(&opened, &["secondary-w"], cx);
    assert_bar(&opened, &["refunds today", "daily totals"], 1, cx);
    assert_focus(&opened, "editor", cx);
    press(&opened, &["secondary-w"], cx);
    assert_bar(&opened, &["refunds today"], 0, cx);
    press(&opened, &["secondary-w"], cx);
    assert_bar(&opened, &[], None, cx);
    assert_focus(&opened, "nothing-new", cx);
}

#[gpui_kit::test]
fn the_mouse_closes_a_tab_with_its_cross_and_with_the_middle_button(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.look(cx, |window, cx| window.hover(tab(1), cx));
    opened.look(cx, |window, cx| {
        let cross = window.find(("tab-close", 1002u64));
        assert_eq!(cross.label(), Some("Close failed captures"));
        window.click(("tab-close", 1002u64), cx);
    });
    assert_bar(&opened, &["refunds today", "daily totals"], 0, cx);
    assert_focus(&opened, "editor", cx);
    press_button(&opened, tab(2), MouseButton::Middle, cx);
    assert_bar(&opened, &["refunds today"], 0, cx);
    assert_focus(&opened, "editor", cx);
    press_button(&opened, tab(0), MouseButton::Middle, cx);
    assert_bar(&opened, &[], None, cx);
    assert_focus(&opened, "nothing-new", cx);
}

#[gpui_kit::test]
fn a_closed_tab_comes_back_where_it_stood_with_its_text(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    click(&opened, tab(1), cx);
    opened.look(cx, |window, cx| window.input("-- mine\n", cx));
    press(&opened, &["secondary-w", "secondary-shift-t"], cx);
    let names = ["refunds today", "failed captures", "daily totals"];
    assert_bar(&opened, &names, 1, cx);
    assert!(text_of(&opened, 1, cx).contains("-- mine"));
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_tab_is_closed_while_its_statement_runs(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    let slow = tandem_testkit::script().wait(Duration::from_secs(60));
    opened.connector.on("SELECT 1", slow);
    press(&opened, &["secondary-enter", "secondary-w"], cx);
    opened.pass(cx, Duration::from_secs(1));
    assert_bar(&opened, &["failed captures", "daily totals"], 0, cx);
    assert_eq!(opened.connector.cancels(), 1);
    press(&opened, &["secondary-shift-t"], cx);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("Results are not kept when a tab is closed. Run again.")
    );
}

#[gpui_kit::test]
fn a_duplicate_stands_right_behind_and_has_the_same_text(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["shift-f10"], cx);
    choose(&opened, "Duplicate", cx);
    let names = [
        "refunds today",
        "refunds today 2",
        "failed captures",
        "daily totals",
    ];
    assert_bar(&opened, &names, 1, cx);
    assert_eq!(text_of(&opened, 1, cx), "SELECT 1");
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_tab_moves_by_key_and_at_the_end_it_stays(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    for (key, on_top) in [
        ("ctrl-shift-pageup", 0),
        ("ctrl-shift-pagedown", 1),
        ("ctrl-shift-pagedown", 2),
        ("ctrl-shift-pagedown", 2),
        ("ctrl-shift-pageup", 1),
    ] {
        press(&opened, &[key], cx);
        let (names, top) = bar(&opened, cx);
        assert_eq!(top, Some(on_top), "{key}");
        assert_eq!(names[on_top], "refunds today");
        assert_focus(&opened, "editor", cx);
    }
}

#[gpui_kit::test]
fn a_tab_moves_with_the_mouse(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    // To the right half of the last one.
    opened.look(cx, |window, cx| {
        let from = window.find(tab(0)).bounds().center();
        let to = window.find(tab(2)).bounds();
        window.drag(from, point(to.right() - px(4.), to.center().y), cx);
    });
    let names = ["failed captures", "daily totals", "refunds today"];
    assert_bar(&opened, &names, 2, cx);
    assert_focus(&opened, "editor", cx);
    // And one that is not on top, to the front. It does not come up by that.
    opened.look(cx, |window, cx| {
        let from = window.find(tab(2)).bounds().center();
        let to = window.find(tab(1)).bounds();
        window.drag(from, point(to.left() + px(4.), to.center().y), cx);
    });
    let names = ["daily totals", "failed captures", "refunds today"];
    assert_bar(&opened, &names, 2, cx);
    assert!(!there(&opened, "tab-drop", cx), "the line is gone");
}

#[gpui_kit::test]
fn a_tab_that_is_dropped_somewhere_else_stays(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.look(cx, |window, cx| {
        let from = window.find(tab(0)).bounds().center();
        window.drag(from, point(from.x + px(300.), px(500.)), cx);
    });
    let names = ["refunds today", "failed captures", "daily totals"];
    assert_bar(&opened, &names, 0, cx);
    opened.pass(cx, Duration::from_millis(100));
    opened.look(cx, |window, cx| window.hover(tab(1), cx));
    assert!(!there(&opened, "tab-drop", cx));
}

/// Most people press the button before the tooltip has come.
#[gpui_kit::test]
fn a_tooltip_does_not_lie_over_the_menu(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.look(cx, |window, cx| window.hover(tab(1), cx));
    press_button(&opened, tab(1), MouseButton::Right, cx);
    opened.pass(cx, Duration::from_secs(1));
    opened.look(cx, |window, _| {
        assert!(!window.find_all_by_role(Role::MenuItem).is_empty());
    });
    assert_eq!(says(&opened, "tab-tip", cx), None);
}

#[gpui_kit::test]
fn the_menu_of_a_tab_has_what_can_be_done_with_it(cx: &mut TestAppContext) {
    let opened = three()
        .closed_tab(1, "orders by status", "SELECT 4", Duration::from_secs(5))
        .open(cx);
    press_button(&opened, tab(1), MouseButton::Right, cx);
    opened.look(cx, |window, _| {
        let entries = window.find_all_by_role(Role::MenuItem);
        let entries: Vec<_> = entries.iter().filter_map(|entry| entry.label()).collect();
        assert_eq!(
            entries,
            [
                "Rename",
                "Duplicate",
                "Change source…",
                "Move left",
                "Move right",
                "Move to the other side",
                "New tab",
                "Close",
                "Reopen “orders by status”",
            ]
        );
    });
    assert_bar(
        &opened,
        &["refunds today", "failed captures", "daily totals"],
        0,
        cx,
    );
    choose(&opened, "Move right", cx);
    assert_bar(
        &opened,
        &["refunds today", "daily totals", "failed captures"],
        0,
        cx,
    );
    assert_focus(&opened, "editor", cx);
    // The one that is meant is closed, and not the one on top.
    press_button(&opened, tab(1), MouseButton::Right, cx);
    choose(&opened, "Close", cx);
    assert_bar(&opened, &["refunds today", "daily totals"], 0, cx);
    assert_focus(&opened, "editor", cx);
    press(&opened, &["shift-f10", "escape"], cx);
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn the_menu_works_with_the_keys_alone(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    // Rename, Duplicate, Change source, Move right: the first one cannot go left.
    press(
        &opened,
        &["shift-f10", "down", "down", "down", "down", "enter"],
        cx,
    );
    assert_bar(
        &opened,
        &["failed captures", "refunds today", "daily totals"],
        1,
        cx,
    );
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn the_arrows_go_through_the_bar_and_closing_stays_there(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    walk_to(&opened, |opened, cx| in_bar(opened, 0, cx), cx);
    press(&opened, &["right"], cx);
    assert_eq!(bar(&opened, cx).1, Some(1));
    assert!(in_bar(&opened, 1, cx));
    press(&opened, &["left", "left"], cx);
    assert_eq!(bar(&opened, cx).1, Some(2), "round to the last one");
    press(&opened, &["secondary-w"], cx);
    assert_bar(&opened, &["refunds today", "failed captures"], 1, cx);
    assert!(in_bar(&opened, 1, cx));
    press(&opened, &["enter"], cx);
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_form_is_closed_like_a_tab(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    for (number, close) in [(1_u64, "secondary-w"), (2, "middle")] {
        click(&opened, "sidebar-add", cx);
        assert_eq!(bar(&opened, cx).1, Some(3));
        match close {
            "middle" => press_button(&opened, ("tab-form", number), MouseButton::Middle, cx),
            key => press(&opened, &[key], cx),
        }
        let names = ["refunds today", "failed captures", "daily totals"];
        assert_bar(&opened, &names, 0, cx);
        assert_focus(&opened, "editor", cx);
    }
}
