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
//! | `forms` | the forms in which sources are added and changed, and the pages about agents |
//! | `split` | the two sides of the window |
//! | `cover` | the question that covers what is on top |
//! | `removing` | the questions before a source is removed, and what came of it |
//! | `agents` | the questions before agents get more, and the line that they no longer see a source |
//! | `unstored` | says that the keychain did not take a password |

mod agents;
mod bar;
mod cover;
mod fit;
mod forms;
mod list;
mod marks;
mod menu;
mod names;
mod news;
mod nothing;
mod pane;
mod removing;
mod rename;
mod split;
#[cfg(test)]
mod tests;
mod unstored;

use crate::{
    agents::Connect,
    commands::tabs as commands,
    desk::Desk,
    errors::foreign,
    grid::ShowMasked,
    parts::menu::OpenMenu,
    sources::{Edit, Found, Start, StartEvent},
    strings::tabs as text,
};
use agents::{Asking, Seen};
use bar::BarEvent;
use cover::Covers;
use forms::{FormId, OpenForm};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Window,
    component::{menu::ShowContextMenu, v_flex},
};
use list::{List, ListEvent};
use marks::{Mark, Unseen};
use names::Name;
use news::News;
use nothing::{Nothing, NothingEvent};
use pane::Pane;
use removing::Removing;
use split::Half;
use std::{
    collections::{BTreeMap, HashMap},
    time::SystemTime,
};
use tandem_core::{
    Command, Event, Layout, RelationRef, Reply, Run, RunLimits, RunTarget, Side, SourceId, Tab,
    TabId, TabText, Timestamp, Workspace,
};
use tandem_runtime::StatementWish;
use unstored::Unstored;

/// What can be on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// Before there is a source.
    Start,
    /// There are sources and no tab.
    Nothing,
    Tab(TabId),
    /// A form for a source. It is no tab of the workspace and stands behind them all.
    Form(FormId),
}

/// The open tabs on the screen.
pub struct Tabs {
    desk: Entity<Desk>,
    found: Entity<Found>,
    start: Entity<Start>,
    nothing: Entity<Nothing>,
    halves: [Half; 2],
    /// Of the line between them.
    divider: FocusHandle,
    news: Entity<News>,
    /// Only of tabs that were seen or have run since the start. An editor is not free, and there can be sixty tabs.
    panes: BTreeMap<TabId, Entity<Pane>>,
    forms: Vec<OpenForm>,
    last_form: FormId,
    /// The last page for an agent. It can still wait for the first call when its tab is closed.
    connecting: Option<Entity<Connect>>,
    covers: Covers,
    removing: Removing,
    asking: Option<Asking>,
    seen_by_agents: Seen,
    unstored: Unstored,
    list: Option<OpenList>,
    menu: Option<OpenMenu>,
    names: HashMap<TabId, Name>,
    unseen: Unseen,
    /// The tab of each source that was on top last.
    last_on: BTreeMap<SourceId, TabId>,
    /// The source that was worked with last.
    last: Option<SourceId>,
    _events: [Subscription; 3],
}

struct OpenList {
    list: Entity<List>,
    side: Side,
    /// What had the focus before.
    before: Option<FocusHandle>,
    _events: Subscription,
}

