//! The list of all tabs.

use super::*;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);

fn many() -> Given {
    let given = Given::new()
        .source("orders-dev")
        .source_of("orders-primary", tandem_core::Environment::Production)
        .tab(1, "captures", "SELECT 1")
        .tab(1, "Đối soát hoàn tiền trong ngày", "SELECT 2")
        .tab(2, "đơn hoàn nhiều lần", "SELECT 3")
        .closed_tab(1, "hoàn tiền tháng 12", "SELECT 4", 125 * MINUTE)
        .closed_tab(1, "idempotency keys", "SELECT 5", 26 * 60 * MINUTE);
    (0..25).fold(given, |given, at| given.tab(1, &format!("more {at}"), ""))
}

/// The tabs in the list, and which one is chosen.
fn rows(opened: &Opened, cx: &mut TestAppContext) -> (Vec<String>, Option<usize>) {
    opened.look(cx, |window, _| {
        let all = window.find_all_by_role(Role::ListBoxOption);
        let all: Vec<_> = all
            .iter()
            .filter(|row| format!("{:?}", row.path()).contains("tabs-row"))
            .collect();
        let chosen = all.iter().position(|row| row.selected() == Some(true));
        let names = all.iter().map(|row| {
            let label = row.label().unwrap();
            label.split(", ").next().unwrap().to_owned()
        });
        (names.collect(), chosen)
    })
}

fn look_for(opened: &Opened, words: &str, cx: &mut TestAppContext) {
    press(opened, &["secondary-3"], cx);
    opened.look(cx, |window, cx| window.input(words, cx));
}

#[gpui_kit::test]
fn it_finds_without_accents_and_enter_goes_there(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    look_for(&opened, "hoan", cx);
    let (names, chosen) = rows(&opened, cx);
    let found = [
        "Đối soát hoàn tiền trong ngày",
        "đơn hoàn nhiều lần",
        "hoàn tiền tháng 12",
    ];
    assert_eq!((names, chosen), (found.map(Into::into).to_vec(), Some(0)));
    assert_eq!(
        ["tabs-open", "tabs-closed"].map(|id| says(&opened, id, cx).unwrap()),
        ["2 of 28 open tabs", "1 of 2 closed tabs"]
    );
    press(&opened, &["down", "enter"], cx);
    assert!(!there(&opened, "tabs-list", cx));
    assert_eq!(bar(&opened, cx).1, Some(2));
    assert_focus(&opened, "editor", cx);
}

/// Unikey holds a whole word back until something ends it, and nobody ends the last one.
#[gpui_kit::test]
fn it_finds_what_is_still_being_composed(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    press(&opened, &["secondary-3"], cx);
    opened.look(cx, |window, cx| {
        field(window, cx, |field, cx| {
            field.compose_text(None, "hoàn", Some(4..4), cx);
        });
    });
    assert_eq!(rows(&opened, cx).0.len(), 3);
    assert_eq!(
        says(&opened, "tabs-open", cx).as_deref(),
        Some("2 of 28 open tabs")
    );
}

#[gpui_kit::test]
fn it_begins_at_the_tab_on_top_and_says_when_a_tab_was_closed(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    press(&opened, &["ctrl-tab", "secondary-3"], cx);
    assert_eq!(rows(&opened, cx).1, Some(1));
    assert_eq!(
        says(&opened, "tabs-open", cx).as_deref(),
        Some("28 open tabs")
    );
    opened.look(cx, |window, cx| window.input("closed", cx));
    opened.look(cx, |window, _| {
        let label = |number: u64| window.find(("tabs-row", number)).label().map(str::to_owned);
        assert_eq!(
            [1004, 1005].map(|number| label(number).unwrap()),
            [
                "hoàn tiền tháng 12, closed 2 h ago, orders-dev, Development",
                "idempotency keys, closed yesterday, orders-dev, Development",
            ]
        );
    });
}

#[gpui_kit::test]
fn a_closed_one_is_reopened_with_its_text(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    look_for(&opened, "thang 12", cx);
    press(&opened, &["enter"], cx);
    assert_eq!(bar(&opened, cx).1, Some(0));
    assert_eq!(text_of(&opened, 0, cx), "SELECT 4");
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("Results are not kept after a restart. Run again."),
        "it was closed in the session before"
    );
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn the_mouse_goes_there_too(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    click(&opened, "tabs-all", cx);
    assert_focus(&opened, "tabs-filter", cx);
    click(&opened, ("tabs-row", 1003u64), cx);
    assert!(!there(&opened, "tabs-list", cx));
    assert_eq!(bar(&opened, cx).1, Some(2));
    assert_focus(&opened, "editor", cx);
    for _ in 0..2 {
        click(&opened, "tabs-all", cx);
        assert!(there(&opened, "tabs-list", cx));
        click(&opened, "tabs-all", cx);
        assert!(
            !there(&opened, "tabs-list", cx),
            "the same button closes it"
        );
        assert_focus(&opened, "editor", cx);
    }
    click(&opened, "tabs-all", cx);
    click(&opened, "editor", cx);
    assert!(!there(&opened, "tabs-list", cx));
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_tab_is_closed_in_it_and_it_stays_open(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    press(&opened, &["secondary-3", "secondary-w"], cx);
    assert_focus(&opened, "tabs-filter", cx);
    let (names, chosen) = rows(&opened, cx);
    assert_eq!(names[0], "Đối soát hoàn tiền trong ngày");
    assert_eq!(chosen, Some(0));
    assert_eq!(
        says(&opened, "tabs-open", cx).as_deref(),
        Some("27 open tabs")
    );
    press(&opened, &["escape"], cx);
    assert_eq!(bar(&opened, cx).1, Some(0));
    assert_focus(&opened, "editor", cx);
    press(&opened, &["x"], cx);
    assert!(text_of(&opened, 0, cx).contains('x'));
}

#[gpui_kit::test]
fn what_it_does_not_find_it_says(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    look_for(&opened, "invoice", cx);
    assert_eq!(
        ["tabs-none", "tabs-none-more"].map(|id| says(&opened, id, cx).unwrap()),
        [
            "No tab is called “invoice”",
            "28 open and 2 closed tabs were searched."
        ]
    );
    press(&opened, &["enter"], cx);
    assert!(there(&opened, "tabs-none", cx), "there is nothing to go to");
    press(&opened, &["escape"], cx);
    assert!(!there(&opened, "tabs-none", cx), "the first one clears");
    assert_eq!(rows(&opened, cx).1, Some(0), "at the tab on top again");
    press(&opened, &["escape"], cx);
    assert!(!there(&opened, "tabs-list", cx), "the second one leaves");
    look_for(&opened, "invoice", cx);
    click(&opened, "tabs-clear", cx);
    assert!(!there(&opened, "tabs-none", cx));
    assert_focus(&opened, "tabs-filter", cx);
}

#[gpui_kit::test]
fn a_screen_reader_hears_what_was_found_when_typing_pauses(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    look_for(&opened, "hoan", cx);
    assert!(!there(&opened, "tabs-list-announced", cx));
    opened.pass(cx, Duration::from_secs(1));
    assert_eq!(
        says(&opened, "tabs-list-announced", cx).as_deref(),
        Some("2 of 28 open tabs, 1 of 2 closed tabs")
    );
}

#[gpui_kit::test]
fn the_list_works_without_any_tab(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    press(&opened, &["secondary-3"], cx);
    assert!(there(&opened, "tabs-list", cx));
    press(&opened, &["down", "enter", "secondary-w", "escape"], cx);
    assert!(!there(&opened, "tabs-list", cx));
    assert_focus(&opened, "nothing-new", cx);
}
