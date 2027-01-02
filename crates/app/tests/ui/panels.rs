//! The sidebar, the place of the window and the line about our own storage.

use crate::{
    sidebar::assert_on,
    support::{Given, Opened, has_focus},
    tabs::{FIRST, SECOND, assert_focus, click, press, says, text_of, there, three},
};
use gpui_kit::{
    App, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    TestAppContext, Window, component::WindowExt, point, px, test::TestWindowExt,
};
use std::time::Duration;
use tandem_app::strings::storage as text;
use tandem_core::{Fills, Layout, Panel, WindowPlace, Within};

const EDGE: &str = "sidebar-edge";
/// Longer than the window waits before it says where it is.
const MOVED: Duration = Duration::from_millis(600);

fn layout(opened: &Opened, cx: &mut TestAppContext) -> Layout {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().layout().clone())
}

/// Two tabs, one on each side.
fn split() -> Given {
    three().on_the_right()
}

/// How wide the sidebar is, and where the tabs begin.
fn widths(opened: &Opened, cx: &mut TestAppContext) -> (Option<f32>, f32) {
    opened.look(cx, |window, _| {
        let sidebar = window.try_find("sidebar");
        (
            sidebar.map(|sidebar| f32::from(sidebar.bounds().size.width)),
            f32::from(window.find("side-left").bounds().left()),
        )
    })
}

fn mouse(window: &mut Window, event: PlatformInput, cx: &mut App) {
    window.dispatch_event(event, cx);
    window.render_frame(cx);
}

/// Takes the edge of the sidebar and goes with it to each of these places, counted from the left.
fn pull(opened: &Opened, to: &[f32], cx: &mut TestAppContext) {
    let button = MouseButton::Left;
    let mut at: Point<Pixels> = opened.look(cx, |window, cx| {
        let at = window.find(EDGE).bounds().center();
        // The band can stand out of the window.
        let at = point(at.x.max(px(1.)), at.y);
        let press = MouseDownEvent {
            button,
            position: at,
            click_count: 1,
            ..MouseDownEvent::default()
        };
        let moved = MouseMoveEvent {
            position: at,
            ..MouseMoveEvent::default()
        };
        mouse(window, PlatformInput::MouseMove(moved), cx);
        mouse(window, PlatformInput::MouseDown(press), cx);
        at
    });
    for x in to {
        at.x = px(*x);
        opened.look(cx, |window, cx| {
            let moved = MouseMoveEvent {
                position: at,
                pressed_button: Some(button),
                ..MouseMoveEvent::default()
            };
            mouse(window, PlatformInput::MouseMove(moved), cx);
        });
    }
    opened.look(cx, |window, cx| {
        let release = MouseUpEvent {
            button,
            position: at,
            click_count: 1,
            ..MouseUpEvent::default()
        };
        mouse(window, PlatformInput::MouseUp(release), cx);
    });
}

// ------------------------------------------------------------ the sidebar

#[gpui_kit::test]
fn the_key_goes_to_the_sidebar_then_hides_it_and_brings_it_back(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["ctrl-1"], cx);
    assert_on(&opened, FIRST, cx);
    press(&opened, &["down"], cx);
    assert_on(&opened, SECOND, cx);

    press(&opened, &["ctrl-1"], cx);
    assert_eq!(widths(&opened, cx), (None, 0.));
    assert!(!layout(&opened, cx).sidebar.shown, "it stays away");
    opened.look(cx, |window, cx| {
        window.input("x", cx);
    });
    let text = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].text.to_string());
    assert!(
        text.contains('x'),
        "the next key goes into the text: {text}"
    );

    press(&opened, &["ctrl-1"], cx);
    assert_eq!(widths(&opened, cx), (Some(256.), 256.));
    assert_on(&opened, SECOND, cx);
    assert!(layout(&opened, cx).sidebar.shown);
}

#[gpui_kit::test]
fn without_a_source_the_key_goes_to_the_button_that_adds_one(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    press(&opened, &["ctrl-1"], cx);
    assert_focus(&opened, "sidebar-add", cx);
    press(&opened, &["enter"], cx);
    assert!(there(&opened, ("tab-form", 1_u64), cx));
}