impl Tabs {
    pub fn new(desk: Entity<Desk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let found = cx.new(|cx| Found::new(desk.clone(), cx));
        let start = cx.new(|cx| Start::new(desk.clone(), found.clone(), cx));
        let this = cx.weak_entity();
        let nothing = cx.new(|cx| Nothing::new(desk.clone(), this, cx));
        let halves = [Side::Left, Side::Right].map(|side| Half::new(side, window, cx));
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
        ];
        let mut tabs = Self {
            desk,
            found,
            start,
            nothing,
            halves,
            divider: cx.focus_handle().tab_stop(true).tab_index(2),
            news: cx.new(|_| News::default()),
            panes: BTreeMap::new(),
            forms: Vec::new(),
            last_form: FormId::default(),
            connecting: None,
            covers: Covers::default(),
            removing: Removing::default(),
            asking: None,
            seen_by_agents: Seen::new(cx),
            unstored: Unstored::default(),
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

    /// Of the side that the person works on.
    fn top(&self, cx: &App) -> Place {
        self.top_of(self.side(cx), cx)
    }

    /// The tab that the person has before them. `None` if that is something else, such as a form.
    pub(crate) fn seen(&self, cx: &App) -> Option<TabId> {
        match self.top(cx) {
            Place::Tab(tab) => Some(tab),
            Place::Form(_) | Place::Start | Place::Nothing => None,
        }
    }

    fn top_of(&self, side: Side, cx: &App) -> Place {
        if let Some(form) = self.form_on_top(side, cx) {
            return Place::Form(form);
        }
        let workspace = self.desk.read(cx).workspace();
        match workspace.layout().on_top(side) {
            Some(tab) => Place::Tab(tab),
            None if workspace.sources().next().is_some() => Place::Nothing,
            None => Place::Start,
        }
    }

    /// The tab that is seen now. `None` on a form and while none is open.
    pub fn on_top(&self, cx: &App) -> Option<TabId> {
        match self.top(cx) {
            Place::Tab(tab) => Some(tab),
            Place::Start | Place::Nothing | Place::Form(_) => None,
        }
    }

    /// Whether what is seen now is a source that is not saved yet.
    pub fn shows_unsaved_source(&self, cx: &App) -> bool {
        match self.top(cx) {
            Place::Form(form) => self.is_new_source(form, cx),
            Place::Start | Place::Nothing | Place::Tab(_) => false,
        }
    }

    /// Whether that is the page on which an agent is connected.
    pub(crate) fn connects_agent(&self, cx: &App) -> bool {
        match self.top(cx) {
            Place::Form(form) => self.page(form).is_some_and(OpenForm::is_for_agent),
            Place::Start | Place::Nothing | Place::Tab(_) => false,
        }
    }

    /// The source that what is on top belongs to.
    pub fn chosen(&self, cx: &App) -> Option<SourceId> {
        match self.top(cx) {
            Place::Start | Place::Nothing => None,
            Place::Tab(tab) => Some(self.desk.read(cx).workspace().tab(tab)?.source),
            Place::Form(form) => self.source_of(form, cx),
        }
    }

    /// What is seen now, on one side or on both.
    fn tops(&self, cx: &App) -> Vec<Place> {
        let sides = self.sides(cx).iter();
        sides.map(|side| self.top_of(*side, cx)).collect()
    }

    /// Everything in the bar of this side, in its order.
    fn places(&self, side: Side, cx: &App) -> Vec<Place> {
        let workspace = self.desk.read(cx).workspace();
        let tabs = workspace.tabs().iter().filter(|tab| tab.side == side);
        let tabs = tabs.map(|tab| Place::Tab(tab.id));
        let forms = self.places_of_forms(side, cx);
        let start = workspace.tabs().is_empty() && workspace.sources().next().is_none();
        let start = start.then_some(Place::Start);
        start.into_iter().chain(tabs).chain(forms).collect()
    }

    // ------------------------------------------------------------ following the workspace

    fn on_event(&mut self, event: &Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::TabOpened(_)
            | Event::TabClosed(_)
            // The name of a source is on its tabs.
            | Event::SourceAdded(_)
            | Event::SourceChanged(_) => self.follow(window, cx),
            Event::SourceRemoved(source) => {
                let had_focus = self.drop_forms_of(*source, window, cx);
                self.follow(window, cx);
                if had_focus {
                    self.rest(window, cx);
                }
            }
            Event::LayoutChanged => {
                self.follow(window, cx);
                // Somebody has brought up a tab on the other side, and the person goes there.
                if self.focus_is_on_the_other_side(window, cx) {
                    self.take_focus(window, cx);
                }
            }
            Event::TabChanged(tab) => {
                let workspace = self.desk.read(cx).workspace();
                if workspace.tab(*tab).is_some_and(|tab| tab.run.is_none()) {
                    self.unseen.forget(*tab);
                }
                self.follow(window, cx);
            }
            Event::TabEdited { tab, .. } => self.follow_text(*tab, cx),
            Event::RunChanged { tab, .. } => self.follow_run(*tab, window, cx),
            Event::CatalogChanged(_) | Event::StorageChanged
                | Event::AgentsChanged => {}
        }
    }

