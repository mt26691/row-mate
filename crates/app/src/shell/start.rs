//! What the window shows while there is no source.

use crate::{
    strings::start as text,
    theme::tokens::{self, Palette},
};
use gpui_kit::{
    FontWeight, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, TestSupportExt, div, px, relative,
};

pub fn start(palette: &Palette) -> impl IntoElement {
    div()
        .id("start")
        .test_support()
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
                        .aria_label(text::NO_SOURCE)
                        .test_support()
                        .text_size(tokens::size::DISPLAY)
                        .line_height(relative(1.3))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text::NO_SOURCE),
                )
                .child(
                    div()
                        .id("start-note")
                        .role(Role::Label)
                        .aria_label(text::CANNOT_ADD_YET)
                        .test_support()
                        .text_color(palette.text_2)
                        .child(text::CANNOT_ADD_YET),
                ),
        )
}
