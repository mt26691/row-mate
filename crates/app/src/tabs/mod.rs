//! The tab bar, and below it what is open in the tab on top.
//!
//! Which tabs are open, their order and which one is on top is in the workspace, and only there. What is here follows
//! it, whoever changed it.
//!
//! | File | |
//! | --- | --- |
//! | `bar` | draws the bar, and everything the mouse does in it |
//! | `fit` | how wide each tab is, and when the row scrolls |
//! | `names` | what a tab is called |
//! | `marks` | what a tab says while the person is in another one |
//! | `news` | says the same to a screen reader |
//! | `rename` | the field for a name |
//! | `menu` | the menu of a tab |
//! | `list` | all open and closed tabs |
//! | `find` | what the filter of the list finds |
//! | `nothing` | stands in the window while no tab is open |
//! | `pane` | the editor and the results of one tab |

mod bar;
mod find;
mod fit;
mod list;
mod marks;
mod menu;
mod names;
mod news;
mod nothing;
mod pane;
mod rename;

use crate::{
    commands::tabs as commands,
    desk::Desk,
    parts::menu::OpenMenu,
    sources::{FormEvent, Found, SourceForm, Start, StartEvent},
    strings::tabs as text,
};
use bar::{Bar, BarEvent};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StyleRefinement, Styled, Subscription, Window,
    component::{WindowExt, menu::ShowContextMenu, v_flex},
    deferred, div, px,
};
use list::{List, ListEvent};
use marks::{Mark, Unseen};
use names::Name;
use news::News;
use nothing::{Nothing, NothingEvent};
use pane::Pane;
use std::{
    collections::{BTreeMap, HashMap},
    time::SystemTime,
};
use tandem_core::{
    Command, Event, RelationRef, Reply, Run, RunLimits, RunTarget, Side, SourceId, Tab, TabId,
    TabText, Timestamp, Workspace,
};
use tandem_runtime::{FoundSource, StatementWish};

/// What can be on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// Before there is a source.
    Start,
    /// There are sources and no tab.
    Nothing,
    Tab(TabId),
    /// The one form for a new source. It is no tab of the workspace and stands behind them all.
    Form,
}

/// The open tabs on the screen.
pub struct Tabs {
    desk: Entity<Desk>,
    found: Entity<Found>,
    start: Entity<Start>,
    nothing: Entity<Nothing>,
    bar: Entity<Bar>,
    news: Entity<News>,
    /// Only of tabs that were seen or have run since the start. An editor is not free, and there can be sixty tabs.
    panes: BTreeMap<TabId, Entity<Pane>>,
    form: Option<OpenForm>,
    list: Option<OpenList>,
    menu: Option<OpenMenu>,
    names: HashMap<TabId, Name>,
    unseen: Unseen,
    /// The tab of each source that was on top last.
    last_on: BTreeMap<SourceId, TabId>,
    /// The source that was worked with last.
    last: Option<SourceId>,
    _events: [Subscription; 4],
}

struct OpenForm {
    form: Entity<SourceForm>,
    on_top: bool,
    _events: Subscription,
}

struct OpenList {
    list: Entity<List>,
    /// What had the focus before.
    before: Option<FocusHandle>,
    _events: Subscription,
}

