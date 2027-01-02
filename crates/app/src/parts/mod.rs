//! Small pieces that several screens share, in the sizes of `design/DESIGN.md`.
//!
//! The kit's controls have a text size of their own, which is not ours. What is here sets it once.

pub(crate) mod copy;
pub(crate) mod edge;
pub(crate) mod find;
pub(crate) mod hidden;
pub(crate) mod line;
pub(crate) mod menu;
pub(crate) mod question;
mod ring;
mod words;

pub use ring::ring;
pub(crate) use words::{bold, tip};

use crate::{
    commands::Command,
    strings::sources as text,
    theme::tokens::{self, Palette},
};
use gpui_kit::{
    Div, ElementId, FontWeight, HighlightStyle, InteractiveElement, IntoElement, Keystroke,
    ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, StyledText,
    TestSupportExt,
    base::ObservedElement,
    component::{
        Icon, Sizable, Size,
        button::{Button, ButtonVariants},
        h_flex,
        kbd::Kbd,
    },
    div, px,
};
use tandem_core::Environment;

/// The thin line at the top of a place where something runs. It shows no share, because nobody knows how much is left.
pub fn running_line(palette: &Palette) -> Div {
    div().flex_none().h(px(2.)).w_full().bg(palette.human)
}

/// 24 px high, with an edge. `.primary()` makes it the main one of its place, of which there is at most one.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .small()
        .px(px(10.))
        .accessibility_label(label.clone())
        .child(div().text_size(tokens::size::BODY).child(label))
}

/// As high and with the same edge, for a content of its own. `says` is for a screen reader.
pub fn plain_button(id: impl Into<ElementId>, says: impl Into<SharedString>) -> Button {
    Button::new(id)
        .small()
        .px(px(10.))
        .accessibility_label(says)
}

/// The keys of a command as they are written on this system.
pub fn key_words(command: &Command) -> Option<String> {
    let keys = command.keys.here().first()?;
    let strokes: Vec<_> = keys
        .split_whitespace()
        .filter_map(|stroke| Keystroke::parse(stroke).ok())
        .map(|stroke| Kbd::format(&stroke))
        .collect();
    Some(strokes.join(" "))
}

/// The same for behind its name. Muted in the colour of the text, so it works on a filled button too.
pub fn keys(command: &Command) -> Option<impl IntoElement + use<>> {
    let hint = div().text_size(tokens::size::META).opacity(0.75);
    Some(hint.child(key_words(command)?))
}

/// 28 px high, for the buttons that end a form.
pub fn big_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .small()
        .h(px(28.))
        .px(px(14.))
        .accessibility_label(label.clone())
        .child(div().text_size(tokens::size::UI).child(label))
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

/// In which colour the first words of a note stand.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Warning,
    Error,
}

/// A sentence on the screen. A screen reader finds the same words.
pub type Said = ObservedElement<Stateful<Div>>;

pub fn said(id: impl Into<ElementId>, role: Role, words: impl Into<SharedString>) -> Said {
    div().id(id).role(role).aria_label(words).test_support()
}

/// A sentence that only informs.
pub fn quiet(id: impl Into<ElementId>, words: impl Into<SharedString>, palette: &Palette) -> Said {
    let words = words.into();
    said(id, Role::Label, words.clone())
        .text_color(palette.text_2)
        .child(words)
}

/// First what is so, which stands out, then what to do.
pub fn note(
    id: impl Into<ElementId>,
    tone: Tone,
    (what, then): &(String, String),
    palette: &Palette,
) -> Said {
    let all = match then.is_empty() {
        true => what.clone(),
        false => format!("{what} {then}"),
    };
    let note = said(
        id,
        match tone {
            Tone::Plain => Role::Label,
            Tone::Warning | Tone::Error => Role::Alert,
        },
        all.clone(),
    )
    .text_color(palette.text_2);
    let color = match tone {
        Tone::Plain => {
            let strong = HighlightStyle {
                color: Some(palette.text.into()),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            };
            return note.child(StyledText::new(all).with_highlights([(0..what.len(), strong)]));
        }
        Tone::Warning => palette.warning,
        Tone::Error => palette.error,
    };
    note.child(
        div()
            .text_color(color)
            .font_weight(FontWeight::SEMIBOLD)
            .child(what.clone()),
    )
    .children((!then.is_empty()).then(|| div().child(then.clone())))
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