#[gpui_kit::test]
fn a_press_beside_the_sources_goes_to_them(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.look(cx, |window, cx| {
        let below = window.find("sidebar").bounds().bottom_left() + point(px(40.), px(-40.));
        window.drag(below, below, cx);
    });
    assert_on(&opened, FIRST, cx);
}

#[gpui_kit::test]
fn the_mouse_makes_the_sidebar_wider_and_narrower_within_its_limits(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    for (to, width) in [(300., 300.), (620., 400.), (150., 200.)] {
        pull(&opened, &[to - 20., to], cx);
        assert_eq!(widths(&opened, cx), (Some(width), width), "to {to}");
        assert_eq!(layout(&opened, cx).sidebar.width.get(), width as i32);
    }
    opened.look(cx, |window, cx| {
        assert!(window.focused(cx).is_some());
        assert!(!has_focus(window, EDGE), "the keys stay with the text");
    });
}

#[gpui_kit::test]
fn pushed_out_of_the_window_the_sidebar_goes_and_comes_back_the_same_way(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["ctrl-1"], cx);
    pull(&opened, &[180., 40.], cx);
    assert_eq!(widths(&opened, cx), (None, 0.));
    assert!(!layout(&opened, cx).sidebar.shown);
    press(&opened, &["ctrl-end", "y"], cx);
    let typed = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].text.to_string());
    assert_eq!(typed, "SELECT 1y", "the focus left with the sidebar");

    pull(&opened, &[60., 220., 260.], cx);
    assert_eq!(widths(&opened, cx), (Some(260.), 260.));

    // One press without a pull is enough.
    press(&opened, &["ctrl-1", "ctrl-1"], cx);
    assert_eq!(widths(&opened, cx).0, None);
    pull(&opened, &[], cx);
    assert_eq!(widths(&opened, cx).0, Some(260.));
}

#[gpui_kit::test]
fn the_arrow_keys_move_the_edge_that_has_the_focus(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    press(&opened, &["ctrl-1", "tab"], cx);
    assert_focus(&opened, EDGE, cx);
    press(&opened, &["right", "right", "left"], cx);
    assert_eq!(widths(&opened, cx).0, Some(272.));
    for _ in 0..12 {
        press(&opened, &["left"], cx);
    }
    assert_eq!(widths(&opened, cx).0, Some(200.), "a key never hides it");
    let name = says(&opened, EDGE, cx);
    assert_eq!(name.as_deref(), Some("Width of the sidebar"));
}

// ------------------------------------------------------------ in a narrow window

#[gpui_kit::test]
fn a_split_hides_the_sidebar_below_1400_and_it_comes_back(cx: &mut TestAppContext) {
    let opened = split().open(cx);
    assert_eq!(widths(&opened, cx).0, Some(256.));
    opened.resize(cx, 1399., 800.);
    assert_eq!(widths(&opened, cx).0, None);
    assert!(layout(&opened, cx).sidebar.shown, "nobody asked for that");
    opened.resize(cx, 1400., 800.);
    assert_eq!(widths(&opened, cx).0, Some(256.));

    opened.resize(cx, 1024., 680.);
    assert_eq!(widths(&opened, cx).0, None);
    press(&opened, &["ctrl-w"], cx);
    press(&opened, &["ctrl-w"], cx);
    assert_eq!(widths(&opened, cx).0, Some(256.), "without the split");
}

#[gpui_kit::test]
fn a_focus_in_the_sidebar_is_not_lost_when_that_has_to_go(cx: &mut TestAppContext) {
    for at in ["sources", EDGE] {
        let opened = split().open(cx);
        press(&opened, &["ctrl-1"], cx);
        if at == EDGE {
            press(&opened, &["tab"], cx);
        }
        assert_focus(&opened, at, cx);
        opened.resize(cx, 1240., 680.);
        press(&opened, &["ctrl-end", "z"], cx);
        let typed = opened
            .desk
            .read_with(cx, |desk, _| desk.workspace().tabs()[0].text.to_string());
        assert_eq!(typed, "SELECT 1z");
    }
}

