//! Where the window was, and where it opens the next time.

use super::{FIRST, SMALLEST, TITLE_BAR};
use gpui_kit::{
    App, Bounds, DisplayId, Pixels, PlatformDisplay, Point, Window, WindowBounds, point, px, size,
};
use tandem_core::{Fills, WindowPlace, Within};

/// So much of the title bar has to be on the screen, or nobody can take the window and bring it back.
const TO_GRAB: Pixels = px(200.);

/// GPUI makes a window on X11 this much further to the right than it is told to. Left alone, the window would move a
/// little with every start.
const ASIDE: Pixels = px(2.);

/// A display as the system names it.
#[derive(Clone, Debug)]
struct Screen {
    id: DisplayId,
    name: Option<String>,
    /// Without the bars of the system. In the numbers in which a window says where it is, which on macOS begin at the
    /// corner of its own display.
    room: Bounds<Pixels>,
}

/// The display and the bounds for the next window, which can always be seen.
pub(super) fn open_at(
    place: Option<&WindowPlace>,
    cx: &App,
) -> (Option<DisplayId>, Option<WindowBounds>) {
    let first = cx.primary_display().map(|display| display.id());
    let mut screens: Vec<_> = cx
        .displays()
        .iter()
        .map(|display| Screen {
            id: display.id(),
            name: name(&**display),
            room: display.visible_bounds(),
        })
        .collect();
    // So that the first one is the one that is left if the other is gone.
    screens.sort_by_key(|screen| Some(screen.id) != first);
    match place.and_then(|place| Some((place, fitting(place, &screens)?))) {
        Some((place, (id, mut bounds))) => {
            if on_x11(cx) {
                bounds.origin.x -= ASIDE;
            }
            let bounds = match place.fills {
                Fills::Nothing => WindowBounds::Windowed(bounds),
                _ if on_x11(cx) => WindowBounds::Windowed(bounds),
                Fills::Desktop => WindowBounds::Maximized(bounds),
                Fills::WholeScreen => WindowBounds::Fullscreen(bounds),
            };
            (Some(id), Some(bounds))
        }
        None => (None, Some(WindowBounds::centered(None, FIRST, cx))),
    }
}

/// On X11 GPUI asks for a window as large as the screen before the window manager knows the window, so nobody listens.
/// This asks when the window is there.
pub(super) fn fill(place: Option<&WindowPlace>, window: &Window, cx: &App) {
    match place.map_or(Fills::Nothing, |place| place.fills) {
        Fills::Desktop if on_x11(cx) => window.zoom_window(),
        Fills::WholeScreen if on_x11(cx) => window.toggle_fullscreen(),
        _ => {}
    }
}

fn on_x11(cx: &App) -> bool {
    cx.compositor_name() == "X11"
}

/// `None` if no display is known.
fn fitting(place: &WindowPlace, screens: &[Screen]) -> Option<(DisplayId, Bounds<Pixels>)> {
    let own = screens.iter().find(|screen| screen.name == place.display);
    let screen = own.or(screens.first())?;
    let number = |number: i32| px(number as f32);
    let mut bounds = Bounds {
        origin: point(number(place.x.get()), number(place.y.get())),
        size: size(number(place.width.get()), number(place.height.get())),
    };
    let (room, before) = (screen.room, bounds.size);
    bounds.size.width = bounds.size.width.min(room.size.width.max(SMALLEST.width));
    bounds.size.height = bounds
        .size
        .height
        .min(room.size.height.max(SMALLEST.height));
    let corner = |size: gpui_kit::Size<Pixels>| -> Point<Pixels> { point(size.width, size.height) };
    if own.is_none() {
        // Its numbers are those of another display.
        bounds.origin = room.center() - corner(bounds.size) / 2.;
    }
    if bounds.size != before || !can_be_grabbed(&bounds, &room) {
        let last = room.bottom_right() - corner(bounds.size);
        bounds.origin = bounds.origin.min(&last).max(&room.origin);
    }
    Some((screen.id, bounds))
}

fn can_be_grabbed(window: &Bounds<Pixels>, room: &Bounds<Pixels>) -> bool {
    let seen = window.right().min(room.right()) - window.left().max(room.left());
    seen >= TO_GRAB && window.top() >= room.top() && window.top() + TITLE_BAR <= room.bottom()
}

/// Where the window is when it has just opened, to go back to if it is as large as the screen.
pub(super) fn opened(window: &Window, cx: &App) -> WindowPlace {
    placed(window.window_bounds(), Fills::Nothing, window, cx)
}

