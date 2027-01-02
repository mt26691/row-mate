//! Two sides, each with its own bar and its own tab on top.

use super::{
    FIRST, assert_focus, bar_within, choose, click, in_bar, open_elsewhere, press, press_at,
    press_button, says, tab, text_of, there, three, walk_to,
};
use crate::support::{Given, Opened, has_focus};
use gpui_kit::{ElementId, MouseButton, TestAppContext, point, px, test::TestWindowExt};
use std::time::Duration;
use tandem_app::strings::status;
use tandem_core::{Command, Side, TabId};
use tandem_testkit::script;

const DIVIDER: &str = "divider";
const LEFT: &str = "side-left";
const RIGHT: &str = "side-right";

/// "failed captures" is on the right, the other two are on the left, and the focus is in "refunds today".
fn split(cx: &mut TestAppContext) -> Opened {
    let given = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .tab(1, "refunds today", "SELECT 1")
        .tab(1, "failed captures", "SELECT 2")
        .on_the_right()
        .tab(2, "daily totals", "SELECT 3");
    given.open(cx)
}

/// The names in the bar of each side, and which one is on top there.
fn bars(opened: &Opened, cx: &mut TestAppContext) -> [(Vec<String>, Option<usize>); 2] {
    opened.look(cx, |window, _| {
        [LEFT, RIGHT].map(|side| match window.try_find(side) {
            Some(_) => {
                let bounds = window.find(side).bounds();
                bar_within(window, |tab| bounds.contains(&tab))
            }
            None => (Vec::new(), None),
        })
    })
}

#[track_caller]
fn assert_bars(opened: &Opened, left: &str, right: &str, cx: &mut TestAppContext) {
    let drawn = bars(opened, cx).map(|(names, on_top)| {
        let names = names.iter().enumerate();
        let names = names.map(|(at, name)| match Some(at) == on_top {
            true => format!("[{name}]"),
            false => name.clone(),
        });
        names.collect::<Vec<_>>().join(" ")
    });
    assert_eq!(drawn, [left.to_owned(), right.to_owned()]);
}

fn focused(opened: &Opened, cx: &mut TestAppContext) -> Side {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().layout().focused)
}

/// Types a letter, and says which tab it went into.
#[track_caller]
fn assert_typing_goes_into(opened: &Opened, name: &str, cx: &mut TestAppContext) {
    press(opened, &["ctrl-end", "x"], cx);
    let changed = opened.desk.update(cx, |desk, _| {
        let tabs = desk.workspace().tabs().iter();
        let mut changed = tabs.filter(|tab| tab.text.to_string().ends_with('x'));
        let tab = changed.next().expect("the letter is nowhere");
        assert!(changed.next().is_none());
        tab.name().map(|name| name.to_string())
    });
    assert_eq!(changed.as_deref(), Some(name));
    press(opened, &["backspace"], cx);
}

/// How wide the sidebar and the two sides are.
fn widths(opened: &Opened, cx: &mut TestAppContext) -> [f32; 3] {
    opened.look(cx, |window, _| {
        ["sidebar", LEFT, RIGHT].map(|id| {
            let found = window.try_find(id);
            found.map_or(0., |found| f32::from(found.bounds().size.width))
        })
    })
}

fn on_divider(opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| has_focus(window, DIVIDER))
}

fn click_on(opened: &Opened, side: &str, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let (side, id) = (side.to_owned(), id.into());
    opened.look(cx, |window, cx| window.within(side).click(id, cx));
}

// ------------------------------------------------------------ to the other side

#[gpui_kit::test]
fn the_key_moves_a_tab_over_and_the_last_one_ends_the_split(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["ctrl-\\"], cx);
    assert_bars(
        &opened,
        "[failed captures] daily totals",
        "[refunds today]",
        cx,
    );
    assert_typing_goes_into(&opened, "refunds today", cx);

    press(&opened, &["ctrl-\\"], cx);
    assert_bars(
        &opened,
        "failed captures daily totals [refunds today]",
        "",
        cx,
    );
    assert_typing_goes_into(&opened, "refunds today", cx);
}

