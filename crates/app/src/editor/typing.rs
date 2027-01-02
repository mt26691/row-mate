//! A sign that an input method sends together with the word before it.
//!
//! Vietnamese is typed as a word that is put together until a sign ends it, and some input methods then send both as one
//! text: `Hằng'`. The kit types over the quote that it has closed by itself only if exactly one letter arrives, and
//! would leave `'Hằng''`. So the sign is passed on alone, as from a keyboard without an input method, and brackets
//! close too.

use gpui_kit::{
    App, Bounds, ClipboardItem, ElementInputHandler, Entity, Focusable, InputHandler, IntoElement,
    Pixels, Point, Styled, TextInputConfiguration, UTF16Selection, Window, canvas,
    component::input::EditorState,
};
use std::ops::Range;

/// What the kit closes by itself, or types over.
const SIGNS: [char; 9] = ['\'', '"', '`', '(', ')', '[', ']', '{', '}'];

/// Takes what the system writes in the place of the kit's own handler. It has to stand behind the editor, because the
/// last one in a frame counts.
pub(super) fn typing(state: Entity<EditorState>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            let focus = state.focus_handle(cx);
            if let Some(typing) = Typing::into(state, cx) {
                window.handle_input(&focus, typing, cx);
            }
        },
    )
    .absolute()
    .size_0()
}

pub(super) struct Typing(ElementInputHandler<EditorState>);

impl Typing {
    /// `None` until the editor knows where its text is.
    pub(super) fn into(state: Entity<EditorState>, cx: &App) -> Option<Self> {
        let bounds = state.read(cx).text_bounds()?;
        Some(Self(ElementInputHandler::new(bounds, state)))
    }
}

/// The word, and the sign that ended it.
fn word_and_sign(text: &str) -> Option<(&str, &str)> {
    let (at, last) = text.char_indices().next_back()?;
    (at > 0 && SIGNS.contains(&last)).then(|| text.split_at(at))
}

impl InputHandler for Typing {
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((word, sign)) = word_and_sign(text) else {
            return self.0.replace_text_in_range(range, text, window, cx);
        };
        self.0.replace_text_in_range(range, word, window, cx);
        self.0.replace_text_in_range(None, sign, window, cx);
    }

    fn selected_text_range(
        &mut self,
        ignore_disabled: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<UTF16Selection> {
        self.0.selected_text_range(ignore_disabled, window, cx)
    }

    fn marked_text_range(&mut self, window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.0.marked_text_range(window, cx)
    }

    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<String> {
        self.0.text_for_range(range, adjusted, window, cx)
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0
            .replace_and_mark_text_in_range(range, text, selected, window, cx);
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        self.0.unmark_text(window, cx);
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut App) {
        self.0.paste(item, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        self.0.bounds_for_range(range, window, cx)
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        self.0.selection_bounds_for_range(range, window, cx)
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<usize> {
        self.0.character_index_for_point(point, window, cx)
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut App) {
        self.0.set_selected_text_range(range, window, cx);
    }

    fn element_bounds(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.0.element_bounds(window, cx)
    }

    fn text_length_utf16(&mut self, window: &mut Window, cx: &mut App) -> Option<usize> {
        self.0.text_length_utf16(window, cx)
    }

    fn apple_press_and_hold_enabled(&mut self) -> bool {
        self.0.apple_press_and_hold_enabled()
    }

    fn accepts_text_input(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.0.accepts_text_input(window, cx)
    }

    fn text_input_editable_range(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        self.0.text_input_editable_range(window, cx)
    }

    fn prefers_ime_for_printable_keys(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.0.prefers_ime_for_printable_keys(window, cx)
    }

    fn text_input_configuration(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> TextInputConfiguration {
        self.0.text_input_configuration(window, cx)
    }
}
