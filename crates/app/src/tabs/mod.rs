//! The tab bar, and below it what is open in the tab on top.

mod pane;

use crate::{
    commands::tabs as commands,
    desk::Desk,
    parts, shell,
    strings::tabs as text,
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window,
    assets::IconName,
    base,
    component::{h_flex, v_flex},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use pane::Pane;
use std::collections::BTreeMap;
use tandem_core::{Command, Event, Reply, SourceId, Tab, TabId, TabText, Workspace};

/// Every open tab in the order of the bar, and which one is on top.
pub struct Tabs {
    desk: Entity<Desk>,
    panes: Vec<(TabId, Entity<Pane>)>,
    on_top: Option<TabId>,
    /// The tab of each source that was on top last.
    last_on: BTreeMap<SourceId, TabId>,
    /// The start screen has nothing else that could hold the focus.
    focus: FocusHandle,
    scroll: ScrollHandle,
    _events: Subscription,
}

impl Tabs {
    pub fn new(desk: Entity<Desk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe_in(&desk, window, |tabs, _, event, window, cx| match event {
            // Somebody else may have opened it, so it does not come to the top by itself.
            Event::TabOpened(tab) => {
                tabs.pane(*tab, window, cx);
                cx.notify();
            }
            // The name of a source is on its tabs, and the start screen depends on whether there is one.
            Event::SourceAdded(_) | Event::SourceChanged(_) => cx.notify(),
            Event::TabEdited { .. } | Event::RunChanged { .. } => {}
        });
        let mut tabs = Self {
            desk: desk.clone(),
            panes: Vec::new(),
            on_top: None,
            last_on: BTreeMap::new(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _events: events,
        };
        let open: Vec<_> = desk
            .read(cx)
            .workspace()
            .tabs()
            .iter()
            .map(|tab| tab.id)
            .collect();
        for tab in open {
            tabs.pane(tab, window, cx);
        }
        tabs
    }

    /// The tab that is seen now. `None` on the start screen.
    pub fn on_top(&self) -> Option<TabId> {
        self.on_top
    }

    /// The source of the tab on top, which a new tab opens on.
    pub fn chosen(&self, cx: &App) -> Option<SourceId> {
        let workspace = self.desk.read(cx).workspace();
        Some(workspace.tab(self.on_top?)?.source)
    }

    /// Goes to the tab of this source that was used last, and opens one if there is none.
    pub fn choose(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        match self.last_on.get(&source) {
            Some(tab) => self.show(*tab, window, cx),
            None => self.open(source, window, cx),
        }
    }

    /// Opens an empty tab on this source and goes to it.
    pub fn open(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let command = Command::OpenTab {
            source,
            title: None,
            text: TabText::from(""),
        };
        let reply = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        // The only refusal is that the source is gone, and then it is gone from the screen too.
        if let Ok(Reply::TabOpened { tab, .. }) = reply {
            self.show(tab, window, cx);
        }
    }

    /// Brings a tab to the top and the cursor into it.
    pub fn show(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let Some(source) = workspace.tab(tab).map(|tab| tab.source) else {
            return;
        };
        self.on_top = Some(tab);
        self.last_on.insert(source, tab);
        let pane = self.pane(tab, window, cx);
        if let Some(at) = self.position() {
            self.scroll.scroll_to_item(at);
        }
        pane.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Goes that many tabs further, and from the last one to the first.
    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.position() else {
            return;
        };
        let to = (at as isize + by).rem_euclid(self.panes.len() as isize);
        self.show(self.panes[to as usize].0, window, cx);
    }

    fn position(&self) -> Option<usize> {
        let on_top = self.on_top?;
        self.panes.iter().position(|(tab, _)| *tab == on_top)
    }

    fn pane(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) -> Entity<Pane> {
        if let Some((_, pane)) = self.panes.iter().find(|(open, _)| *open == tab) {
            return pane.clone();
        }
        let pane = cx.new(|cx| Pane::new(self.desk.clone(), tab, window, cx));
        self.panes.push((tab, pane.clone()));
        pane
    }

    /// The commands of the bar work wherever the focus is in the window, so the window handles them.
    pub(crate) fn handle_commands<E: InteractiveElement>(tabs: &Entity<Self>, window: E) -> E {
        let (new, next, previous) = (tabs.clone(), tabs.clone(), tabs.clone());
        window
            .on_action(move |_: &commands::New, window, cx| {
                new.update(cx, |tabs, cx| {
                    if let Some(source) = tabs.chosen(cx) {
                        tabs.open(source, window, cx);
                    }
                });
            })
            .on_action(move |_: &commands::Next, window, cx| {
                next.update(cx, |tabs, cx| tabs.step(1, window, cx));
            })
            .on_action(move |_: &commands::Previous, window, cx| {
                previous.update(cx, |tabs, cx| tabs.step(-1, window, cx));
            })
    }

    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let count = self.panes.len();
        let tabs: Vec<_> = self
            .panes
            .iter()
            .enumerate()
            .map(|(at, (id, _))| {
                let id = *id;
                let title = workspace.tab(id).map(|tab| title(tab, workspace));
                one(
                    ("tab", id.number()).into(),
                    title.unwrap_or_default(),
                    self.on_top == Some(id),
                    cx,
                )
                .set_position(at + 1, count)
                .on_click(cx.listener(move |tabs, _, window, cx| tabs.show(id, window, cx)))
                .into_any_element()
            })
            .collect();
        let new = self.chosen(cx).map(|source| {
            parts::icon_button("tabs-new", IconName::Plus, text::NEW)
                .mx(px(6.))
                .on_click(cx.listener(move |tabs, _, window, cx| tabs.open(source, window, cx)))
        });
        h_flex()
            .id("tab-bar")
            .test_support()
            .relative()
            .flex_none()
            .h(px(34.))
            .bg(palette.chrome)
            // Lies under the tabs, so that the one on top covers it and is one piece with what is below.
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .w_full()
                    .h(px(1.))
                    .bg(palette.line),
            )
            .child(
                base::Tabs::new("tabs")
                    .aria_label(text::TABS)
                    .h_full()
                    .flex()
                    .min_w_0()
                    .overflow_x_scroll()
                    .track_scroll(&self.scroll)
                    .children(tabs),
            )
            .children(new)
    }
}

