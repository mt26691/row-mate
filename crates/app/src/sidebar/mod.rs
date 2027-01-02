//! The sources. Where that stands and how wide it is, `shell` decides.

mod foot;
mod mark;
mod menu;
mod unusable;

use crate::{
    commands,
    desk::Desk,
    parts::{self, menu::OpenMenu},
    strings::sources as text,
    tabs::Tabs,
    theme::{self, tokens},
};
use foot::Foot;
use gpui_kit::{
    App, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window,
    assets::IconName,
    base,
    component::{h_flex, menu::ShowContextMenu, v_flex},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use mark::Mark;
use std::{collections::BTreeMap, sync::Arc};
use tandem_core::{Environment, Event, Source, SourceId};

/// The kit's buttons have 1, which cuts off `g` and everything above and below a Vietnamese vowel.
const ROW_LINE: f32 = 1.5;

pub struct Sidebar {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    /// Of every source.
    rows: BTreeMap<SourceId, FocusHandle>,
    add: FocusHandle,
    /// Of the row for the sources that this version cannot use.
    unusable: FocusHandle,
    around: FocusHandle,
    scroll: ScrollHandle,
    menu: Option<OpenMenu>,
    /// Whose menu was opened last.
    menu_of: Option<SourceId>,
    foot: Foot,
    _changes: [Subscription; 2],
}

impl Sidebar {
    pub fn new(
        desk: Entity<Desk>,
        tabs: Entity<Tabs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = [
            cx.observe(&tabs, |_, _, cx| cx.notify()),
            cx.subscribe_in(&desk, window, |side, _, event, window, cx| match event {
                Event::SourceAdded(_) => cx.notify(),
                Event::SourceChanged(_) => {
                    side.follow_removals(cx);
                    cx.notify();
                }
                Event::SourceRemoved(source) => {
                    side.follow_removals(cx);
                    side.forget(*source, window, cx);
                }
                // Which source is chosen changes with some of them, and the tabs say so.
                Event::TabOpened(_)
                | Event::TabChanged(_)
                | Event::TabClosed(_)
                | Event::LayoutChanged
                | Event::TabEdited { .. }
                | Event::RunChanged { .. }
                | Event::CatalogChanged(_)
                | Event::StorageChanged => {}
            }),
        ];
        Self {
            desk,
            tabs,
            rows: BTreeMap::new(),
            add: cx.focus_handle(),
            unusable: cx.focus_handle(),
            around: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            menu: None,
            menu_of: None,
            foot: Foot::default(),
            _changes: changes,
        }
    }

    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.around.contains_focused(window, cx)
    }

    /// To the source that is chosen, which may not have been drawn yet.
    pub fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sources = self.sources(cx);
        let stop = self.stop(&sources, window, cx);
        let row = stop.and_then(|source| self.rows.get(&source));
        let row = row.unwrap_or(self.behind(cx)).clone();
        row.focus(window, cx);
        cx.notify();
    }

    /// What has the focus if there is no source.
    fn behind(&self, cx: &App) -> &FocusHandle {
        match self.unusable(cx) {
            0 => &self.add,
            _ => &self.unusable,
        }
    }

    /// The row goes. If the focus is in it or in its menu, the row next to it has it from now on.
    fn forget(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let of_menu = self.menu.is_some() && self.menu_of == Some(source);
        if of_menu {
            self.menu = None;
        }
        let row = self.rows.remove(&source);
        if of_menu || row.is_some_and(|row| row.is_focused(window)) {
            let next = self.rows.range(source..).next();
            let next = next.or(self.rows.range(..source).next_back());
            let next = next.map_or(self.behind(cx), |(_, row)| row).clone();
            next.focus(window, cx);
        } else if self.unusable(cx) == 0 && self.unusable.is_focused(window) {
            self.take_focus(window, cx);
        }
        cx.notify();
    }

    /// The source whose row has the focus.
    fn focused(&self, window: &Window) -> Option<SourceId> {
        let mut rows = self.rows.iter();
        rows.find(|(_, row)| row.is_focused(window))
            .map(|(source, _)| *source)
    }

    /// All of them, each with a handle for the focus.
    fn sources(&mut self, cx: &mut Context<Self>) -> Vec<Arc<Source>> {
        let sources: Vec<_> = self.desk.read(cx).workspace().sources().cloned().collect();
        self.rows
            .retain(|id, _| sources.iter().any(|source| source.id == *id));
        for source in &sources {
            self.rows
                .entry(source.id)
                .or_insert_with(|| cx.focus_handle());
        }
        sources
    }

    /// Where Tab gets into the list.
    fn stop(&self, sources: &[Arc<Source>], window: &Window, cx: &App) -> Option<SourceId> {
        self.focused(window)
            .or(self.tabs.read(cx).chosen(cx))
            .or(sources.first().map(|source| source.id))
    }

    /// The arrow keys go through the list, so that Tab can leave it with one press.
    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let unusable = (self.unusable(cx) > 0).then_some(&self.unusable);
        let rows: Vec<_> = self.rows.values().chain(unusable).collect();
        let Some(at) = rows.iter().position(|row| row.is_focused(window)) else {
            return;
        };
        let last = rows.len() - 1;
        let to = match event.keystroke.key.as_str() {
            "up" => at.saturating_sub(1),
            "down" => last.min(at + 1),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        if let Some(row) = rows.get(to) {
            row.focus(window, cx);
            self.scroll.scroll_to_item(to);
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The focus returns to the row if the source stays.
    fn ask_to_remove(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.rows.get(&source).cloned();
        self.tabs.update(cx, |tabs, cx| {
            tabs.ask_to_remove(source, row, window, cx);
        });
    }

    fn row(
        &self,
        source: &Source,
        chosen: bool,
        stop: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let (id, name) = (source.id, SharedString::from((*source.name).clone()));
        let production = source.environment == Environment::Production;
        let mark = Mark::of(id, self.desk.read(cx).workspace());
        let removing = mark == Some(Mark::Removing);
        let in_menu = self.menu.is_some() && self.menu_of == Some(id);
        let says = match production {
            true => text::production(&name),
            false => name.to_string(),
        };
        let says = match mark {
            Some(mark) => format!("{says}, {}", mark.word()),
            None => says,
        };
        let tabs = self.tabs.clone();
        base::Button::new(("source", id.number()))
            .role(Role::ListBoxOption)
            .accessibility_label(says)
            .aria_selected(chosen)
            .when_some(self.rows.get(&id), |row, focus| row.track_focus(focus))
            .tab_stop(stop)
            .justify_start()
            .w_full()
            .flex_none()
            .h(px(24.))
            .px(px(10.))
            .gap(px(6.))
            .border_2()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(|style| style.border_color(palette.human))
            .text_size(tokens::size::BODY)
            .line_height(relative(ROW_LINE))
            .when(!chosen, |row| row.hover(|style| style.bg(palette.hover)))
            .when(in_menu && !chosen, |row| row.bg(palette.hover))
            .when(chosen, |row| row.bg(palette.human_tint))
            .child(mark::icon(id, &name, mark, palette))
            .child(div().min_w_0().truncate().child(name))
            .when(production, |row| {
                row.child(parts::environment(
                    ("source-environment", id.number()).into(),
                    source.environment,
                    text::PROD,
                    palette,
                ))
            })
            .when(removing, |row| {
                let word = div().text_size(tokens::size::META).child(text::REMOVING);
                row.child(div().flex_1())
                    .child(word.flex_none().text_color(palette.text_2))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |side, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    side.open_menu(id, event.position, window, cx);
                }),
            )
            .on_click(move |_, window, cx| {
                if !removing {
                    tabs.update(cx, |tabs, cx| tabs.choose(id, window, cx));
                }
            })
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let sources = self.sources(cx);
        let chosen = self.tabs.read(cx).chosen(cx);
        let stop = self.stop(&sources, window, cx);
        let unusable = self.unusable(cx);
        let nothing = sources.is_empty() && unusable == 0;

        v_flex()
            .id("sidebar")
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
                    .child(
                        parts::icon_button("sidebar-add", IconName::Plus, text::ADD)
                            .track_focus(&self.add)
                            .on_click(cx.listener(|side, _, window, cx| {
                                side.tabs.update(cx, |tabs, cx| tabs.add(None, window, cx));
                            })),
                    ),
            )
            .when(sources.is_empty(), |side| side.child(none_yet(palette)))
            .when(!nothing, |side| {
                side.child(
                    v_flex()
                        .id("sources")
                        .key_context(commands::sources::CONTEXT)
                        .role(Role::ListBox)
                        .aria_label(text::SOURCES)
                        .test_support()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .on_key_down(cx.listener(Self::step))
                        .on_action(cx.listener(|side, _: &ShowContextMenu, window, cx| {
                            if !side.menu_by_key(window, cx) {
                                cx.propagate();
                            }
                        }))
                        .on_action(cx.listener(
                            |side, _: &commands::sources::Remove, window, cx| {
                                match side.focused(window) {
                                    Some(source) => side.ask_to_remove(source, window, cx),
                                    None => cx.propagate(),
                                }
                            },
                        ))
                        // As its menu says: here, and not where the tab on top is.
                        .on_action(cx.listener(|side, _: &commands::tabs::New, window, cx| {
                            match side.focused(window) {
                                Some(source) => side.tabs.update(cx, |tabs, cx| {
                                    tabs.open(source, window, cx);
                                }),
                                None => cx.propagate(),
                            }
                        }))
                        .children(sources.iter().map(|source| {
                            self.row(
                                source,
                                chosen == Some(source.id),
                                stop == Some(source.id),
                                cx,
                            )
                        }))
                        .children(
                            (unusable > 0)
                                .then(|| self.unusable_row(unusable, stop.is_none(), window, cx)),
                        ),
                )
            })
            .children(self.draw_foot(palette))
            .children(self.menu.as_ref().map(OpenMenu::draw))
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
