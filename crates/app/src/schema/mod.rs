//! What the sources contain: schemas, tables, and all that belongs to them, as the tree in the sidebar.
//!
//! What is known comes from `Runtime::catalogs`, and nothing is asked while drawing. Every change makes the list of
//! rows anew, and then the row under the hand of the person stays where it is.
//!
//! | File | |
//! | --- | --- |
//! | `key` | which row is meant, and which ones are unfolded |
//! | `rows` | the rows, made out of what is known or was found |
//! | `message` | words and buttons in the place of what is missing |
//! | `place` | where the rows are, and which ones stay at the top |
//! | `draw` | one row |
//! | `says` | what it says at its end, to a screen reader, in the tooltip and to the clipboard |
//! | `filter` | what was typed, and what was found |
//! | `system` | when the filter looks into the schemas of PostgreSQL itself |
//! | `typing` | letters that are typed in the tree and not in the field |
//! | `foot` | what stands below the tree |
//! | `group` | groups of sources: their names, their menu, and how what was done is undone |
//! | `drag` | a source on its way to another group |

mod drag;
mod draw;
mod filter;
mod foot;
mod group;
mod key;
mod message;
mod place;
pub(crate) mod rows;
mod says;
pub(crate) mod system;
#[cfg(test)]
mod tests;
mod typing;

use crate::{
    commands::{
        schema::{self as commands, CopyName, Open},
        sources::{Group, Remove, UNDO, Undo},
        tabs::{self as tab_commands, New},
    },
    desk::Desk,
    errors::foreign,
    groups,
    parts::{
        self,
        menu::{OpenMenu, entry, with_end},
        rest::{Back, Keys},
    },
    sidebar,
    strings::{ESC, schema as text},
    tabs::{Tabs, ago},
    theme::{self, tokens},
};
use drag::{Dragged, Held};
use draw::{Look, Stuck};
use filter::Filter;
use foot::Going;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ClickEvent, ClipboardItem, Context, DragMoveEvent,
    ElementInputHandler, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseMoveEvent, ParentElement, Pixels, Point, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, TestSupportExt, Window,
    assets::IconName,
    canvas,
    component::{
        input::{Escape, MoveDown, MoveUp},
        live_region::LiveRegion,
        menu::{PopupMenuItem, ShowContextMenu},
        scroll::ScrollableElement,
        v_flex,
    },
    div, list, point,
    prelude::FluentBuilder,
    px, size,
};
use group::{Choosing, Done, Rename};
pub(crate) use key::Key;
use key::{Thing, Turned};
use message::{Act, Button};
use place::{Place, ROW};
use rows::{Branch, Mark, Row, What};
use std::{cell::RefCell, collections::HashMap, mem, sync::Arc, time::Duration};
use tandem_core::{AgentMode, Event, GroupName, Source, SourceId};
use tandem_runtime::{CatalogScope, Reading};

/// With less than that, words go that the icon says too.
const NARROW: Pixels = px(240.);
/// How long a button says that it has copied.
const COPIED_FOR: Duration = Duration::from_secs(2);
/// The ages that stand on the screen are in minutes.
const MINUTE: Duration = Duration::from_secs(60);

/// What `sidebar` uses too, for the menu of a source, is visible there.
pub(crate) struct Tree {
    pub desk: Entity<Desk>,
    pub tabs: Entity<Tabs>,
    branches: Vec<Branch>,
    /// How many stored sources this version does not understand.
    unusable: usize,
    /// What is unfolded while nothing is filtered.
    turned: Turned,
    filter: Option<Filter>,
    rows: Vec<Row>,
    selected: Option<usize>,
    place: Place,
    pub focus: FocusHandle,
    keys: Keys,
    /// Of the buttons in messages and at the foot.
    buttons: RefCell<HashMap<SharedString, FocusHandle>>,
    /// Where the mouse is over the rows, counted from their upper end.
    mouse: Option<Pixels>,
    /// The person uses the keys here, and not the mouse.
    by_key: bool,
    /// The selected row has to be seen as soon as it is known how much room there is.
    reveal: bool,
    narrow: bool,
    pub menu: Option<OpenMenu>,
    /// The source in whose part of the tree the menu was opened last, or the group.
    pub menu_of: Option<Key>,
    /// The group that is getting another name.
    rename: Option<Rename>,
    /// The source that is getting another group.
    choosing: Option<Choosing>,
    held: Option<Held>,
    /// What was done to the groups last, and can still be undone.
    done: Option<Done>,
    /// What the person has asked for here and has not come yet.
    asked: Vec<(SourceId, Option<String>)>,
    /// What a screen reader says, whether at once, and its number: a region whose id is new is read.
    told: (usize, SharedString, bool),
    /// Somebody has run something since the window is open.
    has_run: bool,
    going: Going,
    copied: Option<Task<()>>,
    /// The source of the tab on top.
    chosen: Option<SourceId>,
    _clock: Task<()>,
    _events: [Subscription; 5],
}

