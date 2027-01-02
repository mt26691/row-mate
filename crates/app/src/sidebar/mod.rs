//! The sources, with what they contain below them. Where that stands and how wide it is, `shell` decides.
//!
//! | File | |
//! | --- | --- |
//! | `mark` | what stands in the place of a source's icon while something is up with it |
//! | `menu` | the menu of a source |
//! | `agents` | the part of it that says what agents can do there |
//!
//! The rows are drawn by `schema`, the ones of the sources too.

mod agents;
pub(crate) mod mark;
mod menu;

use crate::{
    desk::Desk,
    parts,
    schema::Tree,
    strings::{schema, sources as text},
    tabs::Tabs,
    theme::{self, tokens},
};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, Role, StatefulInteractiveElement,
    StyleRefinement, Styled, Subscription, TestSupportExt, Window,
    assets::IconName,
    component::{h_flex, v_flex},
    div,
    prelude::FluentBuilder,
    px,
};
use tandem_core::Event;

pub struct Sidebar {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    tree: Entity<Tree>,
    add: FocusHandle,
    around: FocusHandle,
    _changes: Subscription,
}

impl Sidebar {
    pub fn new(
        desk: Entity<Desk>,
        tabs: Entity<Tabs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.subscribe_in(&desk, window, |side, _, event, window, cx| {
            if let Event::SourceAdded(_) | Event::SourceRemoved(_) = event {
                // The tree goes with its last row.
                if !side.has_rows(cx) && side.has_focus(window, cx) {
                    side.rest(window, cx);
                }
                cx.notify();
            }
        });
        Self {
            tree: cx.new(|cx| Tree::new(desk.clone(), tabs.clone(), window, cx)),
            desk,
            tabs,
            add: cx.focus_handle(),
            around: cx.focus_handle(),
            _changes: changes,
        }
    }

    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.around.contains_focused(window, cx)
    }

    /// Around everything here.
    pub fn around(&self) -> FocusHandle {
        self.around.clone()
    }

    /// To the row that is selected.
    pub fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let to = match self.has_rows(cx) {
            true => self.tree.focus_handle(cx),
            false => self.add.clone(),
        };
        to.focus(window, cx);
        cx.notify();
    }

    /// For what has gone with the focus here.
    pub fn rest(&self, window: &mut Window, cx: &mut App) {
        match self.has_rows(cx) {
            true => self.tree.update(cx, |tree, cx| tree.rest(window, cx)),
            false => self.around.focus(window, cx),
        }
    }

    fn has_sources(&self, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        workspace.sources().next().is_some()
    }

    /// Those that this version cannot use have a row too.
    fn has_rows(&self, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        self.has_sources(cx) || !workspace.unreadable_sources().is_empty()
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let (has_sources, has_rows) = (self.has_sources(cx), self.has_rows(cx));
        v_flex()
            .id("sidebar")
            .role(Role::Group)
            .aria_label(text::SOURCES)
            .test_support()
            .track_focus(&self.around)
            // A press beside the sources means the sidebar too.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|side, _, window, cx| {
                    if !window.default_prevented() {
                        window.prevent_default();
                        side.take_focus(window, cx);
                    }
                }),
            )
            .size_full()
            .bg(palette.chrome)
            .child(
                h_flex()
                    .flex_none()
                    .px(px(12.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .min_h(px(38.))
                    .child(
                        div()
                            .id("sidebar-sources")
                            .role(Role::Heading)
                            .aria_label(text::SOURCES)
                            .test_support()
                            .flex_1()
                            .text_size(tokens::size::BODY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text::SOURCES),
                    )
                    .when(has_sources, |head| {
                        head.child(
                            parts::icon_button(
                                "sidebar-filter",
                                IconName::Search,
                                schema::command::FILTER,
                            )
                            .on_click(cx.listener(
                                |side, _, window, cx| {
                                    side.tree
                                        .update(cx, |tree, cx| tree.filter_by_name(window, cx));
                                },
                            )),
                        )
                    })
                    .child(
                        parts::icon_button("sidebar-add", IconName::Plus, text::ADD)
                            .track_focus(&self.add)
                            .on_click(cx.listener(|side, _, window, cx| {
                                let group = side.tree.read(cx).group_of_selected();
                                side.tabs
                                    .update(cx, |tabs, cx| tabs.add_to(group, window, cx));
                            })),
                    ),
            )
            .when(!has_sources, |side| side.child(none_yet(palette)))
            // Drawn only when it changes itself.
            .when(has_rows, |side| {
                side.child(
                    self.tree
                        .clone()
                        .cached(StyleRefinement::default().w_full().flex_1().min_h_0()),
                )
            })
    }
}

fn none_yet(palette: &tokens::Palette) -> impl IntoElement + use<> {
    div()
        .id("sources-none")
        .role(Role::Label)
        .aria_label(text::NONE_YET)
        .test_support()
        .px(px(12.))
        .text_size(tokens::size::BODY)
        .text_color(palette.text_2)
        .child(text::NONE_YET)
}
