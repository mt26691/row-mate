//! The field in a tab in which the person writes its name.

use crate::{strings::tabs as text, theme::tokens};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Subscription, Window,
    component::input::{Escape, Input, InputEvent, InputState},
    div, px,
};
use tandem_core::TabId;

pub const WIDTH: f32 = 200.;

/// What came of it, once.
pub enum RenameEvent {
    Keep,
    Leave,
}

pub struct Rename {
    pub tab: TabId,
    /// What the tab was called when the field opened.
    name: String,
    state: Entity<InputState>,
    /// Has the focus again afterwards, unless the person has put it somewhere else.
    before: Option<FocusHandle>,
    _events: Subscription,
}

impl EventEmitter<RenameEvent> for Rename {}

impl Rename {
    /// `own` is what the tab is called if the field stays empty.
    pub fn new(
        tab: TabId,
        name: String,
        own: String,
        before: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(own)
                .default_value(name.clone())
        });
        state.update(cx, |state, cx| {
            state.select_all(window, cx);
            state.focus(window, cx);
        });
        let events = cx.subscribe_in(&state, window, |_, state, event, window, cx| match event {
            // The input method takes this one, and the next one is for us.
            InputEvent::PressEnter { .. } if state.read(cx).is_composing() => {}
            InputEvent::PressEnter { .. } => cx.emit(RenameEvent::Keep),
            // The window of another program does not end it.
            InputEvent::Blur if !state.focus_handle(cx).is_focused(window) => {
                cx.emit(RenameEvent::Keep);
            }
            InputEvent::Blur | InputEvent::Focus | InputEvent::Change => {}
        });
        Self {
            tab,
            name,
            state,
            before,
            _events: events,
        }
    }

    /// The new name, and `None` in it gives the tab its own one back. Nothing at all if it is as before.
    pub fn named(&self, cx: &App) -> Option<Option<String>> {
        let written = self.state.read(cx).value();
        // An unchanged name that comes from the text goes on following it.
        if *written == *self.name {
            return None;
        }
        let name = written.trim();
        Some((!name.is_empty()).then(|| name.to_owned()))
    }

    /// Gives the focus back if it is still in the field.
    pub fn give_back(&self, window: &mut Window, cx: &mut App) -> bool {
        let has_it = self.state.focus_handle(cx).is_focused(window);
        // It can have gone while the name was written.
        let before = self.before.as_ref();
        let before = before.filter(|before| before.is_rendered(window));
        if let Some(before) = before.filter(|_| has_it) {
            before.focus(window, cx);
        }
        has_it && before.is_none()
    }
}

impl Render for Rename {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(WIDTH))
            .flex_none()
            // Before the kit's field, which ends a composition with it and lets it go on to us.
            .capture_action(cx.listener(|rename, _: &Escape, _, cx| {
                if !rename.state.read(cx).is_composing() {
                    cx.stop_propagation();
                    cx.emit(RenameEvent::Leave);
                }
            }))
            .child(Styled::h(
                Input::new(&self.state)
                    .id("tab-name")
                    .aria_label(text::NAME)
                    .px(px(6.))
                    .text_size(tokens::size::BODY),
                px(24.),
            ))
    }
}