#[gpui_kit::test]
fn the_only_tab_stays_and_an_empty_one_opens_beside_it(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev").source("billing-dev");
    let opened = given.tab(2, "daily totals", "SELECT 3").open(cx);
    press(&opened, &["ctrl-\\"], cx);
    assert_bars(&opened, "[daily totals]", "[billing-dev]", cx);
    assert_eq!(text_of(&opened, 1, cx), "");
    press(&opened, &["a"], cx);
    assert_eq!(text_of(&opened, 1, cx), "a");
    assert_eq!(text_of(&opened, 0, cx), "SELECT 3");

    press(&opened, &["ctrl-w"], cx);
    assert_bars(&opened, "[daily totals]", "", cx);
    assert_typing_goes_into(&opened, "daily totals", cx);
}

#[gpui_kit::test]
fn the_menu_moves_the_tab_that_it_belongs_to(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press_button(&opened, tab(2), MouseButton::Right, cx);
    choose(&opened, "Move to the other side", cx);
    assert_bars(
        &opened,
        "[refunds today] failed captures",
        "[daily totals]",
        cx,
    );
    assert_typing_goes_into(&opened, "daily totals", cx);
}

#[gpui_kit::test]
fn a_tab_can_be_dropped_on_the_other_bar(cx: &mut TestAppContext) {
    let opened = split(cx);
    press(&opened, &["ctrl-\\", "ctrl-alt-\\"], cx);
    assert_bars(
        &opened,
        "[daily totals]",
        "failed captures [refunds today]",
        cx,
    );
    // Before the first one over there.
    opened.look(cx, |window, cx| {
        let from = window.find(tab(2)).bounds().center();
        let to = window.find(tab(1)).bounds().origin + point(px(6.), px(10.));
        window.drag(from, to, cx);
    });
    assert_bars(
        &opened,
        "[daily totals] failed captures refunds today",
        "",
        cx,
    );

    let opened = split(cx);
    opened.look(cx, |window, cx| {
        let from = window.find(tab(0)).bounds().center();
        let to = window.find(tab(1)).bounds().origin + point(px(6.), px(10.));
        window.drag(from, to, cx);
    });
    assert_bars(
        &opened,
        "[daily totals]",
        "[refunds today] failed captures",
        cx,
    );
    assert_typing_goes_into(&opened, "refunds today", cx);
}

#[gpui_kit::test]
fn what_is_no_tab_does_not_go_to_the_other_side(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    press(&opened, &["ctrl-\\", "ctrl-alt-\\"], cx);
    assert!(there(&opened, "start-title", cx));

    let opened = three().open(cx);
    click(&opened, "sidebar-add", cx);
    press(&opened, &["ctrl-\\"], cx);
    assert!(there(&opened, ("tab-form", 1_u64), cx));
    assert_bars(
        &opened,
        "refunds today failed captures daily totals [New source]",
        "",
        cx,
    );
}

// ------------------------------------------------------------ working on both sides

#[gpui_kit::test]
fn a_key_goes_to_the_other_side_and_back(cx: &mut TestAppContext) {
    let opened = split(cx);
    assert_typing_goes_into(&opened, "refunds today", cx);
    press(&opened, &["ctrl-alt-\\"], cx);
    assert_typing_goes_into(&opened, "failed captures", cx);
    press(&opened, &["ctrl-alt-\\"], cx);
    assert_typing_goes_into(&opened, "refunds today", cx);
}

#[gpui_kit::test]
fn a_press_on_the_other_side_goes_there_whatever_it_is_on(cx: &mut TestAppContext) {
    let opened = split(cx);
    opened.look(cx, |window, cx| {
        let text = window.within(RIGHT).find("editor").bounds();
        press_at(window, text.top_right() + point(px(-40.), px(40.)), cx);
    });
    assert_eq!(focused(&opened, cx), Side::Right);
    assert_typing_goes_into(&opened, "failed captures", cx);

    // A button takes no focus itself.
    opened.connector.on("SELECT 1", script().rows(1));
    click_on(&opened, LEFT, "editor-run", cx);
    opened.settle(cx);
    assert_eq!(focused(&opened, cx), Side::Left);
    let ran = opened.desk.read_with(cx, |desk, _| {
        let tabs = desk.workspace().tabs().iter();
        tabs.map(|tab| tab.run.is_some()).collect::<Vec<_>>()
    });
    assert_eq!(ran, [true, false, false]);
    assert_typing_goes_into(&opened, "refunds today", cx);
}