impl Tabs {
    pub fn new(desk: Entity<Desk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let found = cx.new(|cx| Found::new(desk.clone(), cx));
        let start = cx.new(|cx| Start::new(found.clone(), cx));
        let this = cx.weak_entity();
        let nothing = cx.new(|cx| Nothing::new(desk.clone(), this, cx));
        let tabs = cx.entity();
        let bar = cx.new(|cx| Bar::new(&tabs, cx));
        let events = [
            cx.subscribe_in(&desk, window, |tabs, _, event, window, cx| {
                tabs.on_event(event, window, cx);
            }),
            cx.subscribe_in(&start, window, |tabs, _, event, window, cx| {
                let StartEvent::Add(found) = event;
                tabs.add(found.as_ref(), window, cx);
            }),
            cx.subscribe_in(&nothing, window, |tabs, _, event, window, cx| match event {
                NothingEvent::New => tabs.new_tab(window, cx),
                NothingEvent::Reopen(tab) => tabs.reopen(*tab, window, cx),
            }),
            cx.subscribe_in(&bar, window, |tabs, _, event, window, cx| {
                tabs.on_bar(event, window, cx);
            }),
        ];
        let mut tabs = Self {
            desk,
            found,
            start,
            nothing,
            bar,
            news: cx.new(|_| News::default()),
            panes: BTreeMap::new(),
            form: None,
            list: None,
            menu: None,
            names: HashMap::new(),
            unseen: Unseen::default(),
            last_on: BTreeMap::new(),
            last: None,
            _events: events,
        };
        tabs.follow(window, cx);
        tabs
    }

    // ------------------------------------------------------------ what is on top

    fn top(&self, cx: &App) -> Place {
        if self.form.as_ref().is_some_and(|open| open.on_top) {
            return Place::Form;
        }
        let workspace = self.desk.read(cx).workspace();
        let layout = workspace.layout();
        match layout.on_top(layout.focused) {
            Some(tab) => Place::Tab(tab),
            None if workspace.sources().next().is_some() => Place::Nothing,
            None => Place::Start,
        }
    }

    /// The tab that is seen now. `None` on a form and while none is open.
    pub fn on_top(&self, cx: &App) -> Option<TabId> {
        match self.top(cx) {
            Place::Tab(tab) => Some(tab),
            Place::Start | Place::Nothing | Place::Form => None,
        }
    }

    /// Whether what is seen now is a source that is not saved yet.
    pub fn shows_unsaved_source(&self, cx: &App) -> bool {
        self.top(cx) == Place::Form && self.added(cx).is_none()
    }

    /// The source that what is on top belongs to.
    pub fn chosen(&self, cx: &App) -> Option<SourceId> {
        match self.top(cx) {
            Place::Start | Place::Nothing => None,
            Place::Tab(tab) => Some(self.desk.read(cx).workspace().tab(tab)?.source),
            Place::Form => self.added(cx),
        }
    }

    /// The source that came of the open form.
    fn added(&self, cx: &App) -> Option<SourceId> {
        self.form.as_ref()?.form.read(cx).saved()
    }

    /// Everything in the bar, in its order.
    fn places(&self, cx: &App) -> Vec<Place> {
        let workspace = self.desk.read(cx).workspace();
        let tabs = workspace.tabs().iter().map(|tab| Place::Tab(tab.id));
        let form = self.form.is_some().then_some(Place::Form);
        let start = workspace.tabs().is_empty() && workspace.sources().next().is_none();
        let start = start.then_some(Place::Start);
        start.into_iter().chain(tabs).chain(form).collect()
    }

    // ------------------------------------------------------------ following the workspace

