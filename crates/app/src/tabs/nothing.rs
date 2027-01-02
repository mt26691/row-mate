//! What stands in the window while no tab is open: how to get a new one, and the ones that were closed last.

use super::{Tabs, ago, menu, names};
use crate::{
    commands::tabs as commands,
    desk::Desk,
    parts,
    sources::start_screen,
    strings::{sources, tabs as text},
    theme::{self, tokens},
};
use gpui_kit::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, TestSupportExt, WeakEntity, Window,
    assets::IconName,
    component::{button::ButtonVariants, h_flex, v_flex},
    div,
    prelude::FluentBuilder,
    px,
};
use std::time::Duration;
use tandem_core::{ClosedTab, Event, TabId};

/// So many of the closed tabs stand here. The list has them all.
const LAST: usize = 5;
/// The times say minutes.
const MINUTE: Duration = Duration::from_secs(60);

pub enum NothingEvent {
    New,
    Reopen(TabId),
}

pub struct Nothing {
    desk: Entity<Desk>,
    tabs: WeakEntity<Tabs>,
    /// Of the button for a new tab.
    new: FocusHandle,
    around: FocusHandle,
    _events: Subscription,
    /// The times go on while nobody does anything.
    _clock: Task<()>,
}

impl EventEmitter<NothingEvent> for Nothing {}

impl Nothing {
    pub fn new(desk: Entity<Desk>, tabs: WeakEntity<Tabs>, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&desk, |_, _, event, cx| match event {
            Event::TabClosed(_)
            | Event::TabOpened(_)
            | Event::SourceAdded(_)
            | Event::SourceChanged(_)
            | Event::SourceRemoved(_) => cx.notify(),
            Event::TabChanged(_)
            | Event::TabEdited { .. }
            | Event::RunChanged { .. }
            | Event::LayoutChanged
            | Event::CatalogChanged(_)
            | Event::StorageChanged
            | Event::AgentsChanged => {}
        });
        let clock = cx.spawn(async move |nothing, cx| {
            loop {
                cx.background_executor().timer(MINUTE).await;
                if nothing.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        Self {
            desk,
            tabs,
            new: cx.focus_handle(),
            around: cx.focus_handle(),
            _events: events,
            _clock: clock,
        }
    }

    fn closed_last(&self, cx: &Context<Self>) -> Option<Div> {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let closed = workspace.closed_tabs();
        if closed.is_empty() {
            return None;
        }
        let rows = closed.iter().take(LAST).enumerate().map(|(at, closed)| {
            let (tab, name) = (closed.tab.id, names::of(&closed.tab, workspace));
            let source = names::source(workspace, closed.tab.source);
            let when = text::ago_in_words(ago(closed.closed_at));
            h_flex()
                .h(px(42.))
                .px(px(12.))
                .gap(px(8.))
                .when(at > 0, |row| row.border_t_1().border_color(palette.line))
                .child(parts::small(IconName::Table2))
                .child(
                    div()
                        .id(("closed", tab.number()))
                        .role(Role::Label)
                        .aria_label(name.clone())
                        .test_support()
                        .ml(px(4.))
                        .min_w_0()
                        .truncate()
                        .child(name.clone()),
                )
                .children(source.map(|(name, environment)| {
                    h_flex()
                        .flex_none()
                        .gap(px(8.))
                        .child(
                            div()
                                .max_w(px(240.))
                                .truncate()
                                .text_color(palette.text_2)
                                .child(name),
                        )
                        .child(parts::environment(
                            ("closed-environment", tab.number()).into(),
                            environment,
                            sources::environment_label(environment),
                            palette,
                        ))
                }))
                .child(
                    div()
                        .flex_none()
                        .ml_auto()
                        .text_size(tokens::size::META)
                        .text_color(palette.text_2)
                        .child(when),
                )
                .child(
                    parts::button(("closed-reopen", tab.number()), text::REOPEN)
                        .accessibility_label(text::reopen(&name))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(NothingEvent::Reopen(tab));
                        })),
                )
        });
        let rows: Vec<_> = rows.collect();
        let (before, behind) = text::kept(ClosedTab::MOST);
        let note = h_flex()
            .mt(px(6.))
            .text_size(tokens::size::META)
            .text_color(palette.text_2)
            .child(before)
            .children(parts::keys(&commands::LIST))
            .child(behind);
        Some(
            v_flex()
                .child(
                    div()
                        .id("closed-last")
                        .role(Role::Heading)
                        .aria_label(text::CLOSED_LAST)
                        .test_support()
                        .mb(px(6.))
                        .text_size(tokens::size::TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text::CLOSED_LAST),
                )
                .child(
                    v_flex()
                        .rounded(tokens::radius::CARD)
                        .border_1()
                        .border_color(palette.line)
                        .children(rows),
                )
                .child(note),
        )
    }
}

impl Nothing {
    /// Has the focus for what has gone.
    pub fn around(&self) -> FocusHandle {
        self.around.clone()
    }
}

impl Focusable for Nothing {
    /// The button, so that Enter is enough.
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.new.clone()
    }
}

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let tabs = self.tabs.upgrade();
        let source = tabs.and_then(|tabs| tabs.read(cx).next_source(cx));
        let source = source.and_then(|source| names::source_name(workspace, source));
        let new = source.map_or(text::NEW.into(), |source| text::new_on(&source));
        let last = workspace.closed_tabs().first();
        let reopen = last.map(|closed| (closed.tab.id, menu::reopen_says(last, workspace)));
        let buttons = h_flex()
            .gap(px(8.))
            .child(
                parts::big_button("nothing-new", SharedString::from(new))
                    .children(parts::keys(&commands::NEW))
                    .primary()
                    .track_focus(&self.new)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NothingEvent::New))),
            )
            .children(reopen.map(|(tab, says)| {
                parts::big_button("nothing-reopen", says)
                    .children(parts::keys(&commands::REOPEN))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NothingEvent::Reopen(tab));
                    }))
            }));
        let closed = self.closed_last(cx);
        let below = std::iter::once(buttons).chain(closed);
        let below = below.map(IntoElement::into_any_element).collect();
        let note = text::HOW_TO_OPEN.into();
        start_screen(text::NONE_OPEN, note, below, &self.around, palette)
    }
}
