//! The lower half of a SQL tab: the rows of its newest run, and how far it has come.
//!
//! **Not built yet.** T111 puts the rows here.

use crate::{
    desk::Desk,
    strings::grid as text,
    theme::{self, tokens},
};
use gpui_kit::{
    Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, div, px,
};
use tandem_core::{Event, TabId, Workspace};

pub struct Grid {
    _events: Subscription,
}

impl Grid {
    pub fn new(desk: Entity<Desk>, tab: TabId, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&desk, move |_, _, event, cx| {
            if matches!(event, Event::RunChanged { tab: of, .. } if *of == tab) {
                cx.notify();
            }
        });
        Self { _events: events }
    }
}

/// What the status bar says about the newest run of this tab, such as the number of rows and the time it took.
pub fn status(_: &Workspace, _: TabId) -> Vec<SharedString> {
    Vec::new()
}

impl Render for Grid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        div()
            .id("grid")
            .role(Role::Label)
            .aria_label(text::NOT_BUILT)
            .test_support()
            .size_full()
            .border_t_1()
            .border_color(palette.line_strong)
            .p(px(14.))
            .text_size(tokens::size::BODY)
            .text_color(palette.text_2)
            .child(text::NOT_BUILT)
    }
}
