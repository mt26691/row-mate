//! The thin bracket beside the line numbers. It marks the lines that Run sends.

use gpui_kit::{
    App, Bounds, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, canvas,
    component::input::EditorState, div, fill, point, px, size,
};
use std::ops::RangeInclusive;

/// Between the line numbers and the text. The kit leaves this much free, and the bracket stands in it.
pub(super) const ROOM: Pixels = px(26.);
const LEFT: Pixels = px(12.);
const ARM: Pixels = px(6.);
const LINE: Pixels = px(1.);

/// Lies over the editor and takes no clicks. `lines` counts from 0.
///
/// It has to be a later sibling of the editor: the editor decides in its `prepaint` where its lines are, and this asks
/// for them in its own, so both move in the same frame.
pub(super) fn bracket(
    state: Entity<EditorState>,
    lines: RangeInclusive<usize>,
    says: SharedString,
    color: Hsla,
) -> impl IntoElement {
    div()
        .id("editor-bracket")
        .role(Role::Label)
        .aria_label(says)
        .test_support()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |_, _, cx| strokes(&state, &lines, cx),
                move |_, strokes, window, _| {
                    for stroke in strokes {
                        window.paint_quad(fill(stroke, color));
                    }
                },
            )
            .size_full(),
        )
}

/// The upright line, and an arm at each end that is not scrolled away.
fn strokes(
    state: &Entity<EditorState>,
    lines: &RangeInclusive<usize>,
    cx: &App,
) -> Vec<Bounds<Pixels>> {
    let state = state.read(cx);
    let (Some(visible), Some(text)) = (state.visible_row_range(), state.text_origin_offset())
    else {
        return Vec::new();
    };
    let first = (*lines.start()).max(visible.start);
    let last = (*lines.end()).min(visible.end.saturating_sub(1));
    let (Some(top), Some(bottom)) = (state.row_bounds(first), state.row_bounds(last)) else {
        return Vec::new();
    };
    let left = state.input_bounds().left() + text - ROOM + LEFT;
    // In the middle of a line, or a little out of it if there is only one: two arms on the same spot are no bracket.
    let inset = match lines.start() == lines.end() {
        true => top.size.height / 4.,
        false => top.size.height / 2.,
    };
    let starts = first == *lines.start();
    let ends = last == *lines.end();
    let from = top.top() + if starts { inset } else { px(0.) };
    let to = bottom.bottom() - if ends { inset } else { px(0.) };

    let upright = Bounds::new(point(left, from), size(LINE, to - from));
    let arm = |y| Bounds::new(point(left, y), size(ARM, LINE));
    let arms = [starts.then(|| arm(from)), ends.then(|| arm(to - LINE))];
    let inside = state.input_bounds();
    [Some(upright)]
        .into_iter()
        .chain(arms)
        .flatten()
        .map(|stroke| stroke.intersect(&inside))
        .filter(|stroke| stroke.size.height > px(0.))
        .collect()
}