/// Where the window is now. `before` has the numbers to go back to, for where the system only says those of a window that
/// fills the screen.
pub(super) fn now(window: &Window, before: &WindowPlace, cx: &App) -> WindowPlace {
    let fills = match window.is_fullscreen() {
        true => Fills::WholeScreen,
        false if window.is_maximized() => Fills::Desktop,
        false => Fills::Nothing,
    };
    match window.window_bounds() {
        back @ WindowBounds::Fullscreen(_) => placed(back, Fills::WholeScreen, window, cx),
        now if fills == Fills::Nothing => placed(now, fills, window, cx),
        _ => WindowPlace {
            fills,
            ..before.clone()
        },
    }
}

fn placed(bounds: WindowBounds, fills: Fills, window: &Window, cx: &App) -> WindowPlace {
    let bounds = bounds.get_bounds();
    let number = |pixels: Pixels| f32::from(pixels).round() as i32;
    WindowPlace {
        display: window
            .display(cx)
            .and_then(|display| name(display.as_ref())),
        x: Within::new(number(bounds.origin.x)),
        y: Within::new(number(bounds.origin.y)),
        width: Within::new(number(bounds.size.width)),
        height: Within::new(number(bounds.size.height)),
        fills,
    }
}

/// X11 knows only one display and gives it the number zero, which is no name.
fn name(display: &dyn PlatformDisplay) -> Option<String> {
    let number = display.uuid().ok()?;
    (!number.is_nil()).then(|| number.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{bounds, point, size};

    const LARGE: (f32, f32, f32, f32) = (0., 25., 2560., 1400.);

    fn screen(id: u64, name: &str, (x, y, width, height): (f32, f32, f32, f32)) -> Screen {
        Screen {
            id: DisplayId::new(id),
            name: Some(name.into()),
            room: bounds(point(px(x), px(y)), size(px(width), px(height))),
        }
    }

    fn place(display: &str, x: i32, y: i32, width: i32, height: i32) -> WindowPlace {
        WindowPlace {
            display: Some(display.into()),
            x: Within::new(x),
            y: Within::new(y),
            width: Within::new(width),
            height: Within::new(height),
            fills: Fills::Nothing,
        }
    }

    #[track_caller]
    fn assert_at(place: &WindowPlace, screens: &[Screen], on: u64, at: (f32, f32, f32, f32)) {
        let (id, found) = fitting(place, screens).unwrap();
        let numbers = (
            found.left(),
            found.top(),
            found.size.width,
            found.size.height,
        );
        assert_eq!(id, DisplayId::new(on));
        assert_eq!(numbers, (px(at.0), px(at.1), px(at.2), px(at.3)));
    }

    #[test]
    fn a_window_that_can_be_seen_opens_where_it_was() {
        let screens = [screen(1, "first", LARGE), screen(2, "second", LARGE)];
        assert_at(
            &place("second", 300, 200, 1500, 900),
            &screens,
            2,
            (300., 200., 1500., 900.),
        );
        // People push windows half out on purpose.
        assert_at(
            &place("first", 2200, 900, 1500, 900),
            &screens,
            1,
            (2200., 900., 1500., 900.),
        );
        assert_at(
            &place("first", -1200, 25, 1500, 900),
            &screens,
            1,
            (-1200., 25., 1500., 900.),
        );
    }

    #[test]
    fn a_window_outside_of_every_screen_comes_back_to_the_nearest_edge() {
        let screens = [screen(1, "first", LARGE)];
        let right = (1060., 525., 1500., 900.);
        assert_at(&place("first", 9000, 9000, 1500, 900), &screens, 1, right);
        assert_at(
            &place("first", -9000, -9000, 1500, 900),
            &screens,
            1,
            (0., 25., 1500., 900.),
        );
        // Under the bar of the system nobody can take it by its title.
        assert_at(
            &place("first", 300, 0, 1500, 900),
            &screens,
            1,
            (300., 25., 1500., 900.),
        );
    }

    #[test]
    fn without_its_display_a_window_opens_in_the_middle_of_the_first_one() {
        let small = screen(7, "other", (0., 25., 1440., 800.));
        // Not at 60, 40: that was the corner of a display which is gone.
        assert_at(
            &place("gone", 60, 40, 1300, 700),
            &[small],
            7,
            (70., 75., 1300., 700.),
        );
        assert_eq!(fitting(&place("gone", 60, 40, 1300, 700), &[]), None);
    }

    #[test]
    fn a_window_that_is_too_large_now_gets_as_small_as_the_screen() {
        let screens = [screen(1, "first", (0., 25., 1440., 800.))];
        assert_at(
            &place("first", 300, 90, 2560, 1400),
            &screens,
            1,
            (0., 25., 1440., 800.),
        );
        // Never smaller than the design, and then the title bar is what has to be seen.
        let tiny = [screen(1, "first", (0., 25., 1024., 600.))];
        assert_at(
            &place("first", 500, 300, 1300, 700),
            &tiny,
            1,
            (0., 25., 1240., 680.),
        );
    }
}
