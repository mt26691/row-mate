//! Through the tree with the keyboard alone, and with the mouse alone.

use super::*;

#[gpui_kit::test]
fn a_source_unfolds_down_to_its_columns_with_the_arrows(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    press(&opened, &["ctrl-1"], cx);
    assert_eq!(rows(&opened, cx), ["> orders-dev"]);
    assert_eq!(
        opened.connector.connections(),
        0,
        "looking connects nothing"
    );

    press(&opened, &["right"], cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v orders-dev",
            "> public, schema, 2 tables",
            "> billing, schema, 1 table",
            "audit, schema, no access",
        ]
    );
    assert_on(&opened, SOURCE, cx);
    press(&opened, &["right", "right"], cx);
    assert_eq!(
        rows(&opened, cx)[..8],
        [
            "v orders-dev",
            "v public, schema, 2 tables",
            "> orders, table, about 8.4 million rows, 2 partitions",
            "> payments, table, about 640 rows",
            "> Views, 1",
            "> Functions, 1",
            "> Types, 1",
            "> From the extension postgis, 3 objects",
        ]
    );
    press(&opened, &["right", "right"], cx);
    assert_eq!(
        rows(&opened, cx)[2..9],
        [
            "v orders, table, about 8.4 million rows, 2 partitions",
            "id, column, int8, key",
            "payment_id, column, int8, leads to payments",
            "note, column, text",
            "> Partitions, 2",
            "> Keys and indexes, 3",
            "> payments, table, about 640 rows",
        ]
    );
    press(&opened, &["down", "down", "down", "down", "right"], cx);
    assert_eq!(
        rows(&opened, cx)[6..9],
        [
            "v Partitions, 2",
            "orders_2026_01, partition of orders, about 351 thousand rows",
            "orders_2026_02, partition of orders, about 351 thousand rows",
        ]
    );
}

#[gpui_kit::test]
fn left_goes_to_what_a_row_stands_in_and_then_folds_that(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    press(&opened, &["ctrl-1", "right", "right", "right", "right"], cx);
    press(&opened, &["right", "right"], cx);
    assert_on(&opened, "1/public/table/orders/column/id", cx);
    press(&opened, &["left"], cx);
    assert_on(&opened, ORDERS, cx);
    press(&opened, &["left"], cx);
    assert!(!there(&opened, "1/public/table/orders/column/id", cx));
    assert_on(&opened, ORDERS, cx);
    press(&opened, &["left", "left"], cx);
    assert!(!there(&opened, ORDERS, cx));
    assert_on(&opened, PUBLIC, cx);
    press(&opened, &["left", "left"], cx);
    assert_eq!(rows(&opened, cx), ["> orders-dev"]);
    press(&opened, &["left"], cx);
    assert_on(&opened, SOURCE, cx);

    press(&opened, &["right"], cx);
    let all = rows(&opened, cx);
    assert!(
        all.contains(&"v public, schema, 2 tables".to_owned()),
        "{all:?}"
    );
}

#[gpui_kit::test]
fn up_down_home_and_end_stop_at_the_ends(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    press(&opened, &["ctrl-1", "right", "up"], cx);
    assert_on(&opened, SOURCE, cx);
    press(&opened, &["end"], cx);
    assert_on(&opened, "1/audit", cx);
    press(&opened, &["down", "right"], cx);
    assert_on(&opened, "1/audit", cx);
    press(&opened, &["home", "down"], cx);
    assert_on(&opened, PUBLIC, cx);
}

#[gpui_kit::test]
fn the_arrow_folds_with_the_mouse_and_the_row_only_selects(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    assert_on(&opened, PUBLIC, cx);
    click(&opened, ORDERS, cx);
    assert_on(&opened, ORDERS, cx);
    assert!(opened.connector.statements().is_empty(), "nothing runs");
    assert!(!there(&opened, "1/public/table/orders/column/id", cx));
    click(&opened, arrow(ORDERS), cx);
    assert!(there(&opened, "1/public/table/orders/column/id", cx));
    click(&opened, arrow(PUBLIC), cx);
    assert!(!there(&opened, ORDERS, cx));
    assert_on(&opened, PUBLIC, cx);
}

/// What only folds does so with Enter and with a double click, too.
#[gpui_kit::test]
fn a_folder_unfolds_with_enter_and_a_double_click(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    opened.look(cx, |window, cx| window.double_click("1/public/views", cx));
    assert!(there(&opened, "1/public/table/open_orders", cx));
    assert_on(&opened, "1/public/views", cx);
    press(&opened, &["enter"], cx);
    assert!(!there(&opened, "1/public/table/open_orders", cx));
    click(&opened, "1/public/extension/postgis", cx);
    press(&opened, &["enter"], cx);
    let all = rows(&opened, cx);
    let at = all
        .iter()
        .position(|row| row.starts_with("v From the extension"));
    assert_eq!(
        all[at.unwrap()..][..4],
        [
            "v From the extension postgis, 3 objects",
            "> spatial_ref_sys, table, about 8.5 thousand rows",
            "st_area, function, takes geometry",
            "st_buffer, function, takes geometry",
        ]
    );
}

/// Until its screen exists it would be a key that pretends.
#[gpui_kit::test]
fn enter_on_a_function_or_a_type_does_nothing(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    for folder in ["functions", "types"] {
        click(&opened, arrow(&format!("1/public/{folder}")), cx);
        press(&opened, &["down", "enter"], cx);
    }
    assert_on(&opened, "1/public/type/order_state", cx);
    opened
        .desk
        .read_with(cx, |desk, _| assert!(desk.workspace().tabs().is_empty()));
}

/// A screen reader says by itself how deep a row is and which one of how many.
#[gpui_kit::test]
fn a_row_knows_its_level_and_its_place(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    click(&opened, arrow(ORDERS), cx);
    let tree = opened.for_screen_reader(cx);
    let nodes = tree["nodes"].as_object().unwrap();
    let of = |label: &str| {
        let node = nodes.values().find(|node| node["label"] == label);
        let node = node.unwrap_or_else(|| panic!("{label} is not there"));
        ["level", "position_in_set", "size_of_set"].map(|what| node[what].as_u64())
    };
    assert_eq!(of("orders-dev"), [Some(1), Some(1), Some(1)]);
    assert_eq!(of("billing, schema, 1 table"), [Some(2), Some(2), Some(3)]);
    assert_eq!(
        of("payments, table, about 640 rows"),
        [Some(3), Some(2), Some(6)]
    );
    assert_eq!(of("note, column, text"), [Some(4), Some(3), Some(5)]);
    let on = tree["active_descendant_focus"].as_str().unwrap();
    assert_eq!(
        nodes[on]["label"],
        "orders, table, about 8.4 million rows, 2 partitions"
    );
}
