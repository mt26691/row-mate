//! What has room beside what, and what goes when the window is narrow.
//!
//! Only the width decides here. What the person wants stands in the layout and stays there, so that everything comes back
//! once there is room again.

use gpui_kit::{Window, component::window_paddings, px};
use tandem_core::{Layout, Panel, Side, Within};

/// What a side of a split window needs at least.
const SIDE: f32 = 570.;
/// What both sides together have at least before a panel takes room from them. From 1400 px on, that leaves room for a
/// sidebar of the usual width.
const BOTH: f32 = 1144.;

/// Dragged to less than this, the sidebar goes.
const GONE: f32 = 100.;
/// The narrowest and the widest that the layout can hold.
const SIDEBAR: (f32, f32) = (200., 400.);

/// How the width of the window is shared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Of everything between the left and the right edge.
    pub width: f32,
    /// What the sidebar gets. `None` if it does not stand beside the tabs.
    pub sidebar: Option<f32>,
    /// What the left side of a split window gets. The rest is for the right one.
    pub left: Option<f32>,
}

impl Fit {
    pub fn of(width: f32, layout: &Layout) -> Self {
        let split = is_split(layout);
        let wanted = wide(layout.sidebar);
        let fits = wanted <= widest(width, split);
        let sidebar = (layout.sidebar.shown && fits).then_some(wanted);
        let room = width - sidebar.unwrap_or(0.);
        let share = layout.divider.get() as f32 / 1000.;
        Self {
            width,
            sidebar,
            left: split.then(|| held(room * share, room).round()),
        }
    }

    pub fn now(window: &Window, layout: &Layout) -> Self {
        // On Linux the shadow of the window belongs to it, and so does a line around it.
        let around = window_paddings(window);
        let edges = [around.left, around.right].into_iter();
        let edges: f32 = edges
            .filter(|edge| *edge > px(0.))
            .map(|edge| f32::from(edge) + 1.)
            .sum();
        Self::of(f32::from(window.viewport_size().width) - edges, layout)
    }

    /// What is left for the tabs, on both sides together.
    pub fn room(&self) -> f32 {
        self.width - self.sidebar.unwrap_or(0.)
    }

    /// What this side gets.
    pub fn side(&self, side: Side) -> f32 {
        match (self.left, side) {
            (None, _) => self.room(),
            (Some(left), Side::Left) => left,
            (Some(left), Side::Right) => self.room() - left,
        }
    }

    /// The share of the left side if the divider goes here, as far as both sides allow it. `None` if there is nothing to
    /// choose, because there is not enough for both.
    pub fn divider_at(&self, left: f32) -> Option<Within<200, 800>> {
        let room = self.room();
        let share = held(left, room) / room * 1000.;
        (room > 2. * SIDE).then(|| Within::new(share.round() as i32))
    }

    /// How narrow and how wide the left side can be.
    pub fn divider_within(&self) -> (f32, f32) {
        let room = self.room();
        (held(0., room), held(room, room))
    }

    /// The sidebar if its edge goes here.
    pub fn sidebar_at(
        &self,
        edge: f32,
        now: Panel<200, 400>,
        split: bool,
    ) -> Option<Panel<200, 400>> {
        if edge < GONE {
            return None;
        }
        let (least, most) = SIDEBAR;
        // In a narrow window it lies over the left side, and there any width will do.
        let room = widest(self.width, split);
        let most = if room < least { most } else { most.min(room) };
        let width = Within::new(edge.clamp(least, most).round() as i32);
        Some(Panel { width, ..now })
    }
}

pub fn is_split(layout: &Layout) -> bool {
    layout.on_top(Side::Right).is_some()
}

pub fn wide(panel: Panel<200, 400>) -> f32 {
    panel.width.get() as f32
}

/// How wide the sidebar can be without taking from both sides what they need.
fn widest(width: f32, split: bool) -> f32 {
    match split {
        true => width - BOTH,
        false => f32::INFINITY,
    }
}

