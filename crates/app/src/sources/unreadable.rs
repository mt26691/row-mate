//! What one can do about the stored sources that this version does not understand: read why, and remove them.

use crate::{
    desk::Desk,
    errors::foreign,
    parts::{
        self,
        question::{Focus, Question, safe},
        quiet,
    },
    strings::{
        removing as text,
        sources::{REMOVE, environment_label},
    },
    theme::{self, tokens::Palette},
};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, TestSupportExt,
    Window,
    assets::IconName,
    component::{Disableable, h_flex, v_flex},
    div,
    prelude::FluentBuilder,
    px,
};
use std::collections::BTreeMap;
use tandem_core::{Event, Removal, SourceId, UnreadableSource};

pub(crate) struct Unreadable {
    desk: Entity<Desk>,
    /// Of the button beside each of them.
    buttons: BTreeMap<SourceId, FocusHandle>,
    focus: Focus,
    _events: Subscription,
}

pub(crate) enum UnreadableEvent {
    Close,
    /// Somebody wants to remove this one, and has pressed this button for it.
    Remove(SourceId, FocusHandle),
}

impl EventEmitter<UnreadableEvent> for Unreadable {}

impl Unreadable {
    pub fn new(desk: Entity<Desk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe_in(&desk, window, |list, _, event, window, cx| match event {
            Event::SourceChanged(_) => cx.notify(),
            Event::SourceRemoved(source) => {
                let button = list.buttons.remove(source);
                if button.is_some_and(|button| button.is_focused(window)) {
                    list.focus.first.focus(window, cx);
                }
                cx.notify();
            }
            _ => {}
        });
        let all = desk.read(cx).workspace().unreadable_sources().iter();
        let buttons = all.map(|one| (one.id, cx.focus_handle())).collect();
        Self {
            desk,
            buttons,
            focus: Focus {
                around: cx.focus_handle(),
                first: cx.focus_handle(),
            },
            _events: events,
        }
    }

    pub fn focus(&self) -> Focus {
        self.focus.clone()
    }

    fn line(
        &self,
        at: usize,
        one: &UnreadableSource,
        palette: &Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (id, name) = (one.id, foreign::name(&one.name));
        let goes = self.desk.read(cx).workspace().removal(id) == Some(Removal::UnderWay);
        let button = self.buttons.get(&id);
        let label = if goes { text::GOES } else { REMOVE };
        h_flex()
            .id(("unusable", id.number()))
            .role(Role::ListItem)
            .aria_label(name.clone())
            .test_support()
            .gap(px(10.))
            .min_h(px(28.))
            .px(px(10.))
            .py(px(3.))
            .when(at > 0, |line| line.border_t_1().border_color(palette.line))
            .child(parts::small(IconName::Database).text_color(palette.text_3))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name.clone()),
            )
            .children(one.environment.map(|environment| {
                parts::environment(
                    ("unusable-environment", id.number()).into(),
                    environment,
                    environment_label(environment),
                    palette,
                )
            }))
            .child(div().flex_1())
            .children(button.cloned().map(|focus| {
                parts::button(("unusable-remove", id.number()), label)
                    .accessibility_label(text::button_of(&name, label))
                    .track_focus(&focus)
                    // It keeps the focus while it waits.
                    .disabled(goes)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(UnreadableEvent::Remove(id, focus.clone()));
                    }))
            }))
    }
}

impl Render for Unreadable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let all = self.desk.read(cx).workspace().unreadable_sources().to_vec();
        let why = text::why_unusable(all.len());
        let this = cx.weak_entity();
        let close = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |_, cx| cx.emit(UnreadableEvent::Close));
        };
        let lines = all.iter().enumerate();
        let lines = lines.map(|(at, one)| self.line(at, one, palette, cx));
        Question::new(
            "unusable-sources",
            text::unusable(all.len()),
            why,
            self.focus.clone(),
            close.clone(),
        )
        .child(quiet("unusable-why", why, palette))
        .child(
            v_flex()
                .id("unusable-list")
                .role(Role::List)
                .aria_label(text::unusable(all.len()))
                .test_support()
                .border_1()
                .border_color(palette.line)
                .rounded(px(4.))
                .children(lines),
        )
        .answer(
            safe("unusable-close", text::CLOSE, move |_, window, cx| {
                close(window, cx);
            })
            .track_focus(&self.focus.first),
        )
    }
}
