//! Slow scrolling far down in a long result.
//!
//! The kit keeps the position as an `f32`. At row 150,000 it moves in steps of half a pixel and at row 600,000 in steps
//! of two, and whatever is less than half a step is lost. A finger that moves slowly over a trackpad then moves nothing
//! at all. So far down, this collects what the finger has done until it makes a step.

use gpui_kit::{
    App, Bounds, HitboxBehavior, IntoElement, Pixels, ScrollEvent, ScrollHandle, Styled, canvas,
    point, px,
};
use std::{cell::Cell, rc::Rc};

/// From here on the steps are half a pixel or more.
const FAR: f32 = 4_194_304.;

/// What the finger has moved and the position does not show yet.
#[derive(Clone, Default)]
pub struct Rest(Rc<Cell<Carried>>);

#[derive(Clone, Copy, Default)]
struct Carried {
    /// The position that `pixels` belongs to. Any other one means that something else has scrolled.
    at: f32,
    pixels: f64,
}

/// Takes the slow movements over `handle` and leaves all others to the kit. It has to stand before the table, because
/// of two that ask for an event first, the one painted first gets it.
pub fn slow<F: Fn(&mut App) + 'static>(
    handle: ScrollHandle,
    rest: &Rest,
    moved: F,
) -> impl IntoElement + use<F> {
    let rest = rest.clone();
    canvas(
        |bounds: Bounds<Pixels>, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if !phase.capture()
                    || !event.delta.precise()
                    || !hitbox.should_handle_scroll(window)
                {
                    return;
                }
                let delta = event.delta.pixel_delta(px(0.));
                let offset = handle.offset();
                if f32::from(offset.y).abs() < FAR || delta.x.abs() > delta.y.abs() {
                    return;
                }
                let lowest = -f32::from(handle.max_offset().y);
                let Some(y) = rest.add(offset.y.into(), delta.y.into(), lowest) else {
                    return;
                };
                cx.stop_propagation();
                if y != f32::from(offset.y) {
                    handle.set_offset(point(offset.x, px(y)));
                    moved(cx);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

impl Rest {
    /// The new position. `None` at the two ends, where the kit knows better what to do.
    fn add(&self, at: f32, delta: f32, lowest: f32) -> Option<f32> {
        let carried = self.0.get();
        let pixels = if carried.at == at { carried.pixels } else { 0. };
        let wanted = f64::from(at) + pixels + f64::from(delta);
        if wanted > 0. || wanted < f64::from(lowest) {
            self.0.take();
            return None;
        }
        // Cutting it to an `f32` is the point: this is the nearest position that the kit can keep.
        #[allow(clippy::cast_possible_truncation)]
        let y = wanted as f32;
        self.0.set(Carried {
            at: y,
            pixels: wanted - f64::from(y),
        });
        Some(y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_finger_moves_the_last_rows_as_far_as_it_has_moved() {
        let (mut at, lowest, rest) = (-27_000_000_f32, -28_000_000., Rest::default());
        // Alone, each of them would be lost.
        assert_eq!(at - 0.3, at);
        for _ in 0..1_000 {
            at = rest.add(at, -0.3, lowest).unwrap();
        }
        assert!((at - -27_000_300.).abs() <= 2., "{at}");
    }

    #[test]
    fn what_is_left_belongs_to_one_position() {
        let (at, rest) = (-27_000_000_f32, Rest::default());
        assert_eq!(rest.add(at, -0.9, -28_000_000.), Some(at));
        let elsewhere = -20_000_000_f32;
        assert_eq!(rest.add(elsewhere, -0.3, -28_000_000.), Some(elsewhere));
    }

    #[test]
    fn the_ends_are_left_to_the_kit() {
        let rest = Rest::default();
        assert_eq!(rest.add(-27_999_999., -3., -28_000_000.), None);
        assert_eq!(rest.add(-5_000_000., 5_000_001., -28_000_000.), None);
    }
}