/// No side gets less than it needs. If there is not enough for both, each gets half.
fn held(left: f32, room: f32) -> f32 {
    match room < 2. * SIDE {
        true => room / 2.,
        false => left.clamp(SIDE, room - SIDE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tandem_core::TabId;

    fn layout(sidebar: i32, divider: i32, split: bool) -> Layout {
        Layout {
            sidebar: Panel::shown(sidebar),
            divider: Within::new(divider),
            left: Some(TabId::new(1)),
            right: split.then_some(TabId::new(2)),
            ..Layout::default()
        }
    }

    /// The sidebar, the left and the right side.
    fn shares(width: f32, layout: &Layout) -> (f32, f32, f32) {
        let fit = Fit::of(width, layout);
        let all = (
            fit.sidebar.unwrap_or(0.),
            fit.side(Side::Left),
            fit.side(Side::Right),
        );
        assert_eq!(all.0 + all.1 + all.2, width, "nothing is left over");
        all
    }

    #[test]
    fn a_split_takes_the_room_that_the_design_says() {
        let split = layout(256, 500, true);
        assert_eq!(shares(1440., &split), (256., 592., 592.));
        assert_eq!(shares(1400., &split), (256., 572., 572.));
        assert_eq!(shares(1399., &split).0, 0., "the sidebar goes first");
        assert_eq!(shares(1240., &split), (0., 620., 620.));
        assert_eq!(shares(1024., &split), (0., 512., 512.));
    }

    #[test]
    fn without_a_split_only_the_person_hides_the_sidebar() {
        let mut one = layout(256, 500, false);
        for width in [1440., 1240., 1024.] {
            let fit = Fit::of(width, &one);
            assert_eq!((fit.sidebar, fit.left), (Some(256.), None));
            assert_eq!(fit.side(Side::Left), width - 256.);
        }
        one.sidebar.shown = false;
        assert_eq!(Fit::of(1440., &one).sidebar, None);
    }

    #[test]
    fn a_sidebar_of_another_width_goes_when_both_sides_need_its_room() {
        assert_eq!(shares(1344., &layout(200, 500, true)).0, 200.);
        assert_eq!(shares(1343., &layout(200, 500, true)).0, 0.);
        assert_eq!(shares(1440., &layout(400, 500, true)).0, 0.);
    }

    #[test]
    fn no_side_gets_less_than_it_needs() {
        assert_eq!(shares(1440., &layout(256, 200, true)).1, 570.);
        assert_eq!(shares(1440., &layout(256, 800, true)).2, 570.);
        // Its share is kept, and counts again on a large screen.
        assert_eq!(shares(2256., &layout(256, 300, true)).1, 600.);
        assert_eq!(shares(1024., &layout(256, 800, true)).1, 512.);
    }

    #[test]
    fn the_divider_goes_where_the_mouse_is_as_far_as_it_can() {
        let now = layout(256, 500, true);
        let fit = Fit::of(2000., &now);
        for (x, left) in [(700., 700.), (0., 570.), (5000., 2000. - 256. - 570.)] {
            let moved = Layout {
                divider: fit.divider_at(x).unwrap(),
                ..now.clone()
            };
            let there = Fit::of(2000., &moved).side(Side::Left);
            assert!((there - left).abs() <= 1., "{x}: {there}");
        }
        let narrow = Fit::of(1024., &now);
        assert_eq!(narrow.divider_at(600.), None, "the share is kept");
    }

    #[test]
    fn the_sidebar_goes_where_the_mouse_is_and_away_when_it_is_pushed_out() {
        let width = |edge, window, split| {
            let now = layout(256, 500, split);
            let moved = Fit::of(window, &now).sidebar_at(edge, now.sidebar, split);
            moved.map(|panel| panel.width.get())
        };
        assert_eq!(width(300., 1440., false), Some(300));
        assert_eq!(width(150., 1440., false), Some(200));
        assert_eq!(width(900., 1440., false), Some(400));
        assert_eq!(width(99., 1440., false), None);
        // Wider than this, it would hide itself.
        assert_eq!(width(900., 1440., true), Some(296));
        assert_eq!(width(900., 1240., true), Some(400), "over the left side");
    }
}