    fn on_event(&mut self, event: &Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::TabOpened(_)
            | Event::TabClosed(_)
            | Event::LayoutChanged
            // The name of a source is on its tabs.
            | Event::SourceAdded(_)
            | Event::SourceChanged(_)
            | Event::SourceRemoved(_) => self.follow(window, cx),
            Event::TabChanged(tab) => {
                let workspace = self.desk.read(cx).workspace();
                if workspace.tab(*tab).is_some_and(|tab| tab.run.is_none()) {
                    self.unseen.forget(*tab);
                }
                self.follow(window, cx);
            }
            Event::TabEdited { tab, .. } => self.follow_text(*tab, cx),
            Event::RunChanged { tab, .. } => self.follow_run(*tab, window, cx),
            Event::CatalogChanged(_) | Event::StorageChanged => {}
        }
    }

    /// Makes of the workspace what is here. Nothing happens when it is called once more. Somebody else can have brought
    /// another tab up, and then the focus goes there instead of staying where nobody sees it.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (top, mut out_of_sight) = (self.top(cx), false);
        let workspace = self.desk.read(cx).workspace();
        self.names = names::of_open(workspace);
        self.unseen.keep(|tab| workspace.tab(tab).is_some());
        self.last_on.retain(|source, tab| {
            let tab = workspace.tab(*tab);
            tab.is_some_and(|tab| tab.source == *source)
        });
        self.panes.retain(|tab, pane| {
            // Before its view goes, because afterwards nobody can ask.
            out_of_sight |= Place::Tab(*tab) != top && pane.read(cx).has_focus(window, cx);
            workspace.tab(*tab).is_some()
        });
        self.look_at_top(window, cx);
        if out_of_sight {
            self.take_focus(window, cx);
        }
        cx.notify();
    }

    /// What follows from a tab being on top, however it got there.
    fn look_at_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Place::Tab(top) = self.top(cx) else {
            return;
        };
        let source = self.desk.read(cx).workspace().tab(top);
        if let Some(source) = source.map(|tab| tab.source) {
            self.last_on.insert(source, top);
            self.last = Some(source);
        }
        self.unseen.see(top);
        self.pane(top, window, cx);
    }

    /// Nearly every key ends up here, and nearly none of them changes the name.
    fn follow_text(&mut self, tab: TabId, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let Some(tab) = workspace.tab(tab) else {
            return;
        };
        let known = self.names.get(&tab.id).map(|name| &name.alone);
        if tab.title.is_none() && known != Some(&names::of(tab, workspace)) {
            self.names = names::of_open(workspace);
            cx.notify();
        }
    }

    fn follow_run(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        // It counts the time from here on, also if nobody has seen it yet.
        self.pane(tab, window, cx);
        let seen = self.top(cx) == Place::Tab(tab);
        let run = newest_run(self.desk.read(cx).workspace(), tab).cloned();
        let Some(run) = run else {
            return;
        };
        let before = self.unseen.mark(tab);
        let ended = self.unseen.follow(tab, &run, seen);
        if let (Some(mark), Some(name)) = (ended, self.names.get(&tab)) {
            let (name, how) = (name.text.clone(), how(mark, &run));
            self.news
                .update(cx, |news, cx| news.tell(name, mark, how, cx));
        }
        if self.unseen.mark(tab) != before {
            cx.notify();
        }
    }

    fn pane(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) -> Entity<Pane> {
        if let Some(pane) = self.panes.get(&tab) {
            return pane.clone();
        }
        let pane = cx.new(|cx| Pane::new(self.desk.clone(), tab, window, cx));
        self.panes.insert(tab, pane.clone());
        pane
    }

    // ------------------------------------------------------------ what the person does

    fn on_bar(&mut self, event: &BarEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            BarEvent::Go(place) => self.turn_to(*place, window, cx),
            BarEvent::Walk(place) => {
                self.bring_up(*place, window, cx);
                self.bar
                    .update(cx, |bar, cx| bar.take_focus(*place, window, cx));
            }
            BarEvent::Close(place) => self.close(*place, window, cx),
            BarEvent::New => self.new_tab(window, cx),
            BarEvent::Menu(tab, at) => self.open_menu(*tab, *at, window, cx),
            BarEvent::Rename(tab) => self.rename(*tab, window.focused(cx), window, cx),
            BarEvent::Named(tab, title) => self.name(*tab, title.clone(), cx),
            BarEvent::Dropped(tab, before) => self.put(*tab, *before, cx),
            BarEvent::List => self.turn_list(window, cx),
        }
    }

    /// The commands of the bar work wherever the focus is in the window, so the window handles them.
    pub(crate) fn handle_commands<E: InteractiveElement>(tabs: &Entity<Self>, window: E) -> E {
        /// What a command does. Who was giving a tab a name has done so.
        fn on<A>(
            tabs: &Entity<Tabs>,
            act: fn(&mut Tabs, &mut Window, &mut Context<Tabs>),
        ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
            let tabs = tabs.clone();
            move |_, window, cx| {
                tabs.update(cx, |tabs, cx| {
                    tabs.end_rename(window, cx);
                    act(tabs, window, cx);
                });
            }
        }
        window
            .on_action(on::<commands::New>(tabs, Self::new_tab))
            .on_action(on::<commands::Next>(tabs, |tabs, window, cx| {
                tabs.step(1, window, cx);
            }))
            .on_action(on::<commands::Previous>(tabs, |tabs, window, cx| {
                tabs.step(-1, window, cx);
            }))
            .on_action(on::<commands::Close>(tabs, |tabs, window, cx| {
                tabs.close(tabs.meant(window, cx), window, cx);
            }))
            .on_action(on::<commands::Reopen>(tabs, |tabs, window, cx| {
                let closed = tabs.desk.read(cx).workspace().closed_tabs().first();
                if let Some(last) = closed.map(|closed| closed.tab.id) {
                    tabs.reopen(last, window, cx);
                }
            }))
            .on_action(on::<commands::List>(tabs, Self::turn_list))
            .on_action(on::<commands::Rename>(tabs, |tabs, window, cx| {
                if let Place::Tab(tab) = tabs.meant(window, cx) {
                    tabs.rename(tab, window.focused(cx), window, cx);
                }
            }))
            .on_action(on::<commands::Duplicate>(tabs, |tabs, window, cx| {
                if let Place::Tab(tab) = tabs.meant(window, cx) {
                    tabs.duplicate(tab, window, cx);
                }
            }))
            .on_action(on::<commands::ChangeSource>(tabs, |tabs, window, cx| {
                if let Place::Tab(tab) = tabs.meant(window, cx) {
                    tabs.choose_source(tab, window, cx);
                }
            }))
            .on_action(on::<commands::MoveLeft>(tabs, |tabs, window, cx| {
                tabs.shift(tabs.meant(window, cx), -1, cx);
            }))
            .on_action(on::<commands::MoveRight>(tabs, |tabs, window, cx| {
                tabs.shift(tabs.meant(window, cx), 1, cx);
            }))
    }

    /// The key for a menu opens the one of the tab, unless what has the focus in there has its own.
    fn handle_menu_key<E: InteractiveElement>(element: E, cx: &Context<Self>) -> E {
        element.on_action(cx.listener(|tabs, _: &ShowContextMenu, window, cx| {
            if !tabs.menu_by_key(window, cx) {
                cx.propagate();
            }
        }))
    }

    fn menu_by_key(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Place::Tab(tab) = self.meant(window, cx) else {
            return false;
        };
        let below = self.bar.read(cx).below(Place::Tab(tab));
        self.open_menu(tab, below, window, cx);
        true
    }

    /// The tab that has the focus in the bar, else the one on top.
    fn meant(&self, window: &Window, cx: &App) -> Place {
        let in_bar = self.bar.read(cx).focused(window);
        in_bar.unwrap_or_else(|| self.top(cx))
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
                FormEvent::Close => tabs.close(Place::Form, window, cx),
            });
            self.form = Some(OpenForm {
                form,
                on_top: true,
                _events: events,
            });
            // Somebody may have edited the files since the last look.
            self.found.update(cx, Found::look);
        }
        self.turn_to(Place::Form, window, cx);
        if let (Some(found), Some(open)) = (found, &self.form) {
            open.form
                .update(cx, |form, cx| form.take(found, window, cx));
        }
    }

    /// Goes to the tab of this source that was used last, and opens one if there is none.
    pub fn choose(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let of_source = workspace.tabs().iter().rfind(|tab| tab.source == source);
        let last = self.last_on.get(&source).copied();
        match last.or(of_source.map(|tab| tab.id)) {
            Some(tab) => self.turn_to(Place::Tab(tab), window, cx),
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
        self.open_with(command, window, cx);
    }

    /// Shows the rows of a table: in the tab that has nothing but them, or else in a new one.
    pub fn open_table(
        &mut self,
        source: SourceId,
        table: &RelationRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        let Some(config) = workspace.source(source).map(|source| &source.config) else {
            return;
        };
        let wish = StatementWish::OpenTable(table.clone());
        let text = desk.runtime().language(config).build(&wish);
        let is_it = |tab: &Tab| tab.source == source && *tab.text == *text;
        let open = workspace.tabs().iter().find(|tab| is_it(tab));
        match open.map(|tab| (tab.id, tab.run.is_some())) {
            Some((tab, true)) => self.turn_to(Place::Tab(tab), window, cx),
            Some((tab, false)) => {
                self.turn_to(Place::Tab(tab), window, cx);
                self.run_whole(tab, cx);
            }
            None => {
                let command = Command::OpenTab {
                    source,
                    title: None,
                    text: TabText::from(&*text),
                };
                if let Some(tab) = self.open_with(command, window, cx) {
                    self.run_whole(tab, cx);
                }
            }
        }
    }

    /// Runs all that is written in a tab, which nobody has changed since.
    fn run_whole(&mut self, tab: TabId, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let Some(revision) = workspace.tab(tab).map(|tab| tab.revision) else {
            return;
        };
        let command = Command::RunTab {
            tab,
            revision,
            target: RunTarget::All,
            limits: RunLimits::default(),
            reason: None,
        };
        // Refused only if something runs there already, and that is the same.
        let _ = self.desk.update(cx, |desk, cx| desk.send(command, cx));
    }

    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Without any source there is nothing that a tab could be on, and the window says how to get one.
        if let Some(source) = self.next_source(cx) {
            self.open(source, window, cx);
        }
    }

    /// The source that a new tab opens on.
    fn next_source(&self, cx: &App) -> Option<SourceId> {
        let workspace = self.desk.read(cx).workspace();
        let closed = workspace.closed_tabs().first();
        let wishes = [
            self.chosen(cx),
            self.last,
            closed.map(|closed| closed.tab.source),
        ];
        let wish = wishes.into_iter().flatten();
        wish.chain(workspace.sources().map(|source| source.id))
            .find(|source| workspace.source(*source).is_some())
    }

    fn reopen(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.open_with(Command::ReopenTab { tab }, window, cx);
    }

    fn duplicate(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.open_with(Command::DuplicateTab { tab }, window, cx);
    }

    /// Sends a command that opens a tab, and goes there.
    fn open_with(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabId> {
        let reply = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        // It is refused only if what it names is gone, and then it is gone from the screen too.
        let Ok(Reply::TabOpened { tab, .. }) = reply else {
            return None;
        };
        self.follow(window, cx);
        self.turn_to(Place::Tab(tab), window, cx);
        Some(tab)
    }

    /// Goes there, with the focus where it was in there.
    fn turn_to(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.bring_up(place, window, cx);
        self.take_focus(window, cx);
    }

    /// Brings a tab to the top, and nothing else.
    fn bring_up(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.list = None;
        if let Some(open) = &mut self.form {
            open.on_top = place == Place::Form;
        }
        if let Place::Tab(id) = place {
            let workspace = self.desk.read(cx).workspace();
            let mut layout = workspace.layout().clone();
            let Some(tab) = workspace.tab(id) else {
                return;
            };
            layout.focused = tab.side;
            match tab.side {
                Side::Left => layout.left = Some(id),
                Side::Right => layout.right = Some(id),
            }
            if layout != *workspace.layout() {
                // Refused only if the tab is not there, and it has just been found.
                let _ = self
                    .desk
                    .update(cx, |desk, cx| desk.send(Command::SetLayout(layout), cx));
            }
        }
        self.look_at_top(window, cx);
        cx.notify();
    }

    pub(crate) fn take_focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle(cx).focus(window, cx);
    }

    /// Goes that many tabs further, and from the last one to the first.
    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let places = self.places(cx);
        let top = self.top(cx);
        let to = match places.iter().position(|place| *place == top) {
            Some(at) => (at as isize + by).rem_euclid(places.len() as isize) as usize,
            // No tab is open, and the form stands behind.
            None => 0,
        };
        if let Some(to) = places.get(to) {
            self.turn_to(*to, window, cx);
        }
    }

    fn close(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let (top, in_bar) = (self.top(cx), self.bar.read(cx).focused(window).is_some());
        match place {
            Place::Tab(tab) => {
                let command = Command::CloseTab { tab };
                let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
                // The only refusal is that it is closed.
                if sent.is_err() {
                    return;
                }
            }
            Place::Form => self.form = None,
            Place::Start | Place::Nothing => return,
        }
        self.follow(window, cx);
        let now = self.top(cx);
        match now {
            // Whoever closes one after the other with the keys stays where they are.
            Place::Tab(_) | Place::Form if in_bar => {
                self.bar
                    .update(cx, |bar, cx| bar.take_focus(now, window, cx));
            }
            _ if in_bar || top == place => self.take_focus(window, cx),
            _ => {}
        }
    }

    /// Gives a tab a name, or its own one back.
    fn name(&mut self, tab: TabId, title: Option<String>, cx: &mut Context<Self>) {
        let title = title.map(Into::into);
        // Refused only if the tab is closed.
        let _ = self.desk.update(cx, |desk, cx| {
            desk.send(Command::RenameTab { tab, title }, cx)
        });
    }

    /// `before` is what has the focus again once the name is there.
    fn rename(
        &mut self,
        tab: TabId,
        before: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.list = None;
        let workspace = self.desk.read(cx).workspace();
        let Some(tab) = workspace.tab(tab).cloned() else {
            return;
        };
        let own = names::own(&tab, workspace);
        // Whole, unlike on the screen: what is in the field is kept.
        let name = tab
            .name()
            .map_or_else(|| own.clone(), |name| (**name).clone());
        self.bar.update(cx, |bar, cx| {
            bar.rename(tab.id, name, own, before, window, cx);
        });
        cx.notify();
    }

    fn end_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let named = self.bar.update(cx, |bar, cx| bar.end_rename(window, cx));
        if let Some((tab, title)) = named {
            self.name(tab, title, cx);
        }
    }

    /// Moves a tab so that it stands behind this many others.
    fn put(&mut self, tab: TabId, behind: usize, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let Some(side) = workspace.tab(tab).map(|tab| tab.side) else {
            return;
        };
        let others = workspace.tabs().iter().filter(|other| other.id != tab);
        let index = others.take(behind).filter(|other| other.side == side);
        let index = index.count();
        let command = Command::MoveTab { tab, side, index };
        let _ = self.desk.update(cx, |desk, cx| desk.send(command, cx));
    }

    /// Moves a tab one place. At the end it stays.
    fn shift(&mut self, place: Place, by: isize, cx: &mut Context<Self>) {
        let Place::Tab(tab) = place else {
            return;
        };
        let at = self.desk.read(cx).workspace().tabs();
        let at = at.iter().position(|open| open.id == tab);
        if let Some(to) = at.and_then(|at| at.checked_add_signed(by)) {
            self.put(tab, to, cx);
        }
    }

    /// Goes to the tab and opens the menu with the sources there, where the source stands.
    fn choose_source(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to(Place::Tab(tab), window, cx);
        let pane = self.pane(tab, window, cx);
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.choose_source(window, cx));
    }

    /// Opens the list of all tabs, or closes it.
    fn turn_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.is_some() {
            return self.leave_list(window, cx);
        }
        let before = window.focused(cx);
        let (tabs, entries) = (cx.entity(), self.entries(cx));
        let list = cx.new(|cx| List::new(&tabs, entries, window, cx));
        let events = cx.subscribe_in(&list, window, |tabs, _, event, window, cx| match event {
            ListEvent::Go(tab) => tabs.turn_to(Place::Tab(*tab), window, cx),
            ListEvent::Reopen(tab) => {
                tabs.list = None;
                tabs.reopen(*tab, window, cx);
            }
            ListEvent::Close(tab) => tabs.close_in_list(*tab, window, cx),
            ListEvent::Leave => tabs.leave_list(window, cx),
            ListEvent::PressedOutside(at) => {
                // The button closes the list itself when it is let go. Closed already, it would open again.
                if !tabs.bar.read(cx).is_list_button(*at) {
                    tabs.leave_list(window, cx);
                }
            }
        });
        list.focus_handle(cx).focus(window, cx);
        self.list = Some(OpenList {
            list,
            before,
            _events: events,
        });
        cx.notify();
    }

    /// The list stays open, and keeps the focus.
    fn close_in_list(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let command = Command::CloseTab { tab };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        if sent.is_err() {
            return;
        }
        if let Some(open) = &mut self.list {
            // It may have been in the tab that is gone.
            open.before = None;
        }
        self.follow(window, cx);
    }

    fn leave_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.list.take() else {
            return;
        };
        // A press somewhere else may have taken it along.
        let has_it = open.list.focus_handle(cx).contains_focused(window, cx);
        match open.before.filter(|_| has_it) {
            Some(before) => before.focus(window, cx),
            None if has_it || window.focused(cx).is_none() => self.take_focus(window, cx),
            None => {}
        }
        cx.notify();
    }
}

