//! The tab bar, and below it what is open in the tab on top.

mod pane;

use crate::{
    commands::tabs as commands,
    desk::Desk,
    parts,
    sources::{FormEvent, Found, SourceForm, Start, StartEvent},
    strings::{form, tabs as text},
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FocusHandle, Focusable, FontWeight,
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
use tandem_runtime::FoundSource;

/// What can be on top.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Only while no tab is open.
    Start,
    Tab(TabId),
    /// The one form for a new source.
    Form,
}

/// Every open tab in the order of the bar, and which one is on top.
pub struct Tabs {
    desk: Entity<Desk>,
    found: Entity<Found>,
    start: Entity<Start>,
    panes: Vec<(TabId, Entity<Pane>)>,
    form: Option<OpenForm>,
    on_top: Place,
    /// The tab of each source that was on top last.
    last_on: BTreeMap<SourceId, TabId>,
    /// The source that was worked with last.
    last: Option<SourceId>,
    scroll: ScrollHandle,
    _events: [Subscription; 2],
}

struct OpenForm {
    form: Entity<SourceForm>,
    /// Where the human was before, and is again once it is closed.
    opened_from: Place,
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
            // The workspace refuses what leads to these until the interface can show them.
            Event::SourceRemoved(_)
            | Event::TabChanged(_)
            | Event::TabClosed(_)
            | Event::LayoutChanged
            | Event::CatalogChanged(_)
            | Event::StorageChanged => {}
        });
        let found = cx.new(|cx| Found::new(desk.clone(), cx));
        let start = cx.new(|cx| Start::new(desk.clone(), found.clone(), cx));
        let started = cx.subscribe_in(&start, window, |tabs, _, event, window, cx| {
            let StartEvent::Add(found) = event;
            tabs.add(found.as_ref(), window, cx);
        });
        let mut tabs = Self {
            desk: desk.clone(),
            found,
            start,
            panes: Vec::new(),
            form: None,
            on_top: Place::Start,
            last_on: BTreeMap::new(),
            last: None,
            scroll: ScrollHandle::new(),
            _events: [events, started],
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

    /// The tab that is seen now. `None` on the start screen and on the form of a source.
    pub fn on_top(&self) -> Option<TabId> {
        match self.on_top {
            Place::Tab(tab) => Some(tab),
            Place::Start | Place::Form => None,
        }
    }

    /// Whether what is seen now is a source that is not saved yet.
    pub fn shows_unsaved_source(&self, cx: &App) -> bool {
        self.on_top == Place::Form && self.added(cx).is_none()
    }

    /// The source that what is on top belongs to.
    pub fn chosen(&self, cx: &App) -> Option<SourceId> {
        match self.on_top {
            Place::Start => None,
            Place::Tab(tab) => Some(self.desk.read(cx).workspace().tab(tab)?.source),
            Place::Form => self.added(cx),
        }
    }

    /// The source that came of the open form.
    fn added(&self, cx: &App) -> Option<SourceId> {
        self.form.as_ref()?.form.read(cx).saved()
    }

    /// Goes to the form for a new source, filled with one that was found if there is one.
    pub fn add(
        &mut self,
        found: Option<&FoundSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.form.is_none() || self.added(cx).is_some() {
            let form =
                cx.new(|cx| SourceForm::new(self.desk.clone(), self.found.clone(), window, cx));
            let events = cx.subscribe_in(&form, window, |tabs, _, event, window, cx| match event {
                FormEvent::Added => cx.notify(),
                FormEvent::OpenTab(source) => {
                    tabs.form = None;
                    tabs.choose(*source, window, cx);
                }
                FormEvent::Close => tabs.close_form(window, cx),
            });
            self.form = Some(OpenForm {
                form,
                opened_from: match self.on_top {
                    Place::Form => self.before_form(),
                    place => place,
                },
                _events: events,
            });
            // Somebody may have edited the files since the last look.
            self.found.update(cx, Found::look);
        }
        self.go(Place::Form, window, cx);
        if let (Some(found), Some(open)) = (found, &self.form) {
            open.form
                .update(cx, |form, cx| form.take(found, window, cx));
        }
    }

    fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.before_form();
        self.form = None;
        self.go(to, window, cx);
    }

    /// The place from which the form was opened, as far as it is still there.
    fn before_form(&self) -> Place {
        let places = self.places();
        let from = self.form.as_ref().map(|open| open.opened_from);
        from.filter(|place| places.contains(place))
            .or(places.first().copied())
            .unwrap_or(Place::Start)
    }

    /// Everything in the bar, in its order.
    fn places(&self) -> Vec<Place> {
        let start = self.panes.is_empty().then_some(Place::Start);
        let tabs = self.panes.iter().map(|(tab, _)| Place::Tab(*tab));
        let form = self.form.is_some().then_some(Place::Form);
        start.into_iter().chain(tabs).chain(form).collect()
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

    /// Brings a tab to the top, and the focus to where it was in there.
    pub fn show(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let Some(source) = workspace.tab(tab).map(|tab| tab.source) else {
            return;
        };
        self.last_on.insert(source, tab);
        self.last = Some(source);
        self.pane(tab, window, cx);
        self.go(Place::Tab(tab), window, cx);
    }

    fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.on_top = place;
        if let Some(at) = self.places().iter().position(|one| *one == place) {
            self.scroll.scroll_to_item(at);
        }
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Goes that many tabs further, and from the last one to the first.
    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let places = self.places();
        let Some(at) = places.iter().position(|place| *place == self.on_top) else {
            return;
        };
        let to = (at as isize + by).rem_euclid(places.len() as isize);
        self.turn_to(places[to as usize], window, cx);
    }

    /// What a press on a tab does.
    fn turn_to(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        match place {
            Place::Tab(tab) => self.show(tab, window, cx),
            Place::Start | Place::Form => self.go(place, window, cx),
        }
    }

    /// The source that a new tab opens on.
    fn next_source(&self, cx: &App) -> Option<SourceId> {
        self.chosen(cx).or(self.last)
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
                    if let Some(source) = tabs.next_source(cx) {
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
        let places = self.places();
        let count = places.len();
        let tabs: Vec<_> = places
            .into_iter()
            .enumerate()
            .map(|(at, place)| {
                let (id, title, icon): (ElementId, _, _) = match place {
                    Place::Start => ("tab-start".into(), text::START.into(), None),
                    Place::Tab(id) => {
                        let title = workspace.tab(id).map(|tab| title(tab, workspace));
                        let id = ("tab", id.number()).into();
                        (id, title.unwrap_or_default(), Some(IconName::Table2))
                    }
                    Place::Form => {
                        let added = self.added(cx).and_then(|id| workspace.source(id));
                        let title = match added {
                            Some(source) => (*source.name).clone().into(),
                            None => form::NEW.into(),
                        };
                        ("tab-form".into(), title, Some(IconName::Database))
                    }
                };
                one(id, title, icon, self.on_top == place, cx)
                    .set_position(at + 1, count)
                    .on_click(
                        cx.listener(move |tabs, _, window, cx| tabs.turn_to(place, window, cx)),
                    )
                    .into_any_element()
            })
            .collect();
        let new = self.next_source(cx).map(|source| {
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
fn one(
    id: ElementId,
    title: SharedString,
    icon: Option<IconName>,
    on_top: bool,
    cx: &App,
) -> base::Tab {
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
        .children(icon.map(|icon| parts::small(icon).text_color(palette.text_3)))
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

impl Tabs {
    /// What is on top, to give it the focus or to draw it.
    fn with_top<R>(
        &self,
        start: impl FnOnce(&Entity<Start>) -> R,
        pane: impl FnOnce(&Entity<Pane>) -> R,
        form: impl FnOnce(&Entity<SourceForm>) -> R,
    ) -> R {
        let open = match self.on_top {
            Place::Tab(top) => self.panes.iter().find(|(tab, _)| *tab == top),
            Place::Start | Place::Form => None,
        };
        match (open, &self.form) {
            (Some((_, open)), _) => pane(open),
            (None, Some(open)) if self.on_top == Place::Form => form(&open.form),
            _ => start(&self.start),
        }
    }
}

impl Focusable for Tabs {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.with_top(
            |start| start.focus_handle(cx),
            |pane| pane.focus_handle(cx),
            |form| form.focus_handle(cx),
        )
    }
}

impl Render for Tabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let below: AnyElement = self.with_top(
            |start| start.clone().into_any_element(),
            |pane| pane.clone().into_any_element(),
            |form| form.clone().into_any_element(),
        );
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.bar(cx))
            .child(below)
    }
}
