//! What is below the bar in a SQL tab: the editor, and under it the results.

use super::names;
use crate::{
    commands::grid::Switch,
    desk::Desk,
    editor::Editor,
    grid::{Grid, ShowMasked},
    theme,
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement,
    StyleRefinement, Styled, Subscription, TestSupportExt, Window,
    component::resizable::{resizable_panel, v_resizable},
    div, px,
};
use tandem_core::{Environment, TabId};

pub struct Pane {
    desk: Entity<Desk>,
    tab: TabId,
    editor: Entity<Editor>,
    grid: Entity<Grid>,
    around: FocusHandle,
    /// Which half had the focus last. A tab comes back with it there, or the next key would be written into the text.
    in_rows: bool,
    _events: [Subscription; 3],
}

impl EventEmitter<ShowMasked> for Pane {}

impl Pane {
    pub fn new(
        desk: Entity<Desk>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = cx.new(|cx| Editor::new(desk.clone(), tab, window, cx));
        let grid = cx.new(|cx| Grid::new(desk.clone(), editor.clone(), tab, window, cx));
        let (text, rows) = (editor.focus_handle(cx), grid.read(cx).around().clone());
        let events = [
            cx.on_focus_in(&text, window, |pane, _, _| pane.in_rows = false),
            cx.on_focus_in(&rows, window, |pane, _, _| pane.in_rows = true),
            cx.subscribe(&grid, |_, _, ShowMasked(source), cx| {
                cx.emit(ShowMasked(*source));
            }),
        ];
        Self {
            editor,
            grid,
            desk,
            tab,
            around: cx.focus_handle(),
            in_rows: false,
            _events: events,
        }
    }
}

impl Pane {
    pub fn editor(&self) -> &Entity<Editor> {
        &self.editor
    }

    /// Whether it is on top.
    pub fn be_seen(&self, is_seen: bool, cx: &mut Context<Self>) {
        self.grid.update(cx, |grid, cx| grid.be_seen(is_seen, cx));
    }

    /// Anywhere in this tab.
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.around.contains_focused(window, cx)
    }
}

impl Pane {
    /// Has the focus for what has gone. In the text a second Enter would begin a new line, so it stays beside it, and the
    /// first arrow key goes there.
    pub fn resting(&self, cx: &App) -> FocusHandle {
        match self.in_rows {
            true => self.focus_handle(cx),
            false => self.around.clone(),
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let goes_on = matches!(
            event.keystroke.key.as_str(),
            "up" | "down" | "left" | "right"
        );
        if goes_on && !event.keystroke.modifiers.modified() && self.around.is_focused(window) {
            self.focus_handle(cx).focus(window, cx);
            cx.stop_propagation();
        }
    }
}

impl Focusable for Pane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.in_rows {
            true => self.grid.focus_handle(cx),
            false => self.editor.focus_handle(cx),
        }
    }
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let tab = workspace.tab(self.tab);
        let source = tab.and_then(|tab| workspace.source(tab.source));
        let edge = match source.map(|source| source.environment) {
            Some(Environment::Production) => palette.production.into(),
            _ => gpui_kit::transparent_black(),
        };
        Editor::handle_commands(&self.editor, div())
            .id("pane")
            .role(Role::Group)
            .aria_label(tab.map_or_else(String::new, |tab| names::of(tab, workspace)))
            .test_support()
            .track_focus(&self.around)
            .on_key_down(cx.listener(Self::on_key))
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
