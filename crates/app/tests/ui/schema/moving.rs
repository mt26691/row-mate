//! What is read or folded moves nothing under the hand, and only what is seen is drawn.

use super::*;
use gpui_kit::{Pixels, ScrollDelta, point, px};
use tandem_core::Panel;

fn many(tables: usize) -> Given {
    let given = Given::new().source("orders-dev");
    let name = |at| format!("t_{at:04}");
    let schema = Schema {
        relations: relations((0..tables).map(|at| table("public", &name(at), &[("id", "int8")]))),
        ..public()
    };
    given.connector.set_catalog(
        schema_list(&[schema.clone(), billing()]),
        vec![schema, billing()],
    );
    given
}

/// Where a row begins, counted from the top of the window.
fn top(opened: &Opened, id: &'static str, cx: &mut TestAppContext) -> Option<Pixels> {
    opened.look(cx, |window, _| Some(window.try_find(id)?.bounds().top()))
}

fn scroll(opened: &Opened, by: f32, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| {
        window.scroll("sources", ScrollDelta::Pixels(point(px(0.), px(-by))), cx);
    });
}

#[gpui_kit::test]
fn five_thousand_tables_are_as_many_elements_as_fit(cx: &mut TestAppContext) {
    let opened = many(5_000).open(cx);
    unfold_public(&opened, cx);
    let drawn = rows(&opened, cx).len();
    assert!((20..60).contains(&drawn), "{drawn}");
    press(&opened, &["end"], cx);
    assert!(rows(&opened, cx).len() < 60);
    assert!(there(&opened, "1/billing", cx));
    press(&opened, &["home"], cx);
    assert!(there(&opened, "1/public/table/t_0000", cx));
}

#[gpui_kit::test]
fn the_source_and_the_schema_stay_at_the_top(cx: &mut TestAppContext) {
    let opened = many(200).open(cx);
    unfold_public(&opened, cx);
    let first = top(&opened, "sources", cx).unwrap();
    scroll(&opened, 1_000., cx);
    assert_eq!(top(&opened, "stuck/1", cx), Some(first));
    assert_eq!(top(&opened, "stuck/1/public", cx), Some(first + px(24.)));
    // Going up with the keys, a row comes out below them.
    click(&opened, "1/public/table/t_0050", cx);
    press(&opened, &["up"; 20], cx);
    assert_on(&opened, "1/public/table/t_0030", cx);
    let at = top(&opened, "1/public/table/t_0030", cx).unwrap();
    assert!(at >= first + px(48.), "{at:?}, {first:?}");

    click(&opened, arrow(PUBLIC), cx);
    assert_eq!(rows(&opened, cx).len(), 3);
    assert_eq!(
        top(&opened, PUBLIC, cx),
        Some(first + px(24.)),
        "folded, it is where it was seen"
    );
}

/// Tables come in pieces, in the order of their names, above and below where the person is.
#[gpui_kit::test]
fn a_catalog_that_arrives_moves_nothing_under_the_hand(cx: &mut TestAppContext) {
    let opened = many(200).open(cx);
    unfold_public(&opened, cx);
    scroll(&opened, 1_000., cx);
    let row = "1/public/table/t_0050";
    click(&opened, row, cx);
    let before = top(&opened, row, cx).unwrap();

    let named = |letter: char, all: usize| {
        (0..all).map(move |at| table("public", &format!("{letter}_{at:04}"), &[]))
    };
    let more = Schema {
        relations: relations(named('a', 100).chain(named('t', 200))),
        ..public()
    };
    opened.connector.set_catalog(
        schema_list(&[more.clone(), billing()]),
        vec![more, billing()],
    );
    opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().sources().next().unwrap();
        desk.runtime().catalogs().read_again(source, of("public"));
    });
    opened.pass(cx, Duration::from_millis(100));
    assert_eq!(opened.connector.catalogs().len(), 3);
    assert_eq!(top(&opened, row, cx), Some(before));
    assert_on(&opened, row, cx);
    press(&opened, &["home"], cx);
    assert!(there(&opened, "1/public/table/a_0000", cx));
}

/// A table that somebody dropped takes the selection along to what it stood in.
#[gpui_kit::test]
fn a_selected_row_that_is_gone_leaves_the_selection_near(cx: &mut TestAppContext) {
    let opened = many(3).open(cx);
    unfold_public(&opened, cx);
    click(&opened, "1/public/table/t_0001", cx);
    let less = Schema {
        relations: relations([table("public", "t_0000", &[])]),
        ..public()
    };
    opened
        .connector
        .set_catalog(schema_list(std::slice::from_ref(&less)), vec![less]);
    press(&opened, &["shift-f10", "up", "enter"], cx);
    assert_eq!(opened.connector.catalogs().len(), 3);
    assert_on(&opened, PUBLIC, cx);
}

#[gpui_kit::test]
fn at_200_pixels_every_row_stays_within_the_sidebar(cx: &mut TestAppContext) {
    let opened = shop()
        .layout(|layout| layout.sidebar = Panel::shown(200))
        .open(cx);
    unfold_public(&opened, cx);
    opened.look(cx, |window, _| {
        let (tree, row) = (window.find("sources"), window.find(ORDERS));
        assert_eq!(tree.bounds().size.width, px(200.));
        assert!(row.bounds().right() <= tree.bounds().right());
    });
}
