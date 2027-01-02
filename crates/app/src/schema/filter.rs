//! What the field above the tree finds.

use super::{
    Tree,
    key::{Key, Turned},
    message::{Act, Button, Message},
    rows::{self, Row, What},
    system,
};
use crate::{
    errors::foreign,
    strings::{
        form::Words,
        schema::{self as text, OfSystem},
    },
    tabs::ago,
};
use gpui_kit::{
    AnyWindowHandle, AppContext, Context, Entity, Focusable, SharedString, Subscription, Task,
    Window,
    component::input::{InputEvent, InputState},
};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tandem_core::Source;
use tandem_runtime::{CatalogScope, Found, FoundIn, WhyNot};

/// How long nobody types before a screen reader says what was found.
const PAUSE: Duration = Duration::from_millis(700);

pub(super) struct Filter {
    pub field: Entity<InputState>,
    typed: SharedString,
    /// The last answer. `None` before the first one, and then the tree is as it was.
    pub found: Option<Vec<Found>>,
    pub turned: Turned,
    /// What was selected before it began.
    before: Option<Key>,
    /// The person has gone to another row since the last letter.
    pub moved: bool,
    /// What was typed last has no answer yet.
    early: Option<Early>,
    /// The search that is under way. Dropping it ends it.
    search: Option<Task<()>>,
    /// Something was read while it was under way.
    once_more: bool,
    pause: Option<Task<()>>,
    _events: [Subscription; 2],
}

/// Keys that came before the answer. They mean its rows, and not those that are still there: whoever types a name and
/// presses Enter at once would open another table.
#[derive(Default)]
pub(super) struct Early {
    steps: Vec<isize>,
    enters: Option<AnyWindowHandle>,
}

impl Filter {
    /// Whether anything was typed that could be a name.
    fn has_words(&self) -> bool {
        !self.typed.trim().is_empty()
    }
}

/// What the filter did not look into.
#[derive(Default)]
struct NotRead {
    own: Unread,
    /// Those of PostgreSQL itself, if anybody means them.
    of_system: Unread,
    /// Others of those were read.
    some_of_system: bool,
    /// Those that somebody means and the role may not look into, each with the names of its sources.
    closed: BTreeMap<String, Vec<String>>,
    /// Sources of which not even the schemas are known.
    sources: usize,
    under_way: bool,
}

/// Schemas that can be read.
#[derive(Default)]
struct Unread {
    /// The names as they are shown.
    names: Vec<String>,
    read: Vec<(Arc<Source>, CatalogScope)>,
}

impl Tree {
    /// Whether the rows are what was found, and not the whole tree.
    pub(super) fn is_filtering(&self) -> bool {
        self.found().is_some()
    }

    pub(super) fn found(&self) -> Option<&[Found]> {
        let filter = self.filter.as_ref()?;
        filter.found.as_deref().filter(|_| filter.has_words())
    }