#[gpui_kit::test]
fn the_keys_for_tabs_stay_on_their_side(cx: &mut TestAppContext) {
    let opened = split(cx);
    for top in ["daily totals", "refunds today", "daily totals"] {
        press(&opened, &["ctrl-tab"], cx);
        assert_typing_goes_into(&opened, top, cx);
    }
    press(&opened, &["ctrl-alt-\\", "ctrl-tab"], cx);
    assert_typing_goes_into(&opened, "failed captures", cx);

    click(&opened, tab(0), cx);
    press(&opened, &["ctrl-shift-pagedown"], cx);
    assert_bars(
        &opened,
        "daily totals [refunds today]",
        "[failed captures]",
        cx,
    );
    press(&opened, &["ctrl-shift-pagedown"], cx);
    assert_bars(
        &opened,
        "daily totals [refunds today]",
        "[failed captures]",
        cx,
    );

    // The same with the arrow keys in the bar, which comes after the rows of the other side.
    press(&opened, &["ctrl-alt-\\"], cx);
    walk_to(&opened, |opened, cx| in_bar(opened, 0, cx), cx);
    for at in [2, 0, 2] {
        press(&opened, &["right"], cx);
        assert!(in_bar(&opened, at, cx));
    }
}

#[gpui_kit::test]
fn each_bar_opens_its_own_tabs_and_its_own_list(cx: &mut TestAppContext) {
    let opened = split(cx);
    click_on(&opened, RIGHT, "tabs-new", cx);
    assert_bars(
        &opened,
        "[refunds today] daily totals",
        "failed captures [orders-dev]",
        cx,
    );
    assert_eq!(focused(&opened, cx), Side::Right);

    for _ in 0..9 {
        click_on(&opened, RIGHT, "tabs-new", cx);
    }
    press(&opened, &["ctrl-alt-\\"], cx);
    click_on(&opened, RIGHT, "tabs-all", cx);
    opened.look(cx, |window, _| {
        let (list, side) = (window.find("tabs-list"), window.find(RIGHT));
        assert_eq!(list.bounds().right() + px(6.), side.bounds().right());
    });
    // The button closes it too, and then the focus is where it was.
    click_on(&opened, RIGHT, "tabs-all", cx);
    assert!(!there(&opened, "tabs-list", cx));
    assert_typing_goes_into(&opened, "refunds today", cx);
    assert_eq!(focused(&opened, cx), Side::Left);
}

#[gpui_kit::test]
fn the_form_for_a_source_opens_on_the_side_with_the_focus(cx: &mut TestAppContext) {
    let opened = split(cx);
    press(&opened, &["ctrl-alt-\\"], cx);
    click(&opened, "sidebar-add", cx);
    assert_bars(
        &opened,
        "[refunds today] daily totals",
        "failed captures [New source]",
        cx,
    );
    // Going to the other side leaves it on top here.
    press(&opened, &["ctrl-alt-\\"], cx);
    assert_typing_goes_into(&opened, "refunds today", cx);
    assert!(there(&opened, "form-address", cx));

    // With the last tab over there the side goes, and the form stays.
    press_button(&opened, tab(1), MouseButton::Middle, cx);
    assert_bars(&opened, "refunds today daily totals [New source]", "", cx);
    press(&opened, &["ctrl-w"], cx);
    assert_bars(&opened, "[refunds today] daily totals", "", cx);
}