#[gpui_kit::test]
fn called_back_the_sidebar_lies_over_the_left_side(cx: &mut TestAppContext) {
    let opened = split().open(cx);
    opened.resize(cx, 1240., 680.);
    let called = |opened: &Opened, cx: &mut TestAppContext| {
        press(opened, &["ctrl-1"], cx);
        assert_eq!(widths(opened, cx), (Some(256.), 0.));
        assert_on(opened, FIRST, cx);
    };
    let gone = |opened: &Opened, why: &str, cx: &mut TestAppContext| {
        assert_eq!(widths(opened, cx), (None, 0.), "{why}");
        assert!(
            layout(opened, cx).sidebar.shown,
            "beside it is wanted still"
        );
        opened.look(cx, |window, cx| {
            assert!(window.has_focused_input(cx), "{why}: back in the text");
        });
    };
    called(&opened, cx);
    press(&opened, &["ctrl-1"], cx);
    gone(&opened, "the same key", cx);
    called(&opened, cx);
    press(&opened, &["escape"], cx);
    gone(&opened, "Esc", cx);
    called(&opened, cx);
    press(&opened, &["enter"], cx);
    gone(&opened, "a source was opened", cx);
    called(&opened, cx);
    opened.look(cx, |window, cx| {
        let text = window
            .within("side-left")
            .find("editor")
            .bounds()
            .top_right()
            + point(px(-40.), px(40.));
        window.drag(text, text, cx);
    });
    gone(&opened, "a press into the text", cx);

    // Called back once, it does not stand in the way the next time.
    called(&opened, cx);
    opened.resize(cx, 1440., 800.);
    assert_eq!(widths(&opened, cx), (Some(256.), 256.));
    opened.resize(cx, 1240., 800.);
    assert_eq!(widths(&opened, cx).0, None);
}

#[gpui_kit::test]
fn a_sidebar_that_the_person_has_hidden_stays_away_when_there_is_room(cx: &mut TestAppContext) {
    let opened = split()
        .layout(|layout| layout.sidebar.shown = false)
        .open(cx);
    assert_eq!(widths(&opened, cx).0, None);
    opened.resize(cx, 2000., 900.);
    assert_eq!(widths(&opened, cx).0, None);
}

// ------------------------------------------------------------ the window

/// On the one display that a test has.
fn place([x, y, width, height]: [i32; 4], cx: &mut TestAppContext) -> WindowPlace {
    let display = cx.update(|cx| cx.primary_display().unwrap().uuid().unwrap());
    WindowPlace {
        display: Some(display.to_string()),
        x: Within::new(x),
        y: Within::new(y),
        width: Within::new(width),
        height: Within::new(height),
        fills: Fills::Nothing,
    }
}

/// Position and size of the window on the screen.
fn on_screen(opened: &Opened, cx: &mut TestAppContext) -> [f32; 4] {
    opened.look(cx, |window, _| {
        let bounds = window.bounds();
        [
            bounds.left(),
            bounds.top(),
            bounds.size.width,
            bounds.size.height,
        ]
        .map(f32::from)
    })
}

#[gpui_kit::test]
fn a_position_outside_of_every_screen_still_gives_a_window_that_can_be_seen(
    cx: &mut TestAppContext,
) {
    // The display of the tests is 1920 wide and 1080 high.
    let far = place([-7000, 5000, 1500, 800], cx);
    let opened = three().layout(|layout| layout.window = Some(far)).open(cx);
    let [x, y, width, height] = on_screen(&opened, cx);
    assert!(x >= 0. && y >= 0. && x + width <= 1920. && y + height <= 1080.);
    assert_eq!((width, height), (1500., 800.));
}

#[gpui_kit::test]
fn the_size_of_the_window_is_kept_once_it_is_still(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, MOVED);
    assert_eq!(layout(&opened, cx).window, None, "nobody has moved it");

    opened.resize(cx, 1300., 700.);
    opened.resize(cx, 1500., 820.);
    assert_eq!(layout(&opened, cx).window, None, "it is still being moved");
    opened.pass(cx, MOVED);
    let kept = layout(&opened, cx).window.unwrap();
    assert_eq!((kept.width.get(), kept.height.get()), (1500, 820));
    assert_eq!(kept.fills, Fills::Nothing);
}