    pub(super) fn open_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter.is_some() {
            return;
        }
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(text::FILTER));
        let events = [
            cx.subscribe_in(
                &field,
                window,
                |tree, field, event, window, cx| match event {
                    // The input method takes this one, and the next one is for us.
                    InputEvent::PressEnter { .. } if field.read(cx).is_composing() => {}
                    InputEvent::PressEnter { .. } => tree.enter(window, cx),
                    InputEvent::Change | InputEvent::Focus | InputEvent::Blur => {}
                },
            ),
            // The field tells of no change while a word is being composed, and Unikey composes until the word ends.
            cx.observe(&field, |tree: &mut Self, field, cx| {
                let typed = field.read(cx).value();
                if let Some(filter) = &mut tree.filter
                    && filter.typed != typed
                {
                    filter.typed = typed;
                    tree.typed(cx);
                }
            }),
        ];
        self.filter = Some(Filter {
            field,
            typed: SharedString::default(),
            found: None,
            turned: Turned::default(),
            before: self.selected_key(),
            moved: false,
            early: None,
            search: None,
            once_more: false,
            pause: None,
            _events: events,
        });
        cx.notify();
    }

    /// Opens the field if it is not there, and goes into it.
    pub fn filter_by_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_field(window, cx);
        if let Some(filter) = &self.filter {
            filter.field.update(cx, |field, cx| field.focus(window, cx));
        }
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        let Some(filter) = &mut self.filter else {
            return;
        };
        filter.turned = Turned::default();
        filter.moved = false;
        filter.pause = None;
        // Dropped before the next one is asked for.
        filter.search = None;
        filter.once_more = false;
        filter.early = filter.has_words().then(Early::default);
        if !filter.has_words() {
            filter.found = None;
            let before = filter.before.clone();
            self.rebuild(cx);
            self.select_key(before.as_ref(), cx);
            return;
        }
        self.search(true, cx);
    }

    /// Looks once more, because something was read since.
    pub(super) fn search_again(&mut self, cx: &mut Context<Self>) {
        let Some(filter) = &mut self.filter else {
            return;
        };
        if filter.search.is_some() {
            filter.once_more = true;
        } else if filter.has_words() {
            self.search(false, cx);
        }
    }

    fn search(&mut self, typed: bool, cx: &mut Context<Self>) {
        let sources: Vec<_> = self.branches.iter().map(|one| one.source.clone()).collect();
        let catalogs = self.desk.read(cx).runtime().catalogs().clone();
        let Some(filter) = &mut self.filter else {
            return;
        };
        let found = catalogs.search(&sources, &filter.typed);
        filter.search = Some(cx.spawn(async move |tree, cx| {
            let found = found.await;
            // The only error is that the window is gone.
            let _ = tree.update(cx, |tree, cx| tree.take_found(found, typed, cx));
        }));
    }

    fn take_found(&mut self, mut found: Vec<Found>, typed: bool, cx: &mut Context<Self>) {
        let Some(filter) = &mut self.filter else {
            return;
        };
        let turned = &self.turned;
        system::leave_out(&mut found, &filter.typed, |source| turned.system(source));
        filter.found = Some(found);
        filter.search = None;
        let once_more = std::mem::take(&mut filter.once_more);
        let early = filter.early.take().filter(|_| !filter.moved);
        // Nothing was found until somebody read another schema. The tree may have chosen a row since, but not the person.
        let moved = filter.moved;
        let has_hit = self.rows.iter().any(is_hit);
        let was_on_none = !moved || matches!(self.selected_key(), None | Some(Key::Nothing));
        self.rebuild(cx);
        if let Some(early) = early {
            self.select_first_hit(cx);
            self.catch_up(early, cx);
        } else if !has_hit && was_on_none && self.rows.iter().any(is_hit) {
            self.select_first_hit(cx);
        }
        if typed {
            self.say_found_later(cx);
        }
        if once_more {
            self.search(false, cx);
        }
    }

    /// Whether these keys have to wait.
    pub(super) fn is_early(&mut self, add: impl FnOnce(&mut Early)) -> bool {
        let filter = self.filter.as_mut();
        // A row that somebody has gone to with the mouse is meant, whatever is found.
        let early = filter.filter(|it| !it.moved);
        early.and_then(|it| it.early.as_mut()).map(add).is_some()
    }

    fn catch_up(&mut self, early: Early, cx: &mut Context<Self>) {
        for by in early.steps {
            self.step(by, cx);
        }
        let Some(window) = early.enters else {
            return;
        };
        let tree = cx.weak_entity();
        cx.defer(move |cx| {
            // Without the window or the tree nobody waits any more.
            let _ = window.update(cx, |_, window, cx| {
                tree.update(cx, |tree, cx| {
                    if tree.has_focus(window, cx) {
                        tree.enter(window, cx);
                    }
                })
            });
        });
    }

    fn select_first_hit(&mut self, cx: &mut Context<Self>) {
        let first = self.rows.iter().position(is_hit);
        self.place.list.scroll_to(gpui_kit::ListOffset::default());
        self.select(first, cx);
    }

    fn say_found_later(&mut self, cx: &mut Context<Self>) {
        let pause = cx.spawn(async move |tree, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = tree.update(cx, |tree, cx| {
                if let Some(words) = tree.say_found() {
                    tree.tell(words, false, cx);
                }
            });
        });
        if let Some(filter) = &mut self.filter {
            filter.pause = Some(pause);
        }
    }

    fn say_found(&self) -> Option<String> {
        self.found()?;
        let all = self.searched().map(FoundIn::count).sum();
        let own: usize = self.searched().map(|one| one.own.len()).sum();
        Some(match all {
            0 => {
                let (what, then) = self.nothing_called();
                format!("{what}. {then}")
            }
            all => text::says::found(all, all - own),
        })
    }

    /// Takes the filter away, and the field too. Whoever has gone to a row with it stays there.
    pub(super) fn close_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(filter) = &self.filter else {
            return;
        };
        let had_focus = filter.field.focus_handle(cx).is_focused(window);
        let mut goes_into = None;
        let goes_to = match (filter.moved, self.selected) {
            (true, Some(at)) => {
                let way = rows::way_to(&self.rows, at);
                let key = self.rows.get(at).map(Row::key);
                let mut group = None;
                for key in way {
                    match &key {
                        Key::Group(_) => group = Some(key),
                        _ => self.turned.set(&key, true),
                    }
                }
                goes_into = group;
                key
            }
            _ => None,
        };
        let before = filter.before.clone();
        self.filter = None;
        if let Some(Key::Group(group)) = goes_into {
            self.change_folds(|folded| folded.retain(|one| one.key() != group), cx);
        }
        self.rebuild(cx);
        // What was selected last may have been the sentence that nothing was found.
        let goes_to = goes_to.filter(|key| self.at(key).is_some()).or(before);
        self.select_key(goes_to.as_ref(), cx);
        if had_focus {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    // ------------------------------------------------------------ what it did not find

    fn not_read(&self) -> NotRead {
        let mut all = NotRead::default();
        let typed = self.filter.as_ref().map_or("", |filter| &filter.typed);
        for found in self.found().unwrap_or_default() {
            let Some(branch) = self.branch(found.source) else {
                continue;
            };
            match found.not_listed {
                Some(WhyNot::UnderWay) => all.under_way = true,
                Some(_) => all.sources += 1,
                None => {}
            }
            for unread in &found.not_read {
                all.under_way |= unread.why == WhyNot::UnderWay;
                // The row of this one is folded away in another.
                if unread.why == WhyNot::NoAccess && system::is_meant(&unread.schema, typed) {
                    let sources = all.closed.entry(foreign::name(&unread.schema)).or_default();
                    sources.push(foreign::name(&branch.source.name));
                }
                // Of one without access its row says so.
                if !system::is_offered(&unread.why) {
                    continue;
                }
                let of = match unread.is_system {
                    true => &mut all.of_system,
                    false => &mut all.own,
                };
                let scope = CatalogScope::Schema(unread.schema.clone());
                of.names.push(foreign::name(&unread.schema));
                of.read.push((branch.source.clone(), scope));
            }
        }
        all.some_of_system = self.searched().any(|one| one.is_system);
        all
    }

    /// Every schema that the filter looked into.
    fn searched(&self) -> impl Iterator<Item = &FoundIn> {
        let found = self.found().into_iter().flatten();
        found.flat_map(|found| &found.schemas)
    }

    /// Whether the functions or the types of a schema are missing in what was searched.
    fn lacks_a_part(&self) -> bool {
        let mut schemas = self.searched().map(|one| &one.schema);
        schemas.any(|one| one.functions.is_err() || one.types.is_err())
    }

    /// The age of what was searched and is the oldest.
    fn age(&self) -> Option<Duration> {
        let schemas = self.searched().filter_map(|one| one.at);
        schemas.min().map(ago)
    }

    pub(super) fn foot_of_filter(&self) -> Option<super::foot::Foot> {
        let found_any = self
            .rows
            .iter()
            .all(|row| !matches!(row.what, What::Message(Key::Nothing, _)));
        // The words in the place of the rows say the same.
        if !found_any {
            return None;
        }
        let not_read = self.not_read();
        let mut foot = super::foot::Foot::default();
        if not_read.under_way {
            foot.text.push(text::BEING_READ.into());
        }
        if self.lacks_a_part() {
            foot.text.push(text::PART_NOT_SEARCHED.into());
        }
        let closed = not_read.closed.iter();
        let closed = closed.map(|(schema, sources)| text::closed_not_searched(schema, sources));
        foot.text.extend(closed.map(SharedString::from));
        let own = &not_read.own.names;
        let own = (!own.is_empty() || not_read.sources > 0)
            .then(|| text::not_searched(own, not_read.sources));
        let of_system = not_read.of_system();
        let of_system = of_system.map(|them| text::of_system_not_searched(&them));
        let missing: Vec<_> = own.into_iter().chain(of_system).collect();
        if !missing.is_empty() {
            foot.text
                .extend(missing.into_iter().map(SharedString::from));
            foot.buttons.extend(not_read.buttons());
        } else if let (Some(age), false) = (self.age(), not_read.under_way) {
            foot.text.push(text::age(age).into());
            let searched = self.found().into_iter().flatten();
            let searched = searched.filter(|found| !found.schemas.is_empty());
            let sources = searched.filter_map(|found| self.branch(found.source));
            let all = sources.map(|branch| branch.source.clone()).collect();
            foot.buttons
                .push(Button::new(text::READ_AGAIN, Act::ReadAll(all)));
        }
        (!foot.text.is_empty()).then_some(foot)
    }

    fn nothing_called(&self) -> Words {
        let not_read = self.not_read();
        let looked = self.searched().map(|one| foreign::name(&one.schema.name));
        let typed = self.filter.as_ref().map(|filter| filter.typed.trim());
        let (what, mut then) = text::nothing_called(
            &foreign::name(typed.unwrap_or_default()),
            &looked.collect::<Vec<_>>(),
            self.age(),
            &not_read.own.names,
            not_read.sources,
        );
        if let Some(them) = not_read.of_system() {
            then = format!("{then} {}", text::of_system_not_read(&them));
        }
        for (schema, sources) in &not_read.closed {
            then = format!("{then} {}", text::closed(schema, sources));
        }
        (what, then)
    }

    /// In the place of the rows.
    pub(super) fn nothing_found(&self) -> Message {
        let (title, then) = self.nothing_called();
        let mut texts = vec![SharedString::from(then)];
        let not_read = self.not_read();
        if not_read.under_way {
            texts.push(text::BEING_READ.into());
        }
        if self.lacks_a_part() {
            texts.push(text::PART_NOT_SEARCHED.into());
        }
        let clear = Button::new(text::CLEAR, Act::ClearFilter);
        Message {
            title: title.into(),
            text: texts,
            buttons: std::iter::once(clear).chain(not_read.buttons()).collect(),
        }
    }
}

fn is_hit(row: &Row) -> bool {
    matches!(
        row.what,
        What::Relation(..) | What::Function(..) | What::Type(..) | What::Extension(..)
    )
}

impl NotRead {
    fn of_system(&self) -> Option<OfSystem> {
        let (first, others) = self.of_system.names.split_first()?;
        Some(match others.iter().all(|other| other == first) {
            true => OfSystem::One(first.clone()),
            false if self.some_of_system => OfSystem::Some,
            false => OfSystem::All,
        })
    }

    fn buttons(self) -> impl Iterator<Item = Button> {
        let of_system = self.of_system().map(|them| text::read_of_system(&them));
        let own = self.own;
        let own = (!own.names.is_empty()).then(|| (text::read_too(&own.names), own.read));
        let of_system = of_system.map(|label| (label, self.of_system.read));
        let all = own.into_iter().chain(of_system);
        all.map(|(label, read)| Button::new(label, Act::Read(read)))
    }
}

impl Early {
    pub fn step(&mut self, by: isize) {
        // After Enter nobody goes on, and whoever presses it twice means it once.
        if self.enters.is_none() {
            self.steps.push(by);
        }
    }

    pub fn enter(&mut self, window: &Window) {
        self.enters = Some(window.window_handle());
    }
}