/// One tab of the bar.
fn one(id: gpui_kit::ElementId, title: SharedString, on_top: bool, cx: &App) -> base::Tab {
    let palette = theme::palette(cx);
    base::Tab::new(id)
        .selected(on_top)
        .accessibility_label(title.clone())
        .relative()
        .flex_none()
        .h_full()
        .gap(px(7.))
        .px(px(10.))
        .border_2()
        .border_color(gpui_kit::transparent_black())
        .focus_visible(|style| style.border_color(palette.human))
        .text_size(tokens::size::BODY)
        // The kit's tabs have 1, which cuts off `g` and everything above and below a Vietnamese vowel.
        .line_height(relative(1.5))
        .text_color(palette.text_2)
        .when(!on_top, |tab| tab.hover(|style| style.bg(palette.hover)))
        .when(on_top, |tab| {
            tab.bg(palette.canvas)
                .text_color(palette.text)
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    edge()
                        .top(px(-2.))
                        .left(px(-2.))
                        .right(px(-2.))
                        .h(px(2.))
                        .bg(palette.human),
                )
        })
        .child(
            edge()
                .top(px(-2.))
                .bottom(px(-2.))
                .right(px(-2.))
                .w(px(1.))
                .bg(palette.line),
        )
        .child(parts::small(IconName::Table2).text_color(palette.text_3))
        .child(div().max_w(px(220.)).truncate().child(title))
}

fn edge() -> gpui_kit::Div {
    div().absolute()
}

/// The name of a tab, or that of its source while nobody has given one.
fn title(tab: &Tab, workspace: &Workspace) -> SharedString {
    if let Some(title) = &tab.title {
        return (**title).clone().into();
    }
    let Some(source) = workspace.source(tab.source) else {
        return SharedString::default();
    };
    let alike = workspace
        .tabs()
        .iter()
        .filter(|other| other.source == tab.source && other.title.is_none());
    match alike.take_while(|other| other.id != tab.id).count() {
        0 => (*source.name).clone().into(),
        before => text::numbered(&source.name, before + 1).into(),
    }
}

impl Focusable for Tabs {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.position() {
            Some(at) => self.panes[at].1.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for Tabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let below: AnyElement = match self.position() {
            Some(at) => self.panes[at].1.clone().into_any_element(),
            None => {
                let sources = self.desk.read(cx).workspace().sources().next().is_some();
                shell::start(sources, &self.focus, theme::palette(cx)).into_any_element()
            }
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(!self.panes.is_empty(), |tabs| tabs.child(self.bar(cx)))
            .child(below)
    }
}
