//! The bar at the bottom of the window. It only tells, and has nothing to press.

use crate::{
    desk::Desk,
    errors::foreign,
    grid,
    strings::{agents, form, status as text},
    tabs::Tabs,
    theme::{self, tokens},
};
use gpui_kit::{
    Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, component::h_flex,
    div, px,
};
use tandem_core::{Event, TabId, Workspace};

pub struct Status {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    _changes: [Subscription; 2],
}

impl Status {
    pub fn new(desk: Entity<Desk>, tabs: Entity<Tabs>, cx: &mut Context<Self>) -> Self {
        let changes = [
            cx.observe(&tabs, |_, _, cx| cx.notify()),
            cx.subscribe(&desk, |status: &mut Self, _, event, cx| match event {
                Event::SourceAdded(_)
                | Event::SourceChanged(_)
                | Event::SourceRemoved(_)
                | Event::TabChanged(_) => cx.notify(),
                Event::RunChanged { tab, .. } if status.tabs.read(cx).on_top(cx) == Some(*tab) => {
                    cx.notify();
                }
                // What is on top changes with them, and the tabs say so.
                Event::TabOpened(_)
                | Event::TabClosed(_)
                | Event::LayoutChanged
                | Event::TabEdited { .. }
                | Event::RunChanged { .. }
                | Event::CatalogChanged(_)
                | Event::StorageChanged
                | Event::AgentsChanged => {}
            }),
        ];
        Self {
            desk,
            tabs,
            _changes: changes,
        }
    }
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let desk = self.desk.read(cx);
        let tabs = self.tabs.read(cx);
        let left = match tabs.on_top(cx) {
            Some(tab) => match not_connected(desk.workspace(), tab) {
                Some(words) => words,
                None => grid::status(desk, tab),
            },
            None if tabs.shows_unsaved_source(cx) => vec![form::NOT_SAVED.into()],
            None if tabs.connects_agent(cx) => {
                let to = desk.for_agents();
                to.map(|to| agents::listens(to.port).into())
                    .into_iter()
                    .collect()
            }
            None if desk.workspace().sources().next().is_none() => vec![text::NO_SOURCE.into()],
            None if desk.workspace().tabs().is_empty() => vec![text::NO_TAB.into()],
            None => Vec::new(),
        };
        h_flex()
            .id("status")
            .role(Role::Status)
            .aria_label(text::STATUS)
            .test_support()
            .flex_none()
            .h(px(24.))
            .px(px(12.))
            .gap(px(16.))
            .border_t_1()
            .border_color(palette.line)
            .bg(palette.chrome)
            .text_size(tokens::size::META)
            .text_color(palette.text_2)
            .children(
                left.into_iter()
                    .enumerate()
                    .map(|(at, words)| piece(("status", at), words)),
            )
            .child(div().flex_1())
            .children(tabs.on_top(cx).map(|_| piece("status-times", text::TIMES)))
            .child(piece("status-only-reads", text::ONLY_READS))
    }
}

/// What stands there before a tab has worked with its server. Nothing once it has, and once there is a run.
fn not_connected(workspace: &Workspace, tab: TabId) -> Option<Vec<SharedString>> {
    let connected = workspace.session(tab).is_some();
    let tab = workspace.tab(tab)?;
    if connected || tab.run.is_some() {
        return None;
    }
    let source = workspace.source(tab.source);
    let then = source.map(|source| text::connects_when(&foreign::name(&source.name)).into());
    Some(
        std::iter::once(text::NOT_CONNECTED.into())
            .chain(then)
            .collect(),
    )
}

fn piece(id: impl Into<gpui_kit::ElementId>, words: impl Into<SharedString>) -> impl IntoElement {
    let words = words.into();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(words.clone())
        .test_support()
        .flex_none()
        .child(words)
}
