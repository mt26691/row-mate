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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        support::{Given, Opened},
        tabs::Tabs,
    };
    use gpui_kit::{
        AppContext, ElementInputHandler, Entity, Focusable, TestAppContext,
        test::{TestInput, TestWindowExt},
    };

    struct Opening {
        window: Opened,
        tree: Entity<Tree>,
    }

    impl Opening {
        fn new(cx: &mut TestAppContext) -> Self {
            let (tell, told) = std::sync::mpsc::channel();
            let given = Given::new().source("orders-dev");
            let window = given.open_with(cx, move |desk, window, cx| {
                let tabs = cx.new(|cx| Tabs::new(desk.clone(), window, cx));
                let tree = cx.new(|cx| Tree::new(desk, tabs, window, cx));
                let focus = tree.read(cx).focus.clone();
                window.focus(&focus, cx);
                tell.send(tree.clone()).unwrap();
                tree
            });
            let tree = told.recv().unwrap();
            Self { window, tree }
        }

        /// As the system does it, which writes to whatever has the focus.
        fn write(
            &self,
            cx: &mut TestAppContext,
            write: impl FnOnce(TestInput, &mut gpui_kit::App),
        ) {
            self.window.look(cx, |window, cx| {
                let tree = self.tree.clone();
                if tree.read(cx).focus.is_focused(window) {
                    let handler = ElementInputHandler::new(Bounds::default(), tree);
                    write(TestInput::new(handler, window), cx);
                } else {
                    let field = tree.read(cx).filter.as_ref().unwrap().field.clone();
                    assert!(field.focus_handle(cx).is_focused(window));
                    let handler = ElementInputHandler::new(Bounds::default(), field);
                    write(TestInput::new(handler, window), cx);
                }
            });
        }

        fn compose(&self, text: &str, cx: &mut TestAppContext) {
            let end = text.encode_utf16().count();
            self.write(cx, |mut input, cx| {
                input.compose_text(None, text, Some(end..end), cx);
            });
        }

        fn commit(&self, text: &str, cx: &mut TestAppContext) {
            self.write(cx, |mut input, cx| input.commit_text(text, cx));
        }

        /// What stands in the field, if there is one, and whether the tree has the focus.
        fn now(&self, cx: &mut TestAppContext) -> (Option<String>, bool) {
            self.window.look(cx, |window, cx| {
                let tree = self.tree.read(cx);
                let field = tree.filter.as_ref().map(|filter| filter.field.read(cx));
                let text = field.map(|field| field.value().to_string());
                (text, tree.focus.is_focused(window))
            })
        }
    }

    #[gpui_kit::test]
    fn a_word_is_put_together_from_its_first_letter_on(cx: &mut TestAppContext) {
        let tree = Opening::new(cx);
        for text in ["d", "đ", "đơ", "đơn"] {
            tree.compose(text, cx);
            assert_eq!(tree.now(cx), (Some(text.to_owned()), true));
        }
        tree.commit("đơn", cx);
        assert_eq!(tree.now(cx), (Some("đơn".to_owned()), false));
        // The next word goes straight into the field.
        tree.commit(" ", cx);
        for text in ["h", "ha", "hà", "hàng"] {
            tree.compose(text, cx);
        }
        tree.commit("hàng", cx);
        assert_eq!(tree.now(cx), (Some("đơn hàng".to_owned()), false));
    }

    #[gpui_kit::test]
    fn a_word_that_was_given_up_leaves_an_empty_field(cx: &mut TestAppContext) {
        let tree = Opening::new(cx);
        tree.compose("n", cx);
        tree.compose("", cx);
        assert_eq!(tree.now(cx), (Some(String::new()), false));
    }

    #[gpui_kit::test]
    fn a_space_opens_no_field(cx: &mut TestAppContext) {
        let tree = Opening::new(cx);
        tree.commit(" ", cx);
        assert_eq!(tree.now(cx), (None, true));
    }
}
