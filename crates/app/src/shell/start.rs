//! What the window shows while no tab is open.

use crate::{
    strings::start as text,
    theme::tokens::{self, Palette},
};
use gpui_kit::{
    FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px, relative,
};

/// `sources` is whether there are any.
pub fn start(sources: bool, focus: &FocusHandle, palette: &Palette) -> impl IntoElement + use<> {
    let (title, note) = match sources {
        true => (text::CHOOSE, text::CHOOSE_WHERE),
        false => (text::NO_SOURCE, text::CANNOT_ADD_YET),
    };
    div()
        .id("start")
        .test_support()
        .track_focus(focus)
        .flex_1()
        .flex()
        .justify_center()
        .px(tokens::space::XXL)
        .pt(px(56.))
        .child(
            div()
                .w_full()
                .max_w(px(760.))
                .child(
                    div()
                        .id("start-title")
                        .role(Role::Heading)
                        .aria_label(title)
                        .test_support()
                        .text_size(tokens::size::DISPLAY)
                        .line_height(relative(1.3))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .id("start-note")
                        .role(Role::Label)
                        .aria_label(note)
                        .test_support()
                        .text_color(palette.text_2)
                        .child(note),
                ),
        )
}
