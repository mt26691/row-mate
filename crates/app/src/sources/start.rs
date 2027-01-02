//! What stands in the window before there is a source: how to get one.

use super::{Found, set_aside};
use crate::{
    desk::Desk,
    parts::{self, Tone},
    strings::{form as form_text, start as text},
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window,
    assets::IconName,
    component::{button::ButtonVariants, h_flex, scroll::ScrollableElement, v_flex},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use tandem_runtime::FoundSource;

pub enum StartEvent {
    /// Opens the form, filled with this source if there is one.
    Add(Option<FoundSource>),
}

pub struct Start {
    desk: Entity<Desk>,
    found: Entity<Found>,
    focus: FocusHandle,
    _found: Subscription,
}

impl EventEmitter<StartEvent> for Start {}

impl Start {
    pub fn new(desk: Entity<Desk>, found: Entity<Found>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            desk,
            _found: cx.observe(&found, |_, _, cx| cx.notify()),
            found,
        }
    }

    /// Everything that was found, each with a button that fills the form with it.
    fn list(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let found = self.found.read(cx).sources().to_vec();
        v_flex()
            .flex_none()
            .rounded(tokens::radius::CARD)
            .border_1()
            .border_color(palette.line)
            .children(found.into_iter().enumerate().map(|(at, source)| {
                let name = SharedString::from(source.name.clone());
                let from = form_text::from(&source.place);
                let add = parts::button(("start-add", at), text::ADD)
                    .accessibility_label(text::add(&name))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(StartEvent::Add(Some(source.clone())));
                    }));
                h_flex()
                    .px(px(12.))
                    .py(px(9.))
                    .gap(px(12.))
                    .when(at > 0, |row| row.border_t_1().border_color(palette.line))
                    .child(parts::small(IconName::Database).text_color(palette.text_3))
                    .child(
                        div()
                            .id(("start-found", at))
                            .role(Role::Label)
                            .aria_label(name.clone())
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(tokens::size::META)
                            .text_color(palette.text_3)
                            .child(from),
                    )
                    .child(match at {
                        0 => add.primary(),
                        _ => add,
                    })
            }))
    }
}

impl Focusable for Start {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Start {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let found = self.found.read(cx);
        let nothing = found.sources().is_empty();
        let note = match (nothing, found.is_looking()) {
            (false, _) => text::found_here().into(),
            (true, true) => SharedString::from(text::LOOKING),
            (true, false) => text::NONE_FOUND.into(),
        };
        let ignored = found.ignored().enumerate();
        let ignored: Vec<_> = ignored
            .map(|(at, words)| {
                parts::note(("start-ignored", at), Tone::Warning, &words, palette)
                    .text_size(tokens::size::BODY)
                    .into_any_element()
            })
            .collect();
        let enter = parts::big_button("start-enter", text::ENTER_DETAILS)
            .when(nothing, |button| button.primary())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StartEvent::Add(None))));
        let mut below = Vec::new();
        if !nothing {
            below.push(self.list(cx).into_any_element());
        }
        below.extend(ignored);
        below.push(h_flex().child(enter).into_any_element());
        let damaged = self.desk.read(cx).workspace().set_aside();
        let damaged = damaged.map(|file| set_aside::card(file, cx).into_any_element());
        screen(
            damaged,
            text::ADD_TO_START,
            note,
            below,
            &self.focus,
            palette,
        )
    }
}

/// A heading and a sentence in the middle of the window, and what can be done about it.
pub fn start_screen(
    title: &'static str,
    note: SharedString,
    below: Vec<AnyElement>,
    focus: &FocusHandle,
    palette: &Palette,
) -> impl IntoElement + use<> {
    screen(None, title, note, below, focus, palette)
}

fn screen(
    above: Option<AnyElement>,
    title: &'static str,
    note: SharedString,
    below: Vec<AnyElement>,
    focus: &FocusHandle,
    palette: &Palette,
) -> impl IntoElement + use<> {
    let from_top = match above {
        Some(_) => px(40.),
        None => px(56.),
    };
    let content = v_flex()
        .w_full()
        .max_w(px(760.))
        .gap(px(20.))
        .children(above)
        .child(
            v_flex()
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
                        .aria_label(note.clone())
                        .test_support()
                        .mt(px(4.))
                        .text_color(palette.text_2)
                        .child(note),
                ),
        )
        .children(below);
    div()
        .id("start")
        .role(Role::Group)
        .aria_label(title)
        .test_support()
        .track_focus(focus)
        .flex_1()
        .min_h_0()
        .child(
            h_flex()
                .size_full()
                .items_start()
                .justify_center()
                .px(tokens::space::XXL)
                .pt(from_top)
                .pb(tokens::space::XXL)
                .child(content)
                .overflow_y_scrollbar(),
        )
}
