//! The edge between two parts of the window, which the mouse and the arrow keys move.

use crate::theme::tokens::{Color, Palette};
use gpui_kit::{
    AnyElement, AppContext, Axis, Context, Div, Empty, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, Stateful, StatefulInteractiveElement,
    Styled, TestSupportExt, Window,
    accesskit::Orientation,
    base::{HandleEdge, ObservedElement, ResizeHandle, ResizeHandleState, resize_handle},
    div,
    prelude::FluentBuilder,
    px,
};
use std::rc::Rc;

/// How far one press of an arrow key goes.
const STEP: f32 = 16.;

/// What an edge says to a screen reader, in pixels.
pub struct Says {
    pub name: &'static str,
    pub now: f32,
    pub least: f32,
    pub most: f32,
}

/// What the mouse takes along. A type of its own for each edge, because `on_drag_move` goes by that.
pub trait Moves: Copy + 'static {
    const ID: &'static str;
}

/// Nothing is drawn at the mouse, because the edge itself moves.
pub struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// A line of one pixel, for the place where the parts meet. The mouse takes it also a little to the right of it, and not
/// to the left, where scrollbars are. `line` is `None` if nothing is to be seen until the mouse is there, and without
/// `focus` only the mouse can take it. `more` is for what a press does.
pub fn edge<T: Moves>(
    moves: T,
    says: &Says,
    line: Option<Color>,
    focus: Option<&FocusHandle>,
    window: &Window,
    palette: &Palette,
    more: impl FnOnce(ResizeHandle<T, Nothing>) -> ResizeHandle<T, Nothing>,
) -> ObservedElement<Stateful<Div>> {
    let focused = focus.is_some_and(|focus| focus.is_focused(window));
    let strong = palette.human;
    let handle = resize_handle("mouse", Axis::Horizontal)
        .inside(HandleEdge::Leading)
        .on_drag(moves, |_, _, _, cx| cx.new(|_| Nothing))
        .with_appearance(Rc::new(move |handle, _, _| {
            let used = focused || handle.state() != ResizeHandleState::Idle;
            Some(drawn(line, used.then_some(strong)))
        }));
    div()
        .id(T::ID)
        .role(Role::Splitter)
        .aria_label(says.name)
        .aria_orientation(Orientation::Vertical)
        .aria_numeric_value(says.now.round().into())
        .aria_min_numeric_value(says.least.round().into())
        .aria_max_numeric_value(says.most.round().into())
        .test_support()
        .when_some(focus, |edge, focus| edge.track_focus(focus))
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(1.))
        .child(more(handle))
}

fn drawn(line: Option<Color>, used: Option<Color>) -> AnyElement {
    let whole = || div().absolute().top_0().bottom_0();
    div()
        .flex_none()
        .w(px(1.))
        .h_full()
        .children(line.map(|line| whole().w(px(1.)).bg(line)))
        .children(used.map(|used| whole().w(px(2.)).bg(used)))
        .into_any_element()
}

/// How far this key moves an edge.
pub fn step(event: &KeyDownEvent) -> Option<f32> {
    match event.keystroke.key.as_str() {
        _ if event.keystroke.modifiers.modified() => None,
        "left" => Some(-STEP),
        "right" => Some(STEP),
        _ => None,
    }
}
