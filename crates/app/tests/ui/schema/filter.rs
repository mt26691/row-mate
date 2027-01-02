//! Typing finds the tables, views, functions and types of everything that was read.

use super::*;
use gpui_kit::{MouseButton, test::ClickOptions};

const FIELD: &str = "schema-filter";

/// All schemas are read, and the tree has the focus.
fn all_read(cx: &mut TestAppContext) -> Opened {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    click(&opened, arrow("1/billing"), cx);
    opened
}

fn typed(opened: &Opened, text: &str, cx: &mut TestAppContext) {
    opened.pass(cx, TOLD);
    for letter in text.chars() {
        opened.look(cx, |window, cx| window.input(&letter.to_string(), cx));
    }
}

fn selected(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    opened.look(cx, |window, _| {
        let all = window.find_all_by_role(Role::TreeItem);
        let on = all.iter().find(|row| row.selected() == Some(true));
        on.map(|row| row.label().unwrap().to_owned())
    })
}

#[gpui_kit::test]
fn letters_in_the_tree_filter_it_and_enter_opens_the_first_hit(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    typed(&opened, "ord", cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v orders-dev",
            "v public, schema, 3 found",
            "> orders, table, about 8.4 million rows",
            "> open_orders, view",
            "order_state, type",
        ]
    );
    opened.look(cx, |window, _| {
        assert!(has_focus(window, FIELD));
        assert_eq!(window.find(ORDERS).selected(), Some(true));
    });
    press(&opened, &["down", "up", "enter"], cx);
    assert_eq!(
        opened.connector.statements(),
        ["SELECT * FROM public.orders"]
    );
    assert!(there(&opened, FIELD, cx), "the next one may be there too");
}

/// Until then the tree shows what the text before had found, and the wrong table would run.
#[gpui_kit::test]
fn keys_wait_for_what_the_last_letter_finds(cx: &mut TestAppContext) {
    for (keys, statement) in [
        ("enter", "SELECT * FROM public.orders"),
        ("down enter", "SELECT * FROM public.open_orders"),
    ] {
        let opened = all_read(cx);
        click(&opened, "1/public/table/payments", cx);
        opened.without_runtime(cx, |cx, opened| {
            typed(opened, "ord", cx);
            opened.press(keys, cx);
        });
        assert!(opened.connector.statements().is_empty(), "{keys}");
        opened.pass(cx, TOLD);
        assert_eq!(opened.connector.statements(), [statement], "{keys}");
    }
}

#[gpui_kit::test]
fn the_mouse_means_the_row_that_it_is_on_also_while_it_searches(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    opened.without_runtime(cx, |cx, opened| {
        typed(opened, "ord", cx);
        opened.look(cx, |window, cx| {
            let right = ClickOptions::new().with_button(MouseButton::Right);
            window.click_with_options("1/public/table/payments", right, cx);
        });
        tabs::choose(opened, "Open its rows", cx);
    });
    opened.pass(cx, TOLD);
    assert_eq!(
        opened.connector.statements(),
        ["SELECT * FROM public.payments"]
    );
}

/// Whoever has changed his mind meanwhile gets nothing any more.
#[gpui_kit::test]
fn nothing_opens_after_escape_or_another_letter(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    click(&opened, "1/public/table/payments", cx);
    opened.without_runtime(cx, |cx, opened| {
        typed(opened, "ord", cx);
        opened.press("enter escape", cx);
    });
    opened.pass(cx, TOLD);
    opened.without_runtime(cx, |cx, opened| {
        typed(opened, "ord", cx);
        opened.press("enter", cx);
        opened.look(cx, |window, cx| window.input("e", cx));
    });
    opened.pass(cx, TOLD);
    assert!(opened.connector.statements().is_empty());
    let orders = "orders, table, about 8.4 million rows";
    assert_eq!(selected(&opened, cx).as_deref(), Some(orders));
}

#[gpui_kit::test]
fn escape_ends_the_filter_and_then_goes_back_to_the_tab(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    press(&opened, &["ctrl-t", "ctrl-1"], cx);
    click(&opened, ORDERS, cx);
    typed(&opened, "inv", cx);
    assert!(there(&opened, "1/billing/table/invoices", cx));
    assert!(!there(&opened, ORDERS, cx));
    press(&opened, &["escape"], cx);
    assert!(!there(&opened, FIELD, cx));
    assert_on(&opened, ORDERS, cx);
    press(&opened, &["escape"], cx);
    opened.look(cx, |window, cx| assert!(window.has_focused_input(cx)));
}

/// Somebody looked for it, went to it and wants to see where it stands.
#[gpui_kit::test]
fn whoever_went_to_a_hit_stays_there_without_the_filter(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    click(&opened, arrow(PUBLIC), cx);
    typed(&opened, "ord", cx);
    press(&opened, &["down", "escape"], cx);
    assert_eq!(
        selected(&opened, cx).as_deref(),
        Some("> open_orders, view").map(|row| &row[2..])
    );
    assert_on(&opened, "1/public/table/open_orders", cx);
}