    /// Makes of the workspace what is here. Nothing happens when it is called once more. Somebody can have brought another
    /// tab up in another way than here, and then the focus goes there instead of staying where nobody sees it.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tops = self.tops(cx);
        let mut went = self.focus_went_with_a_side(window, cx);
        let mut is_elsewhere = false;
        let workspace = self.desk.read(cx).workspace();
        self.names = names::of_open(workspace);
        self.unseen.keep(|tab| workspace.tab(tab).is_some());
        self.last_on.retain(|source, tab| {
            let tab = workspace.tab(*tab);
            tab.is_some_and(|tab| tab.source == *source)
        });
        self.panes.retain(|tab, pane| {
            let is_open = workspace.tab(*tab).is_some();
            // Before its view goes, because afterwards nobody can ask.
            if !tops.contains(&Place::Tab(*tab)) && pane.read(cx).has_focus(window, cx) {
                went |= !is_open;
                is_elsewhere = is_open;
            }
            is_open
        });
        self.look_at_top(window, cx);
        self.follow_questions(window, cx);
        self.follow_unstored(window, cx);
        self.follow_seen(window, cx);
        if is_elsewhere {
            self.take_focus(window, cx);
        } else if went {
            self.rest(window, cx);
        }
        cx.notify();
    }

    /// What follows from a tab being on top, however it got there.
    fn look_at_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tops = self.tops(cx);
        for place in &tops {
            if let Place::Tab(top) = *place {
                self.unseen.see(top);
                self.pane(top, window, cx);
            }
        }
        for (tab, pane) in &self.panes {
            let is_seen = tops.contains(&Place::Tab(*tab));
            pane.update(cx, |pane, cx| pane.be_seen(is_seen, cx));
        }
        let Place::Tab(top) = self.top(cx) else {
            return;
        };
        let source = self.desk.read(cx).workspace().tab(top);
        if let Some(source) = source.map(|tab| tab.source) {
            self.last_on.insert(source, top);
            self.last = Some(source);
        }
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
        let seen = self.tops(cx).contains(&Place::Tab(tab));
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
        cx.subscribe_in(&pane, window, |tabs, _, ShowMasked(source), window, cx| {
            tabs.show_masked(*source, window, cx)
        })
        // Ends with the pane.
        .detach();
        self.panes.insert(tab, pane.clone());
        pane
    }

    // ------------------------------------------------------------ what the person does

    fn on_bar(
        &mut self,
        side: Side,
        event: &BarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            BarEvent::Go(place) => self.turn_to(*place, window, cx),
            BarEvent::Walk(place) => {
                self.bring_up(*place, window, cx);
                let bar = self.half(side).bar.clone();
                bar.update(cx, |bar, cx| bar.take_focus(*place, window, cx));
            }
            BarEvent::Close(place) => self.close(*place, window, cx),
            BarEvent::New => {
                self.look_at(side, cx);
                self.new_tab(window, cx);
            }
            BarEvent::Menu(tab, at) => self.open_menu(*tab, *at, window, cx),
            BarEvent::Rename(tab) => self.rename(*tab, window.focused(cx), window, cx),
            BarEvent::Named(tab, title) => self.name(*tab, title.clone(), cx),
            BarEvent::Dropped(tab, before) => self.put(*tab, side, *before, cx),
            BarEvent::List => {
                self.look_at(side, cx);
                self.turn_list(window, cx);
            }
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
            .on_action(on::<commands::ToOtherSide>(tabs, |tabs, window, cx| {
                if let Place::Tab(tab) = tabs.meant(window, cx) {
                    tabs.move_over(tab, window, cx);
                }
            }))
            .on_action(on::<commands::OtherSide>(tabs, Self::go_to_other_side))
            .on_action({
                let tabs = tabs.clone();
                move |Edit(source): &Edit, window, cx| {
                    tabs.update(cx, |tabs, cx| {
                        tabs.end_rename(window, cx);
                        tabs.edit(*source, window, cx);
                    });
                }
            })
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
        let bar = self.in_bar(window, cx);
        let side = bar.map_or_else(|| self.side(cx), |(side, _)| side);
        let below = self.half(side).bar.read(cx).below(Place::Tab(tab));
        self.open_menu(tab, below, window, cx);
        true
    }

    /// The tab that has the focus in a bar, else the one on top.
    fn meant(&self, window: &Window, cx: &App) -> Place {
        let in_bar = self.in_bar(window, cx).map(|(_, place)| place);
        in_bar.unwrap_or_else(|| self.top(cx))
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
        let workspace = self.desk.read(cx).workspace();
        let form = |id| {
            let mut sides = [Side::Left, Side::Right].into_iter();
            sides.find(|side| self.places_of_forms(*side, cx).contains(&Place::Form(id)))
        };
        let side = match place {
            Place::Tab(id) => workspace.tab(id).map(|tab| tab.side),
            Place::Form(id) => form(id),
            Place::Start | Place::Nothing => Some(Side::Left),
        };
        let Some(side) = side else {
            return;
        };
        self.remember_field(side, window, cx);
        self.bring_form_up(side, place, cx);
        self.desk.update(cx, |desk, cx| {
            let bring = |layout: &mut Layout| {
                layout.focused = side;
                if let Place::Tab(id) = place {
                    match side {
                        Side::Left => layout.left = Some(id),
                        Side::Right => layout.right = Some(id),
                    }
                }
            };
            desk.change_layout(bring, cx);
        });
        self.look_at_top(window, cx);
        cx.notify();
    }

    pub(crate) fn take_focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle(cx).focus(window, cx);
    }

    /// For what has gone with the focus. What is on top gets it, and there something on which a second Enter does nothing.
    pub(crate) fn rest(&self, window: &mut Window, cx: &mut App) {
        let top = self.top(cx);
        if let Some((_, question)) = self.question_at(top, cx) {
            return question.around.focus(window, cx);
        }
        let pane = |tab| self.panes.get(&tab).map(|pane| pane.read(cx).resting(cx));
        let to = match top {
            Place::Form(form) => return self.rest_in_form(form, window, cx),
            Place::Tab(top) => pane(top),
            Place::Nothing | Place::Start => None,
        };
        let to = to.unwrap_or_else(|| match top {
            Place::Start => self.start.focus_handle(cx),
            _ => self.nothing.read(cx).around(),
        });
        to.focus(window, cx);
    }

    /// Goes that many tabs further on this side, and from the last one to the first.
    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let places = self.places(self.side(cx), cx);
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

    /// Closes it, or asks first if something in it would be lost for good.
    fn close(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if let Place::Form(form) = place
            && self.ask_to_close(form, window, cx)
        {
            return;
        }
        let in_bar = self.in_bar(window, cx).is_some();
        self.close_now(place, in_bar, window, cx);
    }

    /// `in_bar` is whether somebody walks along the bar with the keys.
    fn close_now(
        &mut self,
        place: Place,
        in_bar: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let top = self.top(cx);
        match place {
            Place::Tab(tab) => {
                let command = Command::CloseTab { tab };
                let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
                // The only refusal is that it is closed.
                if sent.is_err() {
                    return;
                }
            }
            Place::Form(form) => self.forms.retain(|open| open.id() != form),
            Place::Start | Place::Nothing => return,
        }
        self.follow(window, cx);
        let now = self.top(cx);
        match now {
            // Whoever closes one after the other with the keys stays where they are.
            Place::Tab(_) | Place::Form(_) if in_bar => {
                let bar = self.half(self.side(cx)).bar.clone();
                bar.update(cx, |bar, cx| bar.take_focus(now, window, cx));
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
        self.half(tab.side).bar.clone().update(cx, |bar, cx| {
            bar.rename(tab.id, name, own, before, window, cx);
        });
        cx.notify();
    }

    fn end_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for side in [Side::Left, Side::Right] {
            let bar = self.half(side).bar.clone();
            let named = bar.update(cx, |bar, cx| bar.end_rename(window, cx));
            if let Some((tab, title)) = named {
                self.name(tab, title, cx);
            }
        }
    }

    /// Moves a tab to this side, behind so many others, or to its end if there are fewer.
    fn put(&mut self, tab: TabId, side: Side, index: usize, cx: &mut Context<Self>) {
        let command = Command::MoveTab { tab, side, index };
        // Refused only if the tab is closed.
        let _ = self.desk.update(cx, |desk, cx| desk.send(command, cx));
    }

    /// Moves a tab one place. At the end it stays.
    fn shift(&mut self, place: Place, by: isize, cx: &mut Context<Self>) {
        let Place::Tab(tab) = place else {
            return;
        };
        let workspace = self.desk.read(cx).workspace();
        let Some(side) = workspace.tab(tab).map(|tab| tab.side) else {
            return;
        };
        let mut beside = workspace.tabs().iter().filter(|open| open.side == side);
        let at = beside.position(|open| open.id == tab);
        if let Some(to) = at.and_then(|at| at.checked_add_signed(by)) {
            self.put(tab, side, to, cx);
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
                let sides = tabs.sides(cx).iter();
                let mut bars = sides.map(|side| tabs.half(*side).bar.read(cx));
                if !bars.any(|bar| bar.is_list_button(*at)) {
                    tabs.leave_list(window, cx);
                }
            }
        });
        list.focus_handle(cx).focus(window, cx);
        self.list = Some(OpenList {
            list,
            side: self.side(cx),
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
        let before = open.before.filter(|before| before.is_rendered(window));
        match before.filter(|_| has_it) {
            Some(before) => before.focus(window, cx),
            None if has_it || window.focused(cx).is_none() => self.take_focus(window, cx),
            None => {}
        }
        cx.notify();
    }
}