impl Tree {
    pub fn new(
        desk: Entity<Desk>,
        tabs: Entity<Tabs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let events = [
            cx.subscribe_in(&desk, window, |tree, _, event, window, cx| match event {
                Event::CatalogChanged(source) => tree.look_at(*source, cx),
                Event::SourceAdded(_) | Event::SourceChanged(_) | Event::SourceRemoved(_) => {
                    tree.follow_removals(cx);
                    tree.follow_groups(window, cx);
                    tree.look_at_all(cx);
                }
                Event::LayoutChanged => tree.follow_folds(cx),
                // Which source is chosen changes with some of them, and the tabs say so.
                Event::TabOpened(_)
                | Event::TabChanged(_)
                | Event::TabClosed(_)
                | Event::TabEdited { .. }
                | Event::AgentsChanged
                | Event::StorageChanged => {}
                Event::RunChanged { .. } => {
                    if !mem::replace(&mut tree.has_run, true) {
                        cx.notify();
                    }
                }
            }),
            cx.observe_in(&tabs, window, |tree, _, window, cx| {
                tree.follow_tabs(window, cx)
            }),
            // Both come at the end of a frame, and until it is over nothing can ask for the next one.
            cx.on_focus_in(&focus, window, |tree, _, cx| {
                tree.keys.come();
                let tree = cx.entity();
                cx.defer(move |cx| tree.update(cx, |tree, cx| tree.select_something(cx)));
            }),
            cx.on_blur(&focus, window, |tree, _, cx| {
                tree.keys = Keys::Away;
                let tree = cx.entity();
                cx.defer(move |cx| tree.update(cx, |_, cx| cx.notify()));
            }),
            cx.on_focus_lost(window, |tree, window, cx| {
                let mut buttons = tree.buttons.get_mut().values();
                // The message that it stood in has gone, or is scrolled away.
                if buttons.any(|button| button.is_focused(window)) {
                    tree.rest(window, cx);
                }
                tree.lost_the_name(window, cx);
            }),
        ];
        let clock = cx.spawn(async move |tree, cx| {
            loop {
                cx.background_executor().timer(MINUTE).await;
                // The only error is that the window is gone.
                if tree.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        let mut tree = Self {
            desk,
            tabs,
            branches: Vec::new(),
            unusable: 0,
            turned: Turned::default(),
            filter: None,
            rows: Vec::new(),
            selected: None,
            place: Place::new(),
            focus,
            keys: Keys::default(),
            buttons: RefCell::default(),
            mouse: None,
            by_key: false,
            reveal: false,
            narrow: false,
            menu: None,
            menu_of: None,
            rename: None,
            choosing: None,
            held: None,
            done: None,
            asked: Vec::new(),
            told: (0, SharedString::default(), false),
            has_run: false,
            going: Going::default(),
            copied: None,
            chosen: None,
            _clock: clock,
            _events: events,
        };
        tree.look_at_all(cx);
        tree.follow_tabs(window, cx);
        tree
    }

    fn branch(&self, source: SourceId) -> Option<&Branch> {
        self.branches.iter().find(|one| one.source.id == source)
    }

    /// The source that a row stands below.
    fn branch_of(&self, row: &Row) -> Option<&Branch> {
        self.branch(row.source?)
    }

    // ------------------------------------------------------------ following what is known

    fn look_at_all(&mut self, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        let catalogs = desk.runtime().catalogs();
        let branch = |source: &Arc<Source>| Branch {
            source: source.clone(),
            view: catalogs.view(source),
            up: sidebar::mark::Mark::of(source.id, workspace),
            is_seen: workspace.agent_mode(source.id) > AgentMode::Off,
        };
        self.branches = groups::in_order(workspace).iter().map(branch).collect();
        self.turned.fold(&workspace.layout().folded);
        self.unusable = workspace.unreadable_sources().len();
        let branches = &self.branches;
        self.turned
            .keep(|source| branches.iter().any(|one| one.source.id == source));
        self.search_again(cx);
        self.rebuild(cx);
        self.say_what_came(cx);
    }

    fn look_at(&mut self, source: SourceId, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let catalogs = desk.runtime().catalogs();
        let mut branches = self.branches.iter_mut();
        let Some(branch) = branches.find(|one| one.source.id == source) else {
            return;
        };
        branch.view = catalogs.view(&branch.source);
        self.search_again(cx);
        self.rebuild(cx);
        self.say_what_came(cx);
    }

    /// Makes the rows anew. What the person looks at stays where it is.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let hold = self.held();
        self.rebuild_around(hold, cx);
    }

    /// `hold` are rows and where they are seen. The first one that is still there stays.
    fn rebuild_around(&mut self, hold: Vec<(Key, Pixels)>, cx: &mut Context<Self>) {
        let selected = self.selected;
        let way = selected.map(|at| self.way_up(at)).unwrap_or_default();
        let rows = match (&self.filter, self.found()) {
            (Some(filter), Some(found)) => {
                rows::found(&self.branches, found, &filter.turned, || {
                    self.nothing_found()
                })
            }
            _ => rows::all(&self.branches, self.unusable, &self.turned),
        };
        self.rows = rows;
        self.place.replace(&self.rows);
        if way.first().is_some_and(|key| self.at(key).is_none()) {
            self.keys.lose_row();
        }
        // What it stood in is there, if it has gone itself.
        let mut way = way.iter().filter_map(|key| self.at(key));
        self.selected = way
            .next()
            .or(selected.map(|at| at.min(self.rows.len().saturating_sub(1))))
            .filter(|at| *at < self.rows.len());
        let mut hold = hold.into_iter();
        let held = hold.find_map(|(key, y)| Some((self.at(&key)?, y)));
        if let Some((at, y)) = held {
            self.place.put(&self.rows, at, y);
        }
        cx.notify();
    }

    fn at(&self, key: &Key) -> Option<usize> {
        self.rows.iter().position(|row| row.is(key))
    }

    fn selected_key(&self) -> Option<Key> {
        Some(self.rows.get(self.selected?)?.key())
    }

    /// The row and all that it stands below, beginning with itself.
    fn way_up(&self, at: usize) -> Vec<Key> {
        let mut way = Vec::new();
        let mut next = Some(at);
        while let Some(row) = next.and_then(|at| self.rows.get(at)) {
            way.push(row.key());
            next = row.parent;
        }
        way
    }

    /// The rows that must not move, the most important first, and where they are.
    fn held(&self) -> Vec<(Key, Pixels)> {
        let room = self.place.room();
        let seen = |at: usize| {
            self.rows.get(at)?;
            let top = self.place.top_of(&self.rows, at);
            (top > -ROW && top < room).then_some((at, top))
        };
        let selected = self.selected.and_then(seen);
        let mouse = self.mouse.and_then(|y| self.place.row_at(&self.rows, y));
        let mouse = mouse.and_then(seen);
        let first = self.place.list.logical_scroll_top();
        // At the very top nothing has been scrolled, and new rows may come in above.
        let top = seen(first.item_ix);
        let hand = match self.by_key {
            true => [selected, mouse],
            false => [mouse, selected],
        };
        let all = hand.into_iter().chain([top]).flatten();
        all.map(|(at, top)| (self.rows[at].key(), top)).collect()
    }

    /// What has come of what the person asked for here.
    fn say_what_came(&mut self, cx: &mut Context<Self>) {
        let mut said = Vec::new();
        let branches = &self.branches;
        self.asked.retain(|(source, schema)| {
            let Some(branch) = branches.iter().find(|one| one.source.id == *source) else {
                return false;
            };
            let view = &branch.view;
            let name = foreign::name(&branch.source.name);
            match schema {
                None => match (&view.schemas.reading, &view.schemas.known) {
                    (Reading::UnderWay { .. }, _) => return true,
                    (Reading::Failed(_), _) => said.push((text::SCHEMA_FAILED.to_owned(), true)),
                    (Reading::Idle, Some(_)) => {
                        let schemas = branch.schemas().count();
                        said.push((text::says::read_source(&name, schemas), false));
                    }
                    (Reading::Idle, None) => {}
                },
                Some(schema) => {
                    let one = view.contents.get(schema);
                    match one.map(|one| (&one.reading, &one.known)) {
                        Some((Reading::UnderWay { .. }, _)) => return true,
                        Some((Reading::Failed(_), _)) => {
                            said.push((text::failed(&foreign::name(schema)), true));
                        }
                        Some((Reading::Idle, Some(known))) => {
                            said.push((says::was_read(&known.content), false));
                        }
                        // It was dropped since.
                        Some((Reading::Idle, None)) | None => {}
                    }
                }
            }
            false
        });
        let at_once = said.iter().any(|(_, at_once)| *at_once);
        if !said.is_empty() {
            let words: Vec<_> = said.into_iter().map(|(words, _)| words).collect();
            self.tell(words.join(". "), at_once, cx);
        }
    }

    fn tell(&mut self, words: String, at_once: bool, cx: &mut Context<Self>) {
        self.told = (self.told.0 + 1, words.into(), at_once);
        cx.notify();
    }

    // ------------------------------------------------------------ the selected row

    /// Selects the source of the tab on top, if the person has gone to one of another source.
    fn follow_tabs(&mut self, window: &Window, cx: &mut Context<Self>) {
        let chosen = self.tabs.read(cx).chosen(cx);
        if chosen == self.chosen {
            return;
        }
        self.chosen = chosen;
        let Some(chosen) = chosen.filter(|_| !self.has_focus(window, cx)) else {
            return;
        };
        let selected = self.selected.and_then(|at| self.rows.get(at));
        if selected.is_none_or(|row| row.source != Some(chosen)) {
            let at = self.row_for(chosen);
            self.select(at, cx);
        }
    }

    fn has_focus(&self, window: &Window, cx: &App) -> bool {
        let field = self.filter.as_ref().map(|filter| &filter.field);
        self.focus.is_focused(window)
            || field.is_some_and(|field| field.focus_handle(cx).is_focused(window))
    }

    /// For what has gone with the focus.
    pub fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.be_still(window);
        cx.notify();
    }

    /// If the rows have the focus now, they have it for something that has gone.
    fn be_still(&mut self, window: &Window) {
        if self.focus.is_focused(window) {
            self.keys = Keys::Nobody;
        }
    }

    /// Where the focus goes when a question about the selected row has its answer.
    pub fn back(&self, cx: &Context<Self>) -> Back {
        let tree = cx.weak_entity();
        Back::or(self.focus.clone(), move |window, cx| {
            // Otherwise the window is going.
            let _ = tree.update(cx, |tree, cx| tree.rest(window, cx));
        })
    }

    fn select(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        self.selected = at;
        self.reveal_selected();
        cx.notify();
    }

    fn select_key(&mut self, key: Option<&Key>, cx: &mut Context<Self>) {
        let at = key.and_then(|key| self.at(key));
        self.select(at, cx);
    }

    /// Whoever comes here with the keyboard has to be somewhere.
    fn select_something(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_none() && !self.rows.is_empty() {
            let chosen = self.chosen.and_then(|source| self.row_for(source));
            self.select(chosen.or(Some(0)), cx);
        }
    }

    fn reveal_selected(&mut self) {
        // Before the first frame nobody knows how much is seen.
        self.reveal = self.place.room() <= px(0.);
        if let Some(at) = self.selected.filter(|_| !self.reveal) {
            self.place.reveal(&self.rows, at);
        }
    }

    /// The person goes to another row.
    fn go(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(filter) = &mut self.filter {
            filter.moved = true;
        }
        let last = self.rows.len().saturating_sub(1);
        self.select((!self.rows.is_empty()).then_some(at.min(last)), cx);
    }

    // ------------------------------------------------------------ keys

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() || self.is_naming(window, cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            cx.stop_propagation();
            return self.leave(window, cx);
        }
        // Those of a button in here are its own.
        if !self.focus.is_focused(window) || self.rows.is_empty() {
            return;
        }
        self.by_key = true;
        let at = self.selected.unwrap_or(0);
        match key {
            // To the row that stands there now.
            "up" | "down" | "pageup" | "pagedown" if self.keys == Keys::Nobody => self.go(at, cx),
            "up" => self.go(at.saturating_sub(1), cx),
            "down" => self.go(at + 1, cx),
            "pageup" => self.go(at.saturating_sub(self.page()), cx),
            "pagedown" => self.go(at + self.page(), cx),
            "home" => self.go(0, cx),
            "end" => self.go(usize::MAX, cx),
            "right" => match self.rows[at].open {
                Some(false) => self.fold(at, cx),
                Some(true) => self.go(at + 1, cx),
                None => {}
            },
            "left" => match (self.rows[at].open, self.rows[at].parent) {
                (Some(true), _) => self.fold(at, cx),
                (_, Some(parent)) => self.go(parent, cx),
                (_, None) => {}
            },
            _ => return,
        }
        self.keys = Keys::Row;
        cx.stop_propagation();
    }