#[gpui_kit::test]
fn the_status_bar_speaks_about_the_side_with_the_focus(cx: &mut TestAppContext) {
    let opened = split(cx);
    press(&opened, &["ctrl-tab"], cx);
    let about = |opened: &Opened, cx: &mut TestAppContext| says(opened, ("status", 1_usize), cx);
    assert_eq!(
        about(&opened, cx),
        Some(status::connects_when("billing-dev"))
    );
    press(&opened, &["ctrl-alt-\\"], cx);
    assert_eq!(
        about(&opened, cx),
        Some(status::connects_when("orders-dev"))
    );
}

#[gpui_kit::test]
fn a_tab_that_is_seen_on_the_other_side_needs_no_mark(cx: &mut TestAppContext) {
    let opened = split(cx);
    opened.connector.on("SELECT 2", script().rows(1));
    let slow = script().wait(Duration::from_secs(1)).rows(1);
    opened.connector.on("SELECT 3", slow);
    click_on(&opened, RIGHT, "editor-run", cx);
    press(
        &opened,
        &["ctrl-alt-\\", "ctrl-tab", "ctrl-enter", "ctrl-tab"],
        cx,
    );
    opened.pass(cx, Duration::from_secs(2));
    assert_bars(
        &opened,
        "[refunds today] daily totals, done",
        "[failed captures]",
        cx,
    );
}

// ------------------------------------------------------------ the focus is never lost

#[gpui_kit::test]
fn closing_on_the_other_side_leaves_the_focus_where_it_is(cx: &mut TestAppContext) {
    let opened = split(cx);
    press_button(&opened, tab(1), MouseButton::Middle, cx);
    assert_bars(&opened, "[refunds today] daily totals", "", cx);
    assert_typing_goes_into(&opened, "refunds today", cx);

    // The tabs of the right side become those of the left one when that has none left.
    let opened = split(cx);
    press(&opened, &["ctrl-alt-\\"], cx);
    press_button(&opened, tab(2), MouseButton::Middle, cx);
    press_button(&opened, tab(0), MouseButton::Middle, cx);
    assert_bars(&opened, "[failed captures]", "", cx);
    assert_typing_goes_into(&opened, "failed captures", cx);
}

#[gpui_kit::test]
fn what_goes_with_a_side_gives_the_focus_to_a_tab(cx: &mut TestAppContext) {
    // The pane was in its rows before, and from there `F6` goes into the text.
    let whole_right = |opened: &Opened, keys: &[&str], cx: &mut TestAppContext| {
        press_button(opened, tab(1), MouseButton::Middle, cx);
        assert_bars(opened, "[refunds today] daily totals", "", cx);
        press(opened, keys, cx);
        assert_typing_goes_into(opened, "refunds today", cx);
    };
    let in_bar_there = |opened: &Opened, cx: &mut TestAppContext| in_bar(opened, 1, cx);
    // In the bar over there.
    let opened = split(cx);
    walk_to(&opened, in_bar_there, cx);
    // Whoever closes in a bar stays in one.
    whole_right(&opened, &["enter", "f6"], cx);

    // On the line between the two.
    let opened = split(cx);
    walk_to(&opened, on_divider, cx);
    whole_right(&opened, &["f6"], cx);

    // By the key, which leaves a person in the bar there.
    let opened = split(cx);
    walk_to(&opened, in_bar_there, cx);
    press(&opened, &["ctrl-\\"], cx);
    assert!(in_bar(&opened, 1, cx));
    assert_bars(
        &opened,
        "refunds today daily totals [failed captures]",
        "",
        cx,
    );
}

#[gpui_kit::test]
fn somebody_else_who_opens_and_closes_tabs_does_not_take_the_focus(cx: &mut TestAppContext) {
    let opened = split(cx);
    opened
        .send(
            cx,
            Command::CloseTab {
                tab: TabId::new(1002),
            },
        )
        .unwrap();
    assert_typing_goes_into(&opened, "refunds today", cx);
    open_elsewhere(&opened, "locks", cx);
    assert_typing_goes_into(&opened, "locks", cx);
}

// ------------------------------------------------------------ the divider