impl Focusable for Tabs {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match (self.top(cx), &self.form) {
            (Place::Tab(top), _) => match self.panes.get(&top) {
                Some(pane) => pane.focus_handle(cx),
                // `follow` makes one for every tab that comes to the top.
                None => self.nothing.focus_handle(cx),
            },
            (Place::Form, Some(open)) => open.form.focus_handle(cx),
            (Place::Nothing, _) => self.nothing.focus_handle(cx),
            (Place::Start | Place::Form, _) => self.start.focus_handle(cx),
        }
    }
}

impl Render for Tabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let below: AnyElement = match (self.top(cx), &self.form) {
            (Place::Tab(top), _) => {
                let pane = self.panes.get(&top).cloned();
                let pane = v_flex().flex_1().min_h_0().children(pane);
                Self::handle_menu_key(pane, cx)
                    // The text has a menu too, and it gets the key first. All of it has keys of its own.
                    .capture_action(cx.listener(|tabs, _: &ShowContextMenu, window, cx| {
                        if window.focused_input(cx).is_some() && tabs.menu_by_key(window, cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .into_any_element()
            }
            (Place::Form, Some(open)) => open.form.clone().into_any_element(),
            (Place::Nothing, _) => self.nothing.clone().into_any_element(),
            (Place::Start | Place::Form, _) => self.start.clone().into_any_element(),
        };
        // Drawn only when it changes itself. A key in the editor does not have to lay out sixty tabs.
        let bar = self.bar.clone();
        let bar = bar.cached(
            StyleRefinement::default()
                .w_full()
                .h(bar::HEIGHT)
                .flex_none(),
        );
        let list = self.list.as_ref().map(|open| {
            let place = div().absolute().top(px(36.)).right(px(6.));
            deferred(place.child(open.list.clone()))
        });
        v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(Self::handle_menu_key(div().flex_none(), cx).child(bar))
            .child(below)
            .child(self.news.clone())
            .children(list)
            .children(self.menu.as_ref().map(OpenMenu::draw))
    }
}

/// How the newest run of a tab ended, for the list and for a screen reader.
fn how(mark: Mark, run: &Run) -> String {
    match mark {
        Mark::Done => text::done(run.tally.rows),
        Mark::Running | Mark::NoAnswer | Mark::Failed => mark.word().to_owned(),
    }
}

fn newest_run(workspace: &Workspace, tab: TabId) -> Option<&std::sync::Arc<Run>> {
    workspace.run(workspace.tab(tab)?.run?)
}

/// How long ago that was. Zero if the clock was set back since.
pub(crate) fn ago(then: Timestamp) -> std::time::Duration {
    Timestamp::from(SystemTime::now()).since(then)
}