#[gpui_kit::test]
fn an_empty_field_shows_the_whole_tree(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    let before = rows(&opened, cx);
    click(&opened, "sidebar-filter", cx);
    opened.look(cx, |window, _| assert!(has_focus(window, FIELD)));
    assert_eq!(rows(&opened, cx), before);
    typed(&opened, "inv", cx);
    assert_eq!(rows(&opened, cx).len(), 3);
    press(&opened, &["backspace", "backspace", "backspace"], cx);
    assert_eq!(rows(&opened, cx), before);
    click(&opened, "schema-clear", cx);
    assert!(!there(&opened, FIELD, cx));
    opened.look(cx, |window, _| assert!(has_focus(window, "sources")));
}

#[gpui_kit::test]
fn what_was_not_read_is_named_and_can_be_read(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    typed(&opened, "ord", cx);
    assert_eq!(
        says(&opened, "schema-foot", cx).as_deref(),
        Some("billing is not read yet, so nothing of it is here.")
    );
    press(&opened, &["escape"], cx);
    typed(&opened, "inv", cx);
    let all = rows(&opened, cx);
    assert_eq!((all.len(), &*all[0]), (2, "orders-dev"));
    assert!(
        all[1].starts_with("Nothing is called “inv”") && all[1].contains("billing is not read yet"),
        "{all:?}"
    );
    assert!(!there(&opened, "schema-foot", cx), "it stands above");
    assert_eq!(
        opened.connector.catalogs().len(),
        2,
        "a filter reads nothing"
    );
    click(&opened, "nothing-found/1", cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v orders-dev",
            "v billing, schema, 1 found",
            "> invoices, table"
        ]
    );
    let foot = says(&opened, "schema-foot", cx).unwrap();
    assert!(foot.starts_with("Schema read "), "{foot}");
}

#[gpui_kit::test]
fn a_message_that_nothing_was_found_ends_the_filter(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    let before = rows(&opened, cx);
    typed(&opened, "xyz", cx);
    click(&opened, "nothing-found/0", cx);
    assert_eq!(rows(&opened, cx), before);
    opened.look(cx, |window, _| assert!(has_focus(window, "sources")));
}

#[gpui_kit::test]
fn what_extensions_brought_stands_last_in_one_row(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    typed(&opened, "st", cx);
    assert_eq!(
        rows(&opened, cx)[1..],
        [
            "v public, schema, 3 found",
            "order_state, type",
            "v From the extension postgis, 2 found",
            "st_area, function, takes geometry",
            "st_buffer, function, takes geometry",
        ]
    );
    opened.pass(cx, Duration::from_secs(1));
    assert_eq!(told(&opened, cx), "3 found, 2 of them from extensions");
    click(&opened, arrow("1/public/extension/postgis"), cx);
    assert_eq!(rows(&opened, cx).len(), 4);
}

/// The old rows stay until the new ones are there, and the last search wins.
#[gpui_kit::test]
fn a_slow_search_takes_nothing_away(cx: &mut TestAppContext) {
    let opened = all_read(cx);
    typed(&opened, "ord", cx);
    let found = rows(&opened, cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.look(cx, |window, cx| window.input("ers", cx));
        assert_eq!(drawn(opened, cx), found);
    });
    assert_eq!(rows(&opened, cx).len(), 4, "orders and open_orders");
}

/// What the button reads is found by itself, and the person stays where he was.
#[gpui_kit::test]
fn what_is_read_later_is_found_by_itself(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    typed(&opened, "i", cx);
    assert!(!there(&opened, "1/billing/table/invoices", cx));
    click(&opened, "schema-foot/0", cx);
    assert!(there(&opened, "1/billing/table/invoices", cx));
    opened.look(cx, |window, _| assert!(has_focus(window, "sources")));
}

/// The name was typed to get there, and it was only found one reading later.
#[gpui_kit::test]
fn the_first_one_that_is_read_later_is_chosen_if_there_was_none(cx: &mut TestAppContext) {
    for keys in [&[][..], &["down", "down"]] {
        let opened = shop().open(cx);
        unfold_public(&opened, cx);
        typed(&opened, "invoices", cx);
        press(&opened, keys, cx);
        click(&opened, "nothing-found/1", cx);
        assert_eq!(selected(&opened, cx).as_deref(), Some("invoices, table"));
        // It can be the second one for the button, which has gone.
        press(&opened, &["enter", "space"], cx);
        assert!(opened.connector.statements().is_empty());
        press(&opened, &["down", "enter"], cx);
        assert_eq!(
            opened.connector.statements(),
            ["SELECT * FROM billing.invoices"]
        );
    }
}

#[gpui_kit::test]
fn a_row_that_was_chosen_stays_when_more_is_read(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    typed(&opened, "i", cx);
    let chosen = selected(&opened, cx);
    assert!(chosen.is_some());
    click(&opened, "schema-foot/0", cx);
    assert!(there(&opened, "1/billing/table/invoices", cx));
    assert_eq!(selected(&opened, cx), chosen);
}

#[gpui_kit::test]
fn enter_on_nothing_found_goes_back_to_where_it_began(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    click(&opened, ORDERS, cx);
    typed(&opened, "paymet", cx);
    press(&opened, &["down", "down", "enter"], cx);
    assert!(!there(&opened, "schema-filter", cx));
    assert_on(&opened, ORDERS, cx);
}
