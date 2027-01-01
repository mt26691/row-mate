//! How the bar shares out its room, and which names stand in it.

use super::*;
use gpui_kit::{ScrollDelta, point, px};

fn many(number: usize) -> Given {
    let given = Given::new().source("orders-dev").source("billing-dev");
    (0..number).fold(given, |given, at| {
        given.tab(1, &format!("captures per provider {at}"), "SELECT 1")
    })
}

#[gpui_kit::test]
fn with_room_there_is_no_list_button(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.look(cx, |window, _| {
        assert!(window.try_find("tabs-all").is_none());
        let (last, new) = (
            window.find(tab(2)).bounds(),
            window.find("tabs-new").bounds(),
        );
        assert!(new.left() > last.right() && new.left() < last.right() + px(20.));
    });
}

#[gpui_kit::test]
fn twelve_tabs_narrow_and_the_one_on_top_does_not(cx: &mut TestAppContext) {
    let opened = many(12).open(cx);
    opened.look(cx, |window, _| {
        let all = window.find("tabs-all");
        assert_eq!(all.label(), Some("All 12 tabs"));
        let widths: Vec<_> = (0..12)
            .map(|at| window.find(tab(at)).bounds().size.width)
            .collect();
        assert!(
            widths[1..]
                .iter()
                .all(|width| *width >= px(119.) && *width < widths[0])
        );
        let row = window.find("tabs").bounds();
        assert!(window.find("tabs-new").bounds().left() >= row.right());
        assert!(all.bounds().right() <= window.find("tab-bar").bounds().right());
    });
}

#[gpui_kit::test]
fn of_sixty_tabs_the_one_on_top_is_in_view(cx: &mut TestAppContext) {
    let opened = many(60).open(cx);
    let in_view = |opened: &Opened, at: u64, cx: &mut TestAppContext| {
        opened.look(cx, |window, _| {
            let (row, tab) = (window.find("tabs").bounds(), window.find(tab(at)).bounds());
            tab.left() >= row.left() && tab.right() <= row.right()
        })
    };
    assert!(in_view(&opened, 0, cx));
    assert!(!in_view(&opened, 59, cx));
    press(&opened, &["ctrl-shift-tab"], cx);
    assert!(in_view(&opened, 59, cx));
    press(&opened, &["ctrl-shift-tab"; 30], cx);
    assert!(in_view(&opened, 29, cx));
    // The wheel looks at the others, and the next step comes back.
    opened.look(cx, |window, cx| {
        let wheel = ScrollDelta::Pixels(point(px(0.), px(4_000.)));
        window.scroll("tabs", wheel, cx);
    });
    assert!(in_view(&opened, 0, cx) && !in_view(&opened, 29, cx));
    press(&opened, &["ctrl-tab"], cx);
    assert!(in_view(&opened, 30, cx));
    // Letters in the text do not move it.
    let before = opened.look(cx, |window, _| window.find(tab(30)).bounds());
    opened.look(cx, |window, cx| window.input("x", cx));
    assert_eq!(
        opened.look(cx, |window, _| window.find(tab(30)).bounds()),
        before
    );
}

#[gpui_kit::test]
fn a_tab_is_called_by_its_text_and_by_its_source_without_one(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .tab(1, "", "SELECT 1")
        .tab(1, "", "-- Đối soát hoàn tiền\nSELECT 2")
        .tab(1, "payments", "")
        .tab(2, "payments", "")
        .open(cx);
    let names = ["orders-dev", "Đối soát hoàn tiền", "payments", "payments"];
    assert_bar(&opened, &names, 0, cx);
    opened.look(cx, |window, cx| window.input("-- refunds\n", cx));
    let names = ["refunds", "Đối soát hoàn tiền", "payments", "payments"];
    assert_bar(&opened, &names, 0, cx);
}

#[gpui_kit::test]
fn a_screen_reader_hears_the_name_the_source_and_the_place(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.look(cx, |window, _| {
        assert_eq!(window.find("tabs").role(), Some(Role::TabList));
        assert_eq!(
            window.find(tab(2)).label(),
            Some("daily totals, billing-dev, Development")
        );
    });
}
