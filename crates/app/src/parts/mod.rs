//! Small pieces that several screens share, in the sizes of `design/DESIGN.md`.
//!
//! The kit's controls have a text size of their own, which is not ours. What is here sets it once.

use crate::{
    commands::Command,
    strings::sources as text,
    theme::tokens::{self, Palette},
};
use gpui_kit::{
    ElementId, FontWeight, InteractiveElement, IntoElement, Keystroke, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt,
    component::{
        Icon, Sizable, Size,
        button::{Button, ButtonVariants},
        h_flex,
        kbd::Kbd,
    },
    div, px,
};
use tandem_core::Environment;

/// 24 px high, with an edge. `.primary()` makes it the main one of its place, of which there is at most one.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .small()
        .px(px(10.))
        .accessibility_label(label.clone())
        .child(div().text_size(tokens::size::BODY).child(label))
}

/// The keys of a command as they are written on this system, for behind its name. Muted in the colour of the text, so it
/// works on a filled button too.
pub fn keys(command: &Command) -> Option<impl IntoElement + use<>> {
    let keys = command.keys.here().first()?;
    let strokes: Vec<_> = keys
        .split_whitespace()
        .filter_map(|stroke| Keystroke::parse(stroke).ok())
        .map(|stroke| Kbd::format(&stroke))
        .collect();
    let hint = div().text_size(tokens::size::META).opacity(0.75);
    Some(hint.child(strokes.join(" ")))
}

/// Only an icon, without an edge. `name` is what a screen reader says and what the tooltip shows.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: impl Into<SharedString>,
) -> Button {
    let name = name.into();
    Button::new(id)
        .ghost()
        .small()
        .icon(small(icon))
        .accessibility_label(name.clone())
        .tooltip(name)
}

/// An icon as it stands beside text.
pub fn small(icon: impl Into<Icon>) -> Icon {
    icon.into().with_size(Size::Size(px(14.)))
}

/// The word that marks a source. Production has a colour of its own everywhere, and always the word too.
pub fn environment(
    id: ElementId,
    environment: Environment,
    word: &'static str,
    palette: &Palette,
) -> impl IntoElement + use<> {
    let production = environment == Environment::Production;
    let (edge, ink) = match production {
        true => (palette.production, palette.production),
        false => (palette.line_strong, palette.text_2),
    };
    let label = h_flex()
        .id(id)
        .role(Role::Label)
        .aria_label(text::environment(environment))
        .test_support()
        .flex_none()
        .h(px(19.))
        .px(px(6.))
        .rounded(px(3.))
        .border_1()
        .border_color(edge)
        .text_color(ink)
        .text_size(tokens::size::META)
        .font_weight(FontWeight::SEMIBOLD)
        .child(word);
    match production {
        true => label.bg(palette.production_tint),
        false => label,
    }
}
