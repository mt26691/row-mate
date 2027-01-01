//! Giving a tab a name, in its place in the bar.

use super::*;

/// Types over the whole name, which is selected.
fn write(opened: &Opened, name: &str, cx: &mut TestAppContext) {
    assert_focus(opened, "tab-name", cx);
    opened.look(cx, |window, cx| window.input(name, cx));
}

#[gpui_kit::test]
fn with_the_key_and_enter_and_then_the_cursor_is_in_the_text_again(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["shift-f6"], cx);
    write(&opened, "hoàn tiền hôm nay", cx);
    press(&opened, &["enter"], cx);
    let names = ["hoàn tiền hôm nay", "failed captures", "daily totals"];
    assert_bar(&opened, &names, 0, cx);
    assert!(!there(&opened, "tab-name", cx));
    assert_focus(&opened, "editor", cx);
    assert_eq!(text_of(&opened, 0, cx), "SELECT 1", "no letter went astray");
}

#[gpui_kit::test]
fn with_a_double_click_and_a_press_elsewhere_keeps_the_name(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.look(cx, |window, cx| window.double_click(tab(1), cx));
    write(&opened, "captures", cx);
    // The mouse can put the cursor into the field and does not go to the tab with it.
    click(&opened, "tab-name", cx);
    assert_focus(&opened, "tab-name", cx);
    click(&opened, tab(2), cx);
    assert_bar(
        &opened,
        &["refunds today", "captures", "daily totals"],
        2,
        cx,
    );
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn from_the_menu_also_a_tab_that_is_not_on_top(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press_button(&opened, tab(2), MouseButton::Right, cx);
    choose(&opened, "Rename", cx);
    write(&opened, "totals", cx);
    press(&opened, &["enter"], cx);
    assert_bar(
        &opened,
        &["refunds today", "failed captures", "totals"],
        0,
        cx,
    );
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn escape_leaves_the_old_name(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["shift-f6"], cx);
    write(&opened, "nothing", cx);
    press(&opened, &["escape"], cx);
    assert_eq!(bar(&opened, cx).0[0], "refunds today");
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn an_empty_field_gives_the_tab_its_own_name_back(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .tab(1, "mine", "-- refunds\nSELECT 1")
        .open(cx);
    press(&opened, &["shift-f6", "backspace"], cx);
    opened.look(cx, |window, _| {
        assert_eq!(window.find("tab-name").placeholder(), Some("refunds"));
    });
    press(&opened, &["enter"], cx);
    assert_bar(&opened, &["refunds"], 0, cx);
    // And it follows the text again.
    opened.look(cx, |window, cx| window.input("-- captures\n", cx));
    assert_bar(&opened, &["captures"], 0, cx);
}

#[gpui_kit::test]
fn a_name_that_nobody_changed_goes_on_following_the_text(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .tab(1, "", "-- refunds\nSELECT 1")
        .open(cx);
    press(&opened, &["shift-f6", "enter"], cx);
    opened.look(cx, |window, cx| window.input("-- captures\n", cx));
    assert_bar(&opened, &["captures"], 0, cx);
}

/// Telex: "hoan" and "f" become "hoàn", underlined until something ends it.
#[gpui_kit::test]
fn enter_only_ends_a_composition_and_the_next_one_keeps_the_name(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["shift-f6"], cx);
    opened.look(cx, |window, cx| {
        field(window, cx, |field, cx| {
            field.compose_text(None, "hoàn", Some(4..4), cx)
        });
        window.press("enter", cx);
    });
    assert_focus(&opened, "tab-name", cx);
    opened.look(cx, |window, cx| {
        field(window, cx, |field, cx| field.commit_text("hoàn", cx));
        window.press("enter", cx);
    });
    assert_eq!(bar(&opened, cx).0[0], "hoàn");
}

#[gpui_kit::test]
fn escape_during_a_composition_does_not_leave_the_field(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["shift-f6"], cx);
    opened.look(cx, |window, cx| {
        field(window, cx, |field, cx| {
            field.compose_text(None, "hoàn", Some(4..4), cx)
        });
        window.press("escape", cx);
    });
    assert_focus(&opened, "tab-name", cx);
}

#[gpui_kit::test]
fn a_command_of_the_bar_keeps_the_name_first(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["shift-f6"], cx);
    write(&opened, "mine", cx);
    press(&opened, &["secondary-w", "secondary-shift-t"], cx);
    assert_eq!(bar(&opened, cx).0[0], "mine");
    assert_focus(&opened, "editor", cx);
    press(&opened, &["shift-f6"], cx);
    write(&opened, "yours", cx);
    press(&opened, &["secondary-t"], cx);
    assert_eq!(bar(&opened, cx).0[0], "yours");
    assert_eq!(bar(&opened, cx).1, Some(3));
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn the_window_of_another_program_does_not_end_it(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["shift-f6"], cx);
    write(&opened, "mine", cx);
    opened.leave_window(cx);
    assert!(there(&opened, "tab-name", cx));
}