#[gpui_kit::test]
fn both_sides_have_the_room_that_the_design_says(cx: &mut TestAppContext) {
    let opened = split(cx);
    assert_eq!(widths(&opened, cx), [256., 592., 592.]);
    opened.resize(cx, 1240., 680.);
    assert_eq!(widths(&opened, cx), [0., 620., 620.]);
    opened.resize(cx, 1024., 680.);
    assert_eq!(widths(&opened, cx), [0., 512., 512.]);
}

#[gpui_kit::test]
fn the_mouse_moves_the_divider_as_far_as_both_sides_have_room(cx: &mut TestAppContext) {
    let opened = split(cx);
    opened.resize(cx, 2000., 900.);
    assert_eq!(widths(&opened, cx), [256., 872., 872.]);
    let pull = |opened: &Opened, to: f32, cx: &mut TestAppContext| {
        opened.look(cx, |window, cx| {
            let from = window.find(DIVIDER).bounds().center() + point(px(3.), px(0.));
            window.drag(from, point(px(to), from.y), cx);
        });
        widths(opened, cx)
    };
    let [_, left, right] = pull(&opened, 956., cx);
    assert!((left - 700.).abs() <= 1. && (left + right - 1744.).abs() < 0.1);
    assert_eq!(pull(&opened, 10., cx), [256., 570., 1174.]);
    assert_eq!(pull(&opened, 1990., cx), [256., 1174., 570.]);
    assert_typing_goes_into(&opened, "refunds today", cx);

    opened.look(cx, |window, cx| {
        window.double_click(DIVIDER, cx);
    });
    assert_eq!(widths(&opened, cx), [256., 872., 872.]);
}

#[gpui_kit::test]
fn the_arrow_keys_move_the_divider_and_enter_makes_both_sides_equal(cx: &mut TestAppContext) {
    let opened = split(cx);
    opened.resize(cx, 2000., 900.);
    walk_to(&opened, on_divider, cx);
    press(&opened, &["right", "right", "right", "left"], cx);
    let [_, left, _] = widths(&opened, cx);
    assert!((left - 904.).abs() <= 2., "{left}");
    press(&opened, &["enter"], cx);
    assert_eq!(widths(&opened, cx), [256., 872., 872.]);

    // Where there is no room to choose, what was chosen is kept for later.
    press(&opened, &["right"], cx);
    opened.resize(cx, 1100., 900.);
    assert_focus(&opened, DIVIDER, cx);
    press(&opened, &["left", "left"], cx);
    assert_eq!(widths(&opened, cx), [0., 550., 550.]);
    opened.resize(cx, 2000., 900.);
    let [_, left, _] = widths(&opened, cx);
    assert!((left - 888.).abs() <= 2., "{left}");
}

/// The keys behind "Run" are drawn, so only the width of the button shows whether they are there.
#[gpui_kit::test]
fn run_says_its_keys_only_where_there_is_room(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    let run = |opened: &Opened, cx: &mut TestAppContext| {
        opened.look(cx, |window, _| {
            let button = window.within(LEFT).find("editor-run");
            f32::from(button.bounds().size.width)
        })
    };
    let wide = run(&opened, cx);
    press(&opened, &["ctrl-\\"], cx);
    assert!(run(&opened, cx) < wide - 30.);
    opened.resize(cx, 2000., 900.);
    assert_eq!(run(&opened, cx), wide);
}

// ------------------------------------------------------------ after a restart

#[gpui_kit::test]
fn a_split_comes_back_with_both_tabs_on_top_and_the_focus_on_its_side(cx: &mut TestAppContext) {
    let given = three()
        .on_the_right()
        .tab(1, "slow payouts", "SELECT 4")
        .on_the_right()
        .layout(|layout| {
            layout.right = Some(TabId::new(1004));
            layout.left = Some(TabId::new(1002));
            layout.focused = Side::Right;
        });
    let opened = given.open(cx);
    assert_bars(
        &opened,
        "refunds today [failed captures]",
        "daily totals [slow payouts]",
        cx,
    );
    assert_typing_goes_into(&opened, "slow payouts", cx);
    press(&opened, &["ctrl-1"], cx);
    crate::sidebar::assert_on(&opened, FIRST, cx);
}
