//! The wavy line under the word where the error is.
//!
//! The kit could draw it as a decoration of the text, but not where nothing stands: under the end of a line or a
//! character without a width.

use gpui_kit::{
    App, Bounds, ContentMask, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, UnderlineStyle, Window,
    canvas, component::input::EditorState, div, point, px, size,
};
use tandem_core::TextRange;

const THICK: Pixels = px(1.);
/// GPUI draws a wave three times as high as its line is thick.
const WAVE: Pixels = px(3.);
/// Under a character without a width too, something has to be seen.
const LEAST: Pixels = px(8.);
/// This much of the text beside a word is shown too, when the editor is scrolled to it.
const BESIDE: Pixels = px(40.);

/// Lies over the editor and takes no clicks. For where it has to stand, see [`super::bracket::bracket`]. With `reveal`
/// the editor scrolls to the side until the word can be seen.
pub(super) fn mark(
    state: Entity<EditorState>,
    word: TextRange,
    says: SharedString,
    color: Hsla,
    reveal: bool,
) -> impl IntoElement {
    div()
        .id("editor-error")
        .role(Role::Label)
        .aria_label(says)
        .test_support()
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |_, window, cx| {
                    let wave = wave(&state, word, cx);
                    if let (true, Some((wave, room))) = (reveal, wave) {
                        scroll_to(&state, wave, room, window, cx);
                    }
                    wave
                },
                move |_, wave, window, _| {
                    let Some((wave, bounds)) = wave else {
                        return;
                    };
                    let style = UnderlineStyle {
                        thickness: THICK,
                        color: Some(color),
                        wavy: true,
                    };
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        window.paint_underline(wave.origin, wave.size.width, &style);
                    });
                },
            )
            .size_full(),
        )
}

/// Where the wave is, and the part of the editor that it must not leave. `None` if its line is scrolled away.
pub(super) fn wave(
    state: &Entity<EditorState>,
    word: TextRange,
    cx: &App,
) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
    let state = state.read(cx);
    let word = state.range_to_bounds(&word.into())?;
    let mut text = state.input_bounds();
    // The line numbers stand before it, and a long line goes on under them.
    let before = state.text_origin_offset()?;
    text.origin.x += before;
    text.size.width -= before;
    let wave = Bounds::new(
        point(word.left(), word.bottom() - WAVE - THICK),
        size(word.size.width.max(LEAST), WAVE),
    );
    Some((wave, text))
}

/// The kit does this for a cursor, but not if its line was not on the screen before, and of a word at the side it shows
/// one letter.
fn scroll_to(
    state: &Entity<EditorState>,
    word: Bounds<Pixels>,
    room: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let to_the_left = room.left() - word.left();
    let to_the_right = word.right() + BESIDE - room.right();
    let by = if to_the_left > px(0.) {
        to_the_left + BESIDE
    } else if to_the_right > px(0.) {
        // Of a word that is wider than the editor, its beginning counts.
        -to_the_right.min(-to_the_left)
    } else {
        return;
    };
    let state = state.clone();
    window.defer(cx, move |_, cx| {
        state.update(cx, |state, cx| {
            let offset = state.scroll_offset() + point(by, px(0.));
            state.set_scroll_offset(offset, cx);
        });
    });
}
