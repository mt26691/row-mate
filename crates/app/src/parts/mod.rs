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
pub(crate) mod rest;
mod ring;
mod words;

pub use ring::ring;
pub(crate) use words::{bold, tip};

use crate::{
    commands::Command,
    strings::sources as text,
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    App, Context, Div, ElementId, Entity, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, Keystroke, ParentElement, Pixels, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, StyledText, Task, TestSupportExt, Window,
    base::ObservedElement,
    component::{
        ActiveTheme, Icon, Sizable, Size,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        kbd::Kbd,
    },
    div,
    prelude::FluentBuilder,
    px,
};
use std::time::Duration;
use tandem_core::Environment;

/// For words about a time. Whoever keeps this while it is drawn, and makes it again with each picture, has a clock that
/// stands still as soon as nobody looks.
pub fn draw_again_in<T: 'static>(pause: Duration, cx: &Context<T>) -> Task<()> {
    cx.spawn(async move |view, cx| {
        cx.background_executor().timer(pause).await;
        // The only error is that the view is gone.
        let _ = view.update(cx, |_, cx| cx.notify());
    })
}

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
        .child(OnButton {
            label,
            size: tokens::size::BODY,
        })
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
        .child(OnButton {
            label,
            size: tokens::size::UI,
        })
}

/// What a button says. Whether it is the main one is decided only after it has its words, and then the kit gives them
/// nothing but their colour. So they are strong where they have the one that is for a blue ground alone.
#[derive(IntoElement)]
struct OnButton {
    label: SharedString,
    size: Pixels,
}

impl RenderOnce for OnButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .text_size(self.size)
            .when(is_on_blue(window, cx), |words| {
                words.font_weight(FontWeight::SEMIBOLD)
            })
            .child(self.label)
    }
}

fn is_on_blue(window: &Window, cx: &App) -> bool {
    let colors = &cx.theme().colors;
    let on_blue = colors.button_primary_foreground;
    // As the kit mixes it for a button that cannot be pressed. It must not be narrower than one that can.
    let faded = colors.background.alpha(1.).blend(on_blue.opacity(0.5));
    [on_blue, faded].contains(&window.text_style().color)
}

/// A field for one line. In dark the kit would mix a ground of its own, on which our edge is hard to see.
pub fn field(state: &Entity<InputState>, cx: &App) -> Input {
    Input::new(state)
        .bg(theme::palette(cx).raised)
        .px(px(8.))
        .text_size(tokens::size::BODY)
        .font_features(theme::no_ligatures())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;
    use gpui_kit::{
        Context, Render, TestAppContext,
        component::{Disableable, Theme, ThemeMode},
    };
    use std::{cell::RefCell, rc::Rc};

    type Found = Rc<RefCell<Vec<(&'static str, bool)>>>;

    /// Stands where the words of a button do.
    #[derive(IntoElement)]
    struct Probe(&'static str, Found);

    impl RenderOnce for Probe {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            self.1.borrow_mut().push((self.0, is_on_blue(window, cx)));
            div()
        }
    }

    struct Buttons(Found);

    impl Render for Buttons {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = |name| Button::new(name).child(Probe(name, self.0.clone()));
            div()
                .child(button("main").primary())
                .child(button("main, off").primary().disabled(true))
                .child(button("other"))
                .child(button("other, off").disabled(true))
                .child(button("bare").ghost())
                .child(button("bare, off").ghost().disabled(true))
        }
    }

    #[gpui_kit::test]
    fn only_the_words_of_a_blue_button_are_strong(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx).unwrap();
        });
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            cx.update(|cx| Theme::change(mode, None, cx));
            let found = Found::default();
            cx.add_window(|_, _| Buttons(found.clone()));
            cx.run_until_parked();
            let found = found.borrow();
            assert_eq!(
                found[..6],
                [
                    ("main", true),
                    ("main, off", true),
                    ("other", false),
                    ("other, off", false),
                    ("bare", false),
                    ("bare, off", false)
                ],
                "{mode:?}"
            );
        }
    }
}
