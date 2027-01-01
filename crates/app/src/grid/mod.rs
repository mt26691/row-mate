//! The lower half of a SQL tab: how far its newest run has come, and its rows.
//!
//! **The rows are not built yet.** T111 puts them here.

use crate::{
    desk::Desk,
    editor::Progress,
    strings::grid as text,
    theme::{self, tokens},
};
use gpui_kit::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window,
    component::v_flex, div, px,
};
use tandem_core::{Event, TabId, Workspace};

pub struct Grid {
    desk: Entity<Desk>,
    tab: TabId,
    progress: Entity<Progress>,
    _events: Subscription,
}

impl Grid {
    pub fn new(
        desk: Entity<Desk>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = cx.subscribe(&desk, move |_, _, event, cx| {
            if matches!(event, Event::RunChanged { tab: of, .. } if *of == tab) {
                cx.notify();
            }
        });
        Self {
            progress: cx.new(|cx| Progress::new(desk.clone(), tab, window, cx)),
            desk,
            tab,
            _events: events,
        }
    }
}

/// What the status bar says about the newest run of this tab, such as the number of rows and the time it took.
pub fn status(_: &Workspace, _: TabId) -> Vec<SharedString> {
    Vec::new()
}

impl Render for Grid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let run = workspace
            .tab(self.tab)
            .and_then(|tab| workspace.run(tab.run?));
        let missing = run.is_some_and(|run| run.tally.rows > 0).then(|| {
            div()
                .id("grid-not-built")
                .role(Role::Label)
                .aria_label(text::NOT_BUILT)
                .test_support()
                .flex_none()
                .p(px(14.))
                .text_center()
                .text_size(tokens::size::BODY)
                .text_color(palette.text_2)
                .child(text::NOT_BUILT)
        });
        v_flex()
            .id("grid")
            .test_support()
            .size_full()
            .border_t_1()
            .border_color(palette.line_strong)
            .child(div().flex_1().min_h_0().child(self.progress.clone()))
            .children(missing)
    }
}
