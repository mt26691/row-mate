//! How a field stands in the form of a source and in the question for its password.

use super::field::Problem;
use crate::{
    parts::{Said, Tone, note, said},
    theme::tokens::{self, Palette},
};
use gpui_kit::{
    App, Axis, ClipboardItem, Div, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement,
    ParentElement, Role, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    base::{Radio, RadioGroup},
    component::{
        ActiveTheme, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder,
    px, relative,
};

/// The height of a field.
pub(super) const FIELD: f32 = 26.;

/// The label on the left, and everything about the field on its right.
pub(super) fn row(label: &'static str, palette: &Palette, field: Div) -> Div {
    h_flex()
        .items_start()
        .gap(px(10.))
        .text_size(tokens::size::BODY)
        .child(
            div()
                .flex_none()
                .w(px(96.))
                .line_height(px(FIELD))
                .text_color(palette.text_2)
                .child(label),
        )
        .child(field)
}

pub(super) fn column() -> Div {
    v_flex().flex_1().min_w_0().gap(px(5.))
}

/// A field that leaves room for something on its right.
pub(super) fn beside(input: Input) -> Div {
    h_flex()
        .gap(px(8.))
        .child(div().flex_1().min_w_0().child(input))
}

/// What is wrong, with the words of the server below ours.
pub(super) fn wrong(
    id: impl Into<ElementId>,
    problem: &Problem,
    palette: &Palette,
    cx: &App,
) -> Said {
    let mono = cx.theme().mono_font_family.clone();
    note(id, Tone::Error, &problem.words, palette).children(problem.said.clone().map(
        |said_there| {
            // On its own, so that it can be told from our words, also by ear.
            said("form-server", Role::Label, said_there.clone())
                .mt(px(6.))
                .font_family(mono)
                .text_size(tokens::size::META)
                .text_color(palette.text_3)
                .child(said_there)
        },
    ))
}

/// A few choices side by side, of which one is on.
pub(super) struct Choices<T: 'static> {
    /// Of the place around them. Each choice has it with its number, from 0.
    pub id: &'static str,
    /// What a screen reader calls all of them.
    pub name: String,
    pub all: &'static [(T, &'static str)],
    pub on: Option<T>,
    /// Whether it can be changed.
    pub open: bool,
    pub wrong: bool,
}

impl<T: Copy + PartialEq> Choices<T> {
    /// `around` is the focus of the place, and not of one choice.
    pub fn draw(
        self,
        around: &FocusHandle,
        choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
        palette: &'static Palette,
        window: &Window,
        cx: &App,
    ) -> Div {
        let (open, count) = (self.open, self.all.len());
        let choices = self.all.iter().enumerate().map(|(at, (one, word))| {
            let (on, one) = (self.on == Some(*one), *one);
            Radio::new((self.id, at))
                .checked(on)
                .disabled(!open)
                .accessibility_label(*word)
                .set_position(at + 1, count)
                .h_full()
                .px(px(8.))
                .flex()
                .items_center()
                .border_2()
                .border_color(gpui_kit::transparent_black())
                // While none is chosen yet, the line around all of them does not say which one the keyboard is at.
                .when(!on, |choice| {
                    choice.focus_visible(|style| style.border_color(palette.human))
                })
                .map(|choice| match (on, open) {
                    (true, true) => choice.bg(palette.human).text_color(palette.on_human),
                    (true, false) => choice.bg(palette.human_tint),
                    (false, true) => choice
                        .bg(palette.raised)
                        .hover(|style| style.bg(palette.hover)),
                    (false, false) => choice.bg(palette.canvas).text_color(palette.text_3),
                })
                .when(on, |choice| choice.font_weight(FontWeight::SEMIBOLD))
                .child(*word)
                // The kit tells only of changes. Whoever presses the one that we proposed has chosen it too.
                .when(on && open, |choice| {
                    let choose = choose.clone();
                    choice.on_click(move |_, window, cx| choose(one, window, cx))
                })
                .on_change({
                    let choose = choose.clone();
                    move |_, _, window, cx| choose(one, window, cx)
                })
        });
        let focused = window.last_input_was_keyboard() && around.contains_focused(window, cx);
        // The lines between the choices are the ground that shows through.
        let group = RadioGroup::new(ElementId::Name(format!("{}s", self.id).into()))
            .axis(Axis::Horizontal)
            .aria_label(self.name)
            .flex()
            .h(px(FIELD))
            .gap(px(1.))
            .border_1()
            .border_color(match open {
                _ if focused => palette.human,
                _ if self.wrong => palette.error,
                true => palette.line_strong,
                false => palette.line,
            })
            .rounded(tokens::radius::CONTROL)
            .overflow_hidden()
            .bg(palette.line)
            .line_height(relative(1.5))
            .children(choices);
        h_flex().child(
            div()
                .id(self.id)
                .test_support()
                .track_focus(around)
                .relative()
                .child(group)
                .when(focused, |place| place.child(ring(palette))),
        )
    }
}

/// Around a control, as the kit draws it around its own.
fn ring(palette: &Palette) -> Div {
    div()
        .absolute()
        .inset(px(-2.))
        .border_2()
        .rounded(tokens::radius::CONTROL + px(2.))
        .border_color(Hsla::from(palette.human).opacity(0.5))
}

/// Passwords are often copied together with the end of their line, which would become a space. `true` if the paste is
/// dealt with.
pub(super) fn paste_password(
    field: &gpui_kit::Entity<InputState>,
    pasted: &ClipboardItem,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(pasted) = pasted.text() else {
        return false;
    };
    let password = pasted.trim_end_matches(['\n', '\r']).to_owned();
    if password.len() == pasted.len() {
        return false;
    }
    field.update(cx, |field, cx| field.replace(password, window, cx));
    true
}