    /// From the field of the filter, which keeps the focus.
    fn step_from_field(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let field = self.filter.as_ref().map(|filter| filter.field.read(cx));
        // While something is composed, the keys belong to the input method.
        let Some(field) = field.filter(|field| !field.is_composing()) else {
            return;
        };
        if field.focus_handle(cx).is_focused(window) && !self.rows.is_empty() {
            cx.stop_propagation();
            if !self.is_early(|early| early.step(by)) {
                self.step(by, cx);
            }
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.by_key = true;
        let to = self.selected.map_or(0, |at| at.saturating_add_signed(by));
        self.go(to, cx);
    }

    /// Rows that are seen at once, without one that stays.
    fn page(&self) -> usize {
        ((self.place.room() / ROW) as usize)
            .saturating_sub(1)
            .max(1)
    }

    /// First it ends the filter and what the foot offers, and then it goes back to the tab.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_words = self.forget_done(cx);
        match self.filter.is_some() {
            true => {
                self.close_field(window, cx);
                self.focus.focus(window, cx);
            }
            false if had_words => self.focus.focus(window, cx),
            false => self.tabs.update(cx, |tabs, cx| tabs.take_focus(window, cx)),
        }
    }

    /// What Enter does on the selected row.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_early(|early| early.enter(window)) {
            return;
        }
        if let Some(at) = self.selected {
            self.open(at, window, cx);
        }
    }

    // ------------------------------------------------------------ the mouse

    /// Chooses the row that the person saw there, and says where it is by now. `None` if it has gone since.
    fn pressed(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) -> Option<usize> {
        self.by_key = false;
        self.focus.focus(window, cx);
        self.keys = Keys::Row;
        let at = self.at(key)?;
        self.go(at, cx);
        Some(at)
    }

    fn clicked(
        &mut self,
        key: &Key,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Between two clicks another row can come to where the mouse is.
        let again = event.click_count() == 2 && self.selected_key().as_ref() == Some(key);
        let Some(at) = self.pressed(key, window, cx) else {
            return;
        };
        let what = self.rows.get(at).map(|row| &row.what);
        let at_once = matches!(
            what,
            Some(What::Group(_) | What::Source(..) | What::Unusable(..))
        );
        if at_once || again {
            self.open(at, window, cx);
        }
    }

    // ------------------------------------------------------------ what a row does

    fn open(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(at) else {
            return;
        };
        if let (Some(source), Some(relation)) = (row.source, row.relation().cloned()) {
            self.tabs.update(cx, |tabs, cx| {
                tabs.open_table(source, &relation, window, cx);
            });
            return;
        }
        match &row.what {
            What::Source(_, Mark::Removing) => {}
            What::Source(source, _) => {
                let source = source.id;
                self.tabs
                    .update(cx, |tabs, cx| tabs.choose(source, window, cx));
            }
            What::Unusable(..) => {
                let back = Some(self.back(cx));
                self.tabs
                    .update(cx, |tabs, cx| tabs.show_unreadable(back, window, cx));
            }
            What::Message(_, message) => {
                if let Some(act) = message.buttons.first().map(|button| button.does.clone()) {
                    self.act(act, window, cx);
                }
            }
            _ => self.fold(at, cx),
        }
    }

    /// The focus returns to the row if the source stays.
    pub fn ask_to_remove(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let back = Some(self.back(cx));
        self.tabs.update(cx, |tabs, cx| {
            tabs.ask_to_remove(source, back, window, cx);
        });
    }

    /// Unfolds it, or folds it. The row stays where it is.
    fn fold(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(at) else {
            return;
        };
        let (key, Some(was_open)) = (row.key(), row.open) else {
            return;
        };
        let hold = (key.clone(), self.place.seen_at(&self.rows, at));
        if let (What::Group(group), false) = (&row.what, self.is_filtering()) {
            let name = group.name.clone();
            let change = |folded: &mut Vec<GroupName>| match was_open {
                true => folded.push(name),
                false => folded.retain(|one| !one.is_same(&name)),
            };
            self.desk.update(cx, |desk, cx| {
                desk.change_layout(|layout| change(&mut layout.folded), cx);
            });
            let folded = &self.desk.read(cx).workspace().layout().folded;
            self.turned.fold(folded);
        } else if self.is_filtering() {
            if let Some(filter) = &mut self.filter {
                filter.turned.turn(&key);
            }
        } else {
            self.turned.turn(&key);
            if !was_open {
                self.read_what_opened(&key, cx);
            }
        }
        self.rebuild_around(vec![hold], cx);
    }

    /// Nothing is read by itself, so this is where it begins.
    fn read_what_opened(&mut self, key: &Key, cx: &mut Context<Self>) {
        let (source, scope) = match key {
            Key::Source(source) => (*source, CatalogScope::Schemas),
            Key::In(source, schema, Thing::Schema) => {
                (*source, CatalogScope::Schema(schema.clone()))
            }
            _ => return,
        };
        let Some(branch) = self.branch(source) else {
            return;
        };
        let source = branch.source.clone();
        let catalogs = self.desk.read(cx).runtime().catalogs();
        catalogs.open(&source, scope.clone());
        self.has_asked(&source, scope, cx);
    }

    /// The view says that it is under way from the moment of the call.
    fn has_asked(&mut self, source: &Arc<Source>, scope: CatalogScope, cx: &mut Context<Self>) {
        let schema = match scope {
            CatalogScope::Schemas => None,
            CatalogScope::Schema(schema) => Some(schema),
            // Nothing in the tree asks for one alone before T2116, which also says what is to be heard then.
            CatalogScope::Relation { .. } => return,
        };
        let view = self.desk.read(cx).runtime().catalogs().view(source);
        let of_schema = schema.as_ref().and_then(|schema| view.contents.get(schema));
        let reads = match &schema {
            None => matches!(view.schemas.reading, Reading::UnderWay { .. }),
            Some(_) => of_schema.is_some_and(|one| matches!(one.reading, Reading::UnderWay { .. })),
        };
        let mut branches = self.branches.iter_mut();
        if let Some(branch) = branches.find(|one| one.source.id == source.id) {
            branch.view = view;
        }
        if !reads {
            return;
        }
        let name = schema.as_deref().map(foreign::name);
        let words = text::says::reading(name.as_deref(), &foreign::name(&source.name));
        let asked = (source.id, schema);
        if !self.asked.contains(&asked) {
            self.asked.push(asked);
        }
        self.tell(words, false, cx);
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let catalogs = self.desk.read(cx).runtime().catalogs().clone();
        match act {
            Act::Read(all) => {
                for (source, scope) in all {
                    catalogs.read_again(&source, scope.clone());
                    self.has_asked(&source, scope, cx);
                }
            }
            Act::ReadAll(sources) => {
                for source in sources {
                    catalogs.read_all_again(&source);
                    self.has_asked(&source, CatalogScope::Schemas, cx);
                }
            }
            Act::Connect(source) => {
                catalogs.open(&source, CatalogScope::Schemas);
                self.has_asked(&source, CatalogScope::Schemas, cx);
            }
            Act::ClearFilter => self.close_field(window, cx),
            Act::Undo => {
                self.undo(cx);
            }
            Act::Copy(words) => {
                cx.write_to_clipboard(ClipboardItem::new_string(words.to_string()));
                self.copied = Some(cx.spawn(async move |tree, cx| {
                    cx.background_executor().timer(COPIED_FOR).await;
                    let _ = tree.update(cx, |tree, cx| {
                        tree.copied = None;
                        cx.notify();
                    });
                }));
                self.tell(text::COPIED.to_owned(), false, cx);
                // The button stays, and so does the person.
                return;
            }
        }
        // The button may go with its message.
        self.rest(window, cx);
        self.rebuild(cx);
    }

    fn has_copied(&self) -> bool {
        self.copied.is_some()
    }

    fn copy_name(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected.and_then(|at| self.rows.get(at)) else {
            return;
        };
        let Some(branch) = self.branch_of(row) else {
            return;
        };
        let language = self.desk.read(cx).runtime().language(&branch.source.config);
        if let Some(name) = says::to_copy(row, &*language) {
            cx.write_to_clipboard(ClipboardItem::new_string(name));
            self.tell(text::says::NAME_COPIED.to_owned(), false, cx);
        }
    }

    // ------------------------------------------------------------ the menu of a row

    fn open_menu(
        &mut self,
        at: usize,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(row), this) = (self.rows.get(at), cx.weak_entity()) else {
            return;
        };
        if let What::Group(group) = &row.what {
            let group = group.clone();
            return self.open_group_menu(&group, position, window, cx);
        }
        let Some(branch) = self.branch_of(row) else {
            return;
        };
        let (source, schema) = (branch.source.id, row.schema().map(str::to_owned));
        if let What::Source(..) = row.what {
            return self.open_source_menu(source, position, window, cx);
        }
        let can_open = row.relation().is_some();
        let language = self.desk.read(cx).runtime().language(&branch.source.config);
        let can_copy = says::to_copy(row, &*language).is_some();
        let no_access = matches!(&row.what, What::Schema(schema) if schema.no_access.is_some());
        let name = row.name();
        let read = schema.filter(|_| !no_access);
        let read = read.and_then(|schema| self.read_again(source, Some(&schema), cx));
        if !can_copy && read.is_none() {
            return;
        }
        let item = |act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                // Otherwise the window is going.
                let _ = this.update(cx, |tree, cx| act(tree, window, cx));
            }
        };
        let open = entry(text::OPEN_ROWS, &commands::OPEN).on_click(item(Self::enter));
        let copy = entry(text::command::COPY_NAME, &commands::COPY_NAME)
            .on_click(item(|tree, _, cx| tree.copy_name(cx)));
        self.menu = Some(OpenMenu::open(
            Some(position),
            |tree: &mut Self| &mut tree.menu,
            |menu| {
                menu.min_w(px(222.))
                    .max_w(px(360.))
                    .accessibility_label(text::menu_of(&name))
                    .when(can_open, |menu| menu.item(open))
                    .when(can_copy, |menu| menu.item(copy))
                    .when(can_copy && read.is_some(), |menu| {
                        menu.item(PopupMenuItem::separator())
                    })
                    .when_some(read, |menu, read| menu.item(read))
            },
            window,
            cx,
        ));
        self.menu_of = Some(Key::Source(source));
        cx.notify();
    }

    /// The entry that reads the schema again, with the age of what is known. Without the name of one it is about all
    /// that was ever read.
    pub fn read_again(
        &self,
        source: SourceId,
        schema: Option<&str>,
        cx: &Context<Self>,
    ) -> Option<PopupMenuItem> {
        let (label, age, act, under_way) = read_entry(self.branch(source)?, schema);
        let tree = cx.weak_entity();
        let item = with_end(label, age.map(text::ago)).disabled(under_way);
        Some(item.on_click(move |_, window, cx| {
            // Otherwise the window is going.
            let _ = tree.update(cx, |tree, cx| tree.act(act.clone(), window, cx));
        }))
    }

    fn open_menu_by_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.selected else {
            return;
        };
        let below = self.below(at);
        self.open_menu(at, below, window, cx);
    }

    /// Where something opens that is about this row. It is seen from now on.
    fn below(&self, at: usize) -> Point<Pixels> {
        self.place.reveal(&self.rows, at);
        let rows = self.place.list.viewport_bounds();
        let height = self.rows.get(at).map_or(ROW, |row| self.place.height(row));
        let below = self.place.seen_at(&self.rows, at) + height;
        point(rows.left() + px(28.), rows.top() + below)
    }

    // ------------------------------------------------------------ for what is drawn

    /// Only what the row does not say already, which depends on how much of it there was room for.
    fn tip(&self, key: &Key, seen: &says::Seen) -> Vec<String> {
        let Some(at) = self.at(key) else {
            return Vec::new();
        };
        let row = &self.rows[at];
        let below = self.rows.get(at + 1);
        // It would lie over it.
        if below.is_some_and(|below| below.level > row.level && below.speaks()) {
            return Vec::new();
        }
        says::tip(row, self.branch_of(row), seen, self.is_filtering())
    }

    /// Those of a message or of the foot. `of` is its id.
    fn draw_buttons(&self, of: &str, buttons: &[Button], cx: &Context<Self>) -> Vec<AnyElement> {
        let draw = |(at, button): (usize, &Button)| {
            let id = SharedString::from(format!("{of}/{at}"));
            let mut handles = self.buttons.borrow_mut();
            let handle = handles
                .entry(id.clone())
                .or_insert_with(|| cx.focus_handle());
            let act = button.does.clone();
            let is_clear = matches!(act, Act::ClearFilter);
            let keys = matches!(act, Act::Undo).then(|| parts::keys(&UNDO));
            parts::button(id, button.label.clone())
                .track_focus(handle)
                .when(is_clear, |button| {
                    button.child(div().text_size(tokens::size::META).opacity(0.75).child(ESC))
                })
                .children(keys.flatten())
                .on_click(cx.listener(move |tree, _, window, cx| {
                    cx.stop_propagation();
                    tree.act(act.clone(), window, cx);
                }))
                .into_any_element()
        };
        buttons.iter().enumerate().map(draw).collect()
    }

    fn look(&self, at: usize, stuck: Option<Stuck>, window: &Window) -> Look {
        let selected = self.selected == Some(at);
        Look {
            selected,
            is_meant: selected && self.keys != Keys::Nobody,
            has_keys: selected
                && self.keys != Keys::Nobody
                && self.focus.is_focused(window)
                && window.last_input_was_keyboard(),
            narrow: self.narrow,
            filtering: self.is_filtering(),
            stuck,
        }
    }

    /// The rows that stay at the top. Which ones is known only when the list has its place, so this is called then.
    fn draw_stuck(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let stuck = self.place.stuck(&self.rows);
        let height = stuck.iter().map(|(_, y)| *y + ROW).reduce(Pixels::max)?;
        let palette = theme::palette(cx);
        // The innermost is the first, because it goes away under the others.
        let rows = stuck.iter().rev().map(|(at, y)| {
            let twice = self.place.list.bounds_for_item(*at).is_some();
            let look = self.look(*at, Some(Stuck { twice }), window);
            div()
                .absolute()
                .left_0()
                .top(*y)
                .w_full()
                .bg(palette.chrome)
                .child(self.draw_row(*at, look, cx))
        });
        let all = div()
            .relative()
            .occlude()
            .w_full()
            .h(height + px(1.))
            .overflow_hidden()
            .bg(palette.chrome)
            .border_b_1()
            .border_color(palette.line)
            .children(rows);
        Some(all.into_any_element())
    }

    /// Once the rows have their place.
    fn has_room(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let narrow = bounds.size.width < NARROW;
        if narrow == self.narrow && !self.reveal {
            return;
        }
        self.narrow = narrow;
        if mem::take(&mut self.reveal)
            && let Some(at) = self.selected
        {
            self.place.reveal(&self.rows, at);
        }
        // Nothing can ask for the next frame while this one is drawn.
        let tree = cx.weak_entity();
        window.on_next_frame(move |_, cx| {
            let _ = tree.update(cx, |_, cx| cx.notify());
        });
    }
}

