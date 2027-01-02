//! Moving a source with the mouse.

use super::*;
use gpui_kit::{Bounds, MouseButton, Pixels, Point, point, px, test::TestEventExt};

fn drag(
    opened: &Opened,
    from: (&'static str, u64),
    to: impl Into<ElementId>,
    cx: &mut TestAppContext,
) {
    let to = to.into();
    opened.look(cx, |window, cx| {
        let from = window.find(from).bounds().center();
        let to = window.find(to).bounds().center();
        window.drag(from, to, cx);
    });
    opened.pass(cx, TOLD);
}

/// The button is pressed here and held until there.
fn pull(opened: &Opened, from: Point<Pixels>, to: Point<Pixels>, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| {
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(from + point(px(4.), px(4.)), Some(MouseButton::Left), cx);
        window.pointer_move(to, Some(MouseButton::Left), cx);
    });
}

fn bounds(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Bounds<Pixels> {
    opened.look(cx, |window, _| window.find(id).bounds())
}

#[gpui_kit::test]
fn a_source_goes_to_the_group_whose_row_it_is_dropped_on(cx: &mut TestAppContext) {
    let opened = given()
        .layout(|layout| layout.folded = vec![named("prod")])
        .open(cx);
    // Onto a folded group, which unfolds.
    drag(&opened, REHEARSAL, PROD, cx);
    assert_eq!(group_of(&opened, 5, cx).as_deref(), Some("prod"));
    assert!(folded(&opened, cx).is_empty());
    assert_on(&opened, REHEARSAL, cx);
    // Onto a source in a group.
    drag(&opened, LOOSE, STAGING, cx);
    assert_eq!(group_of(&opened, 1, cx).as_deref(), Some("test"));
    assert_eq!(opened.connector.connections(), 0);
    assert!(
        opened
            .desk
            .read_with(cx, |desk, _| desk.workspace().tabs().is_empty()),
        "it was no click"
    );
    opened.press("secondary-z", cx);
    assert_eq!(group_of(&opened, 1, cx), None);
}

#[gpui_kit::test]
fn a_source_that_is_dropped_among_those_without_a_group_has_none(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    drag(&opened, STAGING, LOOSE, cx);
    assert_eq!(group_of(&opened, 3, cx), None);
}

#[gpui_kit::test]
fn what_is_dropped_elsewhere_stays(cx: &mut TestAppContext) {
    let opened = given().tab(1, "refunds", "SELECT 1").open(cx);
    // In its own group.
    drag(&opened, STAGING, TEST, cx);
    // Below all rows, and outside of the sidebar.
    for aside in [0., 500.] {
        opened.look(cx, |window, cx| {
            let from = window.find(STAGING).bounds().center();
            window.drag(from, point(from.x + px(aside), px(600.)), cx);
        });
        opened.pass(cx, TOLD);
    }
    assert_eq!(rows(&opened, cx), ALL);
    assert_eq!(foot(&opened, cx), None);
}

/// Otherwise there would be no row that means it.
#[gpui_kit::test]
fn a_row_for_no_group_is_there_while_all_others_have_one(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("staging-primary")
        .in_group("test")
        .source("refund-rehearsal")
        .in_group("test")
        .open(cx);
    let from = bounds(&opened, REPLICA, cx).center();
    pull(&opened, from, from + point(px(0.), px(12.)), cx);
    let none = bounds(&opened, "group-none", cx).center();
    opened.look(cx, |window, cx| {
        window.pointer_move(none, Some(MouseButton::Left), cx);
        window.pointer_up(none, MouseButton::Left, cx);
    });
    opened.pass(cx, TOLD);
    assert_eq!(group_of(&opened, 2, cx), None);
    assert!(!there(&opened, "group-none", cx));
    assert_eq!(
        rows(&opened, cx),
        [
            "> refund-rehearsal",
            "v test, group, 1 source",
            "> staging-primary"
        ]
    );
}

#[gpui_kit::test]
fn without_groups_nothing_can_be_dragged(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .open(cx);
    let from = bounds(&opened, LOOSE, cx).center();
    pull(&opened, from, from + point(px(0.), px(24.)), cx);
    opened.look(cx, |_, cx| assert!(!cx.has_active_drag()));
    assert!(!there(&opened, "group-none", cx));
}

/// 60 sources, of which the last one stands alone in `test`. They need more room than there is.
fn many() -> Given {
    let many = (0..60).fold(Given::new(), |given, at| {
        given.source(&format!("orders-{at}")).in_group("prod")
    });
    many.source("staging-primary").in_group("test")
}

#[gpui_kit::test]
fn the_list_moves_on_while_a_source_is_held_near_its_end(cx: &mut TestAppContext) {
    let opened = many().open(cx);
    let from = bounds(&opened, LOOSE, cx).center();
    let tree = bounds(&opened, "sources", cx);
    assert!(!there(&opened, TEST, cx));
    pull(&opened, from, point(from.x, tree.bottom() - px(6.)), cx);
    for _ in 0..300 {
        opened.pass(cx, Duration::from_millis(16));
    }
    let to = bounds(&opened, TEST, cx).center();
    opened.look(cx, |window, cx| {
        window.pointer_move(to, Some(MouseButton::Left), cx);
        window.pointer_up(to, MouseButton::Left, cx);
    });
    opened.pass(cx, TOLD);
    assert_eq!(group_of(&opened, 1, cx).as_deref(), Some("test"));
}
