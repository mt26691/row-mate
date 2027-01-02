//! The ring that turns while something works. It stands in the place of an icon.

use crate::theme::{self, tokens::Palette};
use gpui_kit::{
    App, Context, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Task,
    TimedTransformation, Transformation, Window, div, percentage, px, svg,
};
use std::time::Duration;

const TURN: Duration = Duration::from_secs(1);
/// Nobody sees more in something so small, and a statement can work for hours.
const FRAMES_A_SECOND: f32 = 30.;

/// With reduced motion it moves in steps of an eighth, and slowly. It cannot stand still: it is the only sign that
/// something works.
const STEP: Duration = Duration::from_millis(500);
const STEPS: u8 = 8;

/// The upper quarter of the ring. An icon has only one colour, so the rest of it is an element of its own.
const ARC: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="black" stroke-width="1.5"><path d="M2.288 2.288a5.25 5.25 0 0 1 7.424 0"/></svg>"#;

/// 14 px wide and high, as an icon beside text.
#[derive(IntoElement)]
pub struct Ring(ElementId);

/// `id` has to be another one for each ring in one place.
pub fn ring(id: impl Into<ElementId>) -> Ring {
    Ring(id.into())
}

/// Counts the steps, and draws the view that has the ring.
struct Steps {
    step: u8,
    _next: Task<()>,
}

impl Steps {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            step: 0,
            _next: cx.spawn(async move |steps, cx| {
                loop {
                    cx.background_executor().timer(STEP).await;
                    let next = steps.update(cx, |steps, cx| {
                        steps.step = (steps.step + 1) % STEPS;
                        cx.notify();
                    });
                    // The ring is gone.
                    if next.is_err() {
                        return;
                    }
                }
            }),
        }
    }
}

impl RenderOnce for Ring {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette: &Palette = theme::palette(cx);
        let arc = svg().data(ARC).size(px(12.)).text_color(palette.text);
        // The window turns it by itself, without drawing the view again.
        let arc = match cx.reduce_motion() {
            false => arc.with_timed_transformation(
                TimedTransformation::rotation(TURN, Transformation::default())
                    .with_max_fps(FRAMES_A_SECOND),
            ),
            true => {
                let steps = window.use_keyed_state(self.0, cx, |_, cx| Steps::new(cx));
                let turned = f32::from(steps.read(cx).step) / f32::from(STEPS);
                arc.with_transformation(Transformation::rotate(percentage(turned)))
            }
        };
        div()
            .flex_none()
            .relative()
            .m(px(1.))
            .size(px(12.))
            .rounded_full()
            .border(px(1.5))
            .border_color(palette.line_strong)
            .child(arc.absolute().top(px(-1.5)).left(px(-1.5)))
    }
}
