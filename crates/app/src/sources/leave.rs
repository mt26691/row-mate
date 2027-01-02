//! The question before the tab of a form is closed although something in the form is not saved.

use crate::{
    commands::tabs::REOPEN,
    parts::{
        self,
        question::{Focus, Question, safe},
        quiet,
    },
    strings::form as text,
    theme,
};
use gpui_kit::{App, Context, EventEmitter, IntoElement, Render, Styled, Window};

/// Something in a form that is lost if it goes.
#[derive(Clone)]
pub(crate) struct Unsaved {
    /// As in the tab of the form.
    pub name: String,
    /// Not added yet.
    pub is_new: bool,
}

pub(crate) struct Leave {
    about: Unsaved,
    focus: Focus,
}

pub(crate) enum LeaveEvent {
    Keep,
    Close,
}

impl EventEmitter<LeaveEvent> for Leave {}

impl Leave {
    pub fn new(about: Unsaved, cx: &mut Context<Self>) -> Self {
        Self {
            about,
            focus: Focus::new(cx),
        }
    }

    pub fn focus(&self) -> Focus {
        self.focus.clone()
    }
}

impl Render for Leave {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let why = match self.about.is_new {
            true => text::closing_new(&parts::key_words(&REOPEN).unwrap_or_default()),
            false => text::CLOSING_CHANGED.to_owned(),
        };
        let this = cx.weak_entity();
        let keep = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |_, cx| cx.emit(LeaveEvent::Keep));
        };
        Question::new(
            "leave-question",
            text::close(&self.about.name),
            why.clone(),
            self.focus.clone(),
            keep.clone(),
        )
        .child(quiet("leave-why", why, palette).text_color(palette.text))
        .answer(
            // Not blue, because it throws away what was typed.
            parts::big_button("leave-without-saving", text::DISCARD)
                .outline()
                .on_click(cx.listener(|_, _, _, cx| cx.emit(LeaveEvent::Close))),
        )
        .answer(
            safe("leave-keep", text::KEEP_EDITING, move |_, window, cx| {
                keep(window, cx)
            })
            .track_focus(&self.focus.first),
        )
    }
}
