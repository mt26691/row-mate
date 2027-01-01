//! What is below the bar in a SQL tab: the editor, and under it the results.

use crate::{commands::grid::Switch, desk::Desk, editor::Editor, grid::Grid, theme};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, StyleRefinement, Styled, Window,
    component::resizable::{resizable_panel, v_resizable},
    div, px,
};
use tandem_core::{Environment, TabId};

pub struct Pane {
    desk: Entity<Desk>,
    tab: TabId,
    editor: Entity<Editor>,
    grid: Entity<Grid>,
}

impl Pane {
    pub fn new(
        desk: Entity<Desk>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = cx.new(|cx| Editor::new(desk.clone(), tab, window, cx));
        Self {
            grid: cx.new(|cx| Grid::new(desk.clone(), editor.clone(), tab, window, cx)),
            editor,
            desk,
            tab,
        }
    }
}

impl Focusable for Pane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let source = workspace
            .tab(self.tab)
            .and_then(|tab| workspace.source(tab.source));
        let edge = match source.map(|source| source.environment) {
            Some(Environment::Production) => palette.production.into(),
            _ => gpui_kit::transparent_black(),
        };
        Editor::handle_commands(&self.editor, div())
            .flex_1()
            .min_h_0()
            .border_l(px(3.))
            .border_color(edge)
            .on_action(cx.listener(|pane, _: &Switch, window, cx| {
                match pane.grid.read(cx).has_focus(window, cx) {
                    true => window.focus(&pane.editor.focus_handle(cx), cx),
                    false => pane.grid.update(cx, |grid, cx| grid.take_focus(window, cx)),
                }
            }))
            .child(
                v_resizable(("work", self.tab.number()))
                    // Drawn only when it changes itself. Beside it the time of a run counts ten times a second.
                    .child(
                        resizable_panel().size(px(300.)).child(
                            self.editor
                                .clone()
                                .cached(StyleRefinement::default().size_full()),
                        ),
                    )
                    .child(resizable_panel().child(self.grid.clone())),
            )
    }
}
