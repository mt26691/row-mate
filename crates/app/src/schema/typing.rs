//! Letters that are typed in the tree go into the field of the filter.
//!
//! The field takes the focus with the first letter, but not before that letter is whole: a change of the focus ends what
//! an input method puts together, and `đơn` would begin with a `d` that nobody can change any more. So as long as
//! something is being composed the tree keeps the focus, and passes on all that the input method asks.

use super::Tree;
use gpui_kit::{
    Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window,
    component::input::InputState,
};
use std::ops::Range;

impl Tree {
    fn field<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        ask: impl FnOnce(&mut InputState, &mut Window, &mut Context<InputState>) -> R,
    ) -> Option<R> {
        let field = self.filter.as_ref()?.field.clone();
        Some(field.update(cx, |field, cx| ask(field, window, cx)))
    }

    fn type_into_field(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        write: impl FnOnce(&mut InputState, &mut Window, &mut Context<InputState>),
    ) {
        if self.filter.is_none() {
            // A space begins no name.
            if text.trim().is_empty() {
                return;
            }
            self.open_field(window, cx);
        }
        self.field(window, cx, write);
        self.end_typing_here(window, cx);
    }

    /// The field goes on by itself from here.
    fn end_typing_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(filter) = &self.filter
            && !filter.field.read(cx).is_composing()
        {
            filter.field.update(cx, |field, cx| field.focus(window, cx));
        }
    }
}

impl EntityInputHandler for Tree {
    fn accepts_text_input(&self, window: &mut Window, _: &mut Context<Self>) -> bool {
        self.focus.is_focused(window)
    }

    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        self.field(window, cx, |field, window, cx| {
            field.text_for_range(range, adjusted, window, cx)
        })?
    }

    fn selected_text_range(
        &mut self,
        ignore_disabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selected = self.field(window, cx, |field, window, cx| {
            field.selected_text_range(ignore_disabled, window, cx)
        });
        // Without it, some input methods take the place for one that cannot be written in.
        selected.unwrap_or(Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        }))
    }

    fn marked_text_range(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let field = self.filter.as_ref()?.field.clone();
        field.update(cx, |field, cx| field.marked_text_range(window, cx))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field(window, cx, InputState::unmark_text);
        self.end_typing_here(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.type_into_field(text, window, cx, |field, window, cx| {
            field.replace_text_in_range(range, text, window, cx);
        });
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.type_into_field(text, window, cx, |field, window, cx| {
            field.replace_and_mark_text_in_range(range, text, selected, window, cx);
        });
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.field(window, cx, |field, window, cx| {
            field.bounds_for_range(range, bounds, window, cx)
        })?
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