impl Focusable for Tabs {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if let Some((_, question)) = self.question_at(self.top(cx), cx) {
            return question.first;
        }
        let top = match self.top(cx) {
            Place::Tab(top) => self.panes.get(&top).map(|pane| pane.focus_handle(cx)),
            Place::Form(form) => self.page(form).map(|form| form.focus_handle(cx)),
            Place::Nothing => None,
            Place::Start => Some(self.start.focus_handle(cx)),
        };
        // `follow` makes a pane for every tab that comes to the top.
        top.unwrap_or_else(|| self.nothing.focus_handle(cx))
    }
}

impl Render for Tabs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.draw(window, cx))
            .child(self.news.clone())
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

/// What a tab is called in the words of another one.
pub(crate) fn name(tab: TabId, workspace: &Workspace) -> Option<String> {
    Some(names::of(workspace.tab(tab)?, workspace))
}

/// The same for a source. Nothing tells two of one name apart, here as in the sidebar.
pub(crate) fn source_in_words(source: SourceId, workspace: &Workspace) -> Option<String> {
    let mut unreadable = workspace.unreadable_sources().iter();
    let name = workspace.source(source).map(|one| &one.name);
    let name = name.or_else(|| Some(&unreadable.find(|one| one.id == source)?.name))?;
    Some(text::quoted(&foreign::name(name)))
}

/// The same in a sentence, where nobody may take it for another one. The tab may be closed.
pub(crate) fn in_words(tab: &Tab, workspace: &Workspace) -> String {
    match names::of_open(workspace).remove(&tab.id) {
        Some(Name {
            text: name,
            source: Some(source),
            ..
        }) => text::on_source(&name, &source),
        Some(name) => text::quoted(&name.text),
        None => text::which_is_closed(&names::of(tab, workspace)),
    }
}

fn newest_run(workspace: &Workspace, tab: TabId) -> Option<&std::sync::Arc<Run>> {
    workspace.run(workspace.tab(tab)?.run?)
}

/// How long ago that was. Zero if the clock was set back since.
pub(crate) fn ago(then: Timestamp) -> std::time::Duration {
    Timestamp::from(SystemTime::now()).since(then)
}