type ReadEntry = (String, Option<Duration>, Act, bool);

/// Reads the schema again, or all that is known of the source.
fn read_entry(branch: &Branch, schema: Option<&str>) -> ReadEntry {
    let view = &branch.view;
    let Some(schema) = schema else {
        let list = &view.schemas;
        let age = list.known.as_ref().map(|known| ago(known.at));
        let reads = matches!(list.reading, Reading::UnderWay { .. });
        let act = Act::ReadAll(vec![branch.source.clone()]);
        let label = match age {
            Some(_) => text::READ_SCHEMA_AGAIN,
            None => text::READ_SCHEMA,
        };
        return (label.to_owned(), age, act, reads);
    };
    let one = view.contents.get(schema);
    let age = one.and_then(|one| Some(ago(one.known.as_ref()?.at)));
    let reads = one.is_some_and(|one| matches!(one.reading, Reading::UnderWay { .. }));
    let name = foreign::name(schema);
    let label = match age {
        Some(_) => text::read_again(&name),
        None => text::read(&name),
    };
    let scope = CatalogScope::Schema(schema.to_owned());
    let act = Act::Read(vec![(branch.source.clone(), scope)]);
    (label, age, act, reads)
}

impl Focusable for Tree {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Tree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let rows = list(
            self.place.list.clone(),
            cx.processor(|tree: &mut Self, at: usize, window, cx| {
                let look = tree.look(at, None, window);
                tree.draw_row(at, look, cx)
            }),
        );
        let (tree, typing) = (cx.entity(), cx.entity());
        let above = canvas(
            move |bounds, window, cx| {
                tree.update(cx, |tree, cx| {
                    tree.has_room(bounds, window, cx);
                    let mut stuck = tree.draw_stuck(window, cx)?;
                    let room = size(
                        AvailableSpace::Definite(bounds.size.width),
                        AvailableSpace::MinContent,
                    );
                    stuck.layout_as_root(room, window, cx);
                    stuck.prepaint_at(bounds.origin, window, cx);
                    Some(stuck)
                })
            },
            move |bounds, stuck, window, cx| {
                if let Some(mut stuck) = stuck {
                    stuck.paint(window, cx);
                }
                let focus = typing.read(cx).focus.clone();
                window.handle_input(&focus, ElementInputHandler::new(bounds, typing), cx);
            },
        );
        let tree = v_flex()
            .id("sources")
            .role(Role::Tree)
            .aria_label(text::TREE)
            .test_support()
            .key_context(commands::CONTEXT)
            .track_focus(&self.focus)
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .on_action(cx.listener(|tree, _: &Open, window, cx| {
                // On a button it presses that.
                match tree.focus.is_focused(window) {
                    true if tree.keys == Keys::Nobody => {}
                    true => tree.enter(window, cx),
                    false => cx.propagate(),
                }
            }))
            // As the menu of the source says: here, and not where the tab on top is.
            .on_action(cx.listener(|tree, _: &New, window, cx| {
                let row = tree.selected.and_then(|at| tree.rows.get(at));
                match row.and_then(|row| row.source) {
                    Some(source) => {
                        tree.tabs
                            .update(cx, |tabs, cx| tabs.open(source, window, cx));
                    }
                    None => cx.propagate(),
                }
            }))
            .on_action(cx.listener(|tree, _: &CopyName, _, cx| tree.copy_name(cx)))
            .on_action(cx.listener(|tree, _: &Remove, window, cx| {
                let row = tree.selected.and_then(|at| tree.rows.get(at));
                match row.map(|row| &row.what) {
                    Some(What::Source(source, _)) => tree.ask_to_remove(source.id, window, cx),
                    // Also on its tables, or a key that was meant for them would ask about the whole source.
                    _ => cx.propagate(),
                }
            }))
            .on_action(cx.listener(|tree, _: &Group, window, cx| {
                let row = tree.selected.and_then(|at| tree.rows.get(at));
                match row.map(|row| &row.what) {
                    Some(What::Source(_, Mark::Removing)) => {}
                    Some(What::Source(source, _)) => tree.choose_group(source.id, window, cx),
                    _ => cx.propagate(),
                }
            }))
            // On a group it means the group, and not the tab on top.
            .on_action(cx.listener(|tree, _: &tab_commands::Rename, window, cx| {
                match tree.selected_group() {
                    Some(group) => tree.rename_group(&group, window, cx),
                    None => cx.propagate(),
                }
            }))
            .on_action(cx.listener(|tree, _: &ShowContextMenu, window, cx| {
                tree.open_menu_by_key(window, cx);
            }))
            .on_mouse_move(cx.listener(|tree, event: &MouseMoveEvent, _, _| {
                let top = tree.place.list.viewport_bounds().top();
                tree.mouse = Some(event.position.y - top);
                tree.by_key = false;
            }))
            .on_hover(cx.listener(|tree, over: &bool, _, _| {
                if !over {
                    tree.mouse = None;
                }
            }))
            .on_drag_move(cx.listener(|tree, event: &DragMoveEvent<Dragged>, _, cx| {
                tree.drag_to(event.event.position, cx);
            }))
            .on_drop(cx.listener(|tree, dragged: &Dragged, _, cx| tree.drop_here(dragged.0, cx)))
            .children(self.draw_none(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(rows.size_full())
                    .child(above.absolute().top_0().left_0().size_full())
                    .vertical_scrollbar(&self.place.list),
            );
        let field = self.filter.as_ref().map(|filter| {
            div()
                .flex_none()
                .px(px(12.))
                .pt(px(2.))
                .pb(px(6.))
                .child(Styled::h(
                    parts::field(&filter.field, cx)
                        .id("schema-filter")
                        .aria_label(text::FILTER)
                        .prefix(parts::small(IconName::Search).text_color(palette.text_3))
                        .suffix(
                            parts::icon_button("schema-clear", IconName::Close, text::CLEAR)
                                .on_click(cx.listener(|tree, _, window, cx| {
                                    tree.leave(window, cx);
                                    // The button has gone too.
                                    tree.be_still(window);
                                })),
                        ),
                    px(26.),
                ))
        });
        let (number, told, at_once) = self.told.clone();
        v_flex()
            .id("schema")
            .size_full()
            .text_color(palette.text)
            .font_features(theme::no_ligatures())
            .on_key_down(cx.listener(Self::on_key))
            .capture_action(cx.listener(|tree, _: &MoveUp, window, cx| {
                tree.step_from_field(-1, window, cx);
            }))
            .capture_action(cx.listener(|tree, _: &MoveDown, window, cx| {
                tree.step_from_field(1, window, cx);
            }))
            .capture_action(cx.listener(|tree, _: &Escape, window, cx| {
                // The kit ends the composition with it, and nothing else should happen.
                let field = tree.filter.as_ref().map(|filter| &filter.field);
                let field = field.filter(|field| field.focus_handle(cx).is_focused(window));
                if field.is_some_and(|field| !field.read(cx).is_composing()) {
                    cx.stop_propagation();
                    tree.leave(window, cx);
                }
            }))
            .on_action(cx.listener(|tree, _: &Undo, window, cx| {
                match tree.undo(cx) {
                    true if tree.focus.is_focused(window) => {}
                    // The button that offered it may have had the focus.
                    true => tree.rest(window, cx),
                    false => cx.propagate(),
                }
            }))
            .children(field)
            .child(tree)
            .children(self.foot().map(|foot| self.draw_foot(&foot, cx)))
            .children(self.menu.as_ref().map(OpenMenu::draw))
            .children(self.draw_choosing())
            .when(number > 0, |tree| {
                let region = LiveRegion::new(("schema-told", number), told.clone());
                let region = match at_once {
                    true => region.assertive(),
                    false => region,
                };
                tree.child(
                    div()
                        .id("schema-told")
                        .aria_label(told)
                        .test_support()
                        .absolute()
                        .size_0()
                        .overflow_hidden()
                        .child(region),
                )
            })
    }
}