#[gpui_kit::test]
fn a_window_that_is_closed_at_once_has_kept_its_size(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.resize(cx, 1510., 830.);
    opened.close_window(cx);
    let kept = layout(&opened, cx).window.unwrap();
    assert_eq!((kept.width.get(), kept.height.get()), (1510, 830));
}

#[gpui_kit::test]
fn a_window_over_the_whole_screen_keeps_the_size_to_go_back_to(cx: &mut TestAppContext) {
    let before = place([100, 60, 1300, 700], cx);
    let given = three().layout(|layout| layout.window = Some(before.clone()));
    let opened = given.open(cx);
    assert_eq!(on_screen(&opened, cx), [100., 60., 1300., 700.]);
    opened.look(cx, |window, _| window.toggle_fullscreen());
    opened.pass(cx, MOVED);
    let kept = layout(&opened, cx).window.unwrap();
    assert_eq!(kept.fills, Fills::WholeScreen);
    assert_eq!((kept.width, kept.height), (before.width, before.height));
    assert_eq!((kept.x, kept.y), (before.x, before.y));

    let opened = three()
        .layout(|layout| layout.window = Some(kept.clone()))
        .open(cx);
    assert!(opened.look(cx, |window, _| window.is_fullscreen()));
}

#[gpui_kit::test]
fn panels_come_back_as_they_were_left(cx: &mut TestAppContext) {
    let given = three().layout(|layout| {
        layout.sidebar = Panel {
            shown: true,
            width: Within::new(333),
        };
    });
    assert_eq!(widths(&given.open(cx), cx), (Some(333.), 333.));
}

// ------------------------------------------------------------ our own storage

#[gpui_kit::test]
fn the_line_about_the_disk_comes_when_nothing_is_saved_and_goes_when_it_is(
    cx: &mut TestAppContext,
) {
    let opened = three().open(cx);
    opened.pass(cx, MOVED);
    assert!(!there(&opened, "storage", cx));
    assert!(!there(&opened, "storage-announced", cx));

    opened.store.fill_disk(true);
    press(&opened, &["ctrl-end", "x"], cx);
    opened.pass(cx, MOVED);
    let full = says(&opened, "storage-says", cx).unwrap();
    assert!(full.starts_with(text::NOT_SAVED), "{full}");
    assert!(full.contains("The disk is full."), "{full}");
    opened.look(cx, |window, cx| {
        let (line, sidebar) = (
            window.find("storage").bounds(),
            window.find("sidebar").bounds(),
        );
        assert_eq!(line.bottom(), sidebar.top(), "over the sidebar too");
        assert!(window.has_focused_input(cx), "the text keeps the focus");
    });

    opened.store.fill_disk(false);
    opened.pass(cx, Duration::from_secs(5));
    assert!(!there(&opened, "storage", cx));
    let over = says(&opened, "storage-announced", cx);
    assert_eq!(over.as_deref(), Some(text::SAVED_AGAIN));
    let kept = opened.store.saved().unwrap();
    assert_eq!(kept.tabs[0].text.to_string(), "SELECT 1x");
}

#[gpui_kit::test]
fn trying_again_says_what_came_of_it_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let given = three();
    given.store.fill_disk(true);
    let opened = given.open(cx);
    opened.pass(cx, MOVED);
    click(&opened, "storage-again", cx);
    opened.settle(cx);
    let still = says(&opened, "storage-says", cx).unwrap();
    assert!(still.starts_with(text::STILL_NOT_SAVED), "{still}");

    opened.store.fill_disk(false);
    press(&opened, &["ctrl-1"], cx);
    for _ in 0..3 {
        if !opened.look(cx, |window, _| has_focus(window, "storage-again")) {
            press(&opened, &["shift-tab"], cx);
        }
    }
    assert_focus(&opened, "storage-again", cx);
    press(&opened, &["enter"], cx);
    opened.settle(cx);
    assert!(!there(&opened, "storage", cx));
    let before = text_of(&opened, 0, cx);
    press(&opened, &["enter", "space"], cx);
    assert_eq!(
        text_of(&opened, 0, cx),
        before,
        "the button was pressed twice"
    );
    press(&opened, &["down"], cx);
    assert!(opened.look(cx, |window, cx| window.has_focused_input(cx)));
}
