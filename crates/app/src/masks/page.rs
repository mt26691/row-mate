//! The page of one source: which columns are masked and why, which ones the human has unmasked, and every other one, so
//! that somebody can mask it.
//!
//! A source can have thousands of tables. So the rows are made and looked through on another thread, only those that are
//! seen are drawn, and there is one place for the keyboard in the list, with the arrow keys inside of it.

use super::{
    Known,
    known::{Input, Row, Rows, Which},
    words,
};
use crate::{
    agents::refusal,
    desk::Desk,
    errors::foreign,
    parts::{find, hidden::written_out, rest::Keys},
    strings::{form::Words, masks as text},
};
use gpui_kit::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollStrategy,
    SharedString, Subscription, Task, UniformListScrollHandle, Window,
    component::input::{InputEvent, InputState},
};
use std::{mem, sync::Arc, time::Duration};
use tandem_core::{AgentMode, ColumnRef, Command, Event, MaskWish, RunError, Source, SourceId};
use tandem_runtime::{CatalogScope, CatalogView, Reading};

/// How long nobody types before a screen reader says what was found.
const PAUSE: Duration = Duration::from_millis(700);
/// How often the words about a time are looked at again.
pub(super) const SLOWLY: Duration = Duration::from_secs(30);

pub(crate) struct Page {
    pub(super) desk: Entity<Desk>,
    pub(super) source: SourceId,
    pub(super) field: Entity<InputState>,
    pub(super) typed: SharedString,
    pub(super) which: Which,
    /// Around the choices.
    pub(super) choices: FocusHandle,
    /// What the rows are of. `None` before the first ones are there.
    pub(super) shown: Option<Which>,
    /// What `found` was looked for with.
    looked_for: SharedString,
    pub(super) rows: Arc<Rows>,
    /// The places in `rows` of those that have what was typed.
    pub(super) found: Vec<usize>,
    /// Something has changed since the rows were made.
    is_stale: bool,
    /// Making them. It is never given up, or a schema that arrives would end each one before it is done.
    work: Option<Task<()>>,
    once_more: bool,
    /// The place in `found` that the keys are for.
    pub(super) at: usize,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) list: FocusHandle,
    pub(super) keys: Keys,
    pub(super) around: FocusHandle,
    /// Somebody has pressed "Try again", and the columns are being read since.
    pub(super) tries_again: bool,
    /// The same for the schemas that could not be read.
    pub(super) reads_again: bool,
    /// Why nothing came of a button.
    pub(super) problem: Option<Words>,
    /// What a screen reader says, and its number: an id that is new makes it read.
    pub(super) told: (usize, SharedString),
    pause: Option<Task<()>>,
    /// Draws the page again, as long as somebody sees it.
    pub(super) clock: Option<Task<()>>,
    _events: [Subscription; 6],
}

pub(crate) enum PageEvent {
    /// The human wants agents to get this one, and has to be asked.
    Unmask(ColumnRef),
    /// Agents do not see the source, and should.
    LetIn,
}

impl EventEmitter<PageEvent> for Page {}

/// How far the schemas are read.
#[derive(Default)]
pub(super) struct Progress {
    pub done: usize,
    /// `None` while not even their names are known.
    pub all: Option<usize>,
    pub failed: Vec<String>,
    /// The role of the source may not look into these.
    pub no_access: Vec<String>,
    /// Why there is no list of them.
    pub list_failed: bool,
}

impl Progress {
    fn of(view: &CatalogView) -> Self {
        let Some(list) = &view.schemas.known else {
            return Self {
                list_failed: matches!(view.schemas.reading, Reading::Failed(_)),
                ..Self::default()
            };
        };
        let mut so_far = Self::default();
        let mut all = 0;
        for schema in list.content.schemas.iter().filter(|one| !one.is_system) {
            let name = written_out(&schema.name);
            if schema.no_access.is_some() {
                so_far.no_access.push(name);
                continue;
            }
            all += 1;
            match view.contents.get(&schema.name) {
                Some(one) if one.known.is_some() => so_far.done += 1,
                Some(one) if matches!(one.reading, Reading::Failed(_)) => so_far.failed.push(name),
                _ => {}
            }
        }
        so_far.all = Some(all);
        so_far
    }

    pub fn is_under_way(&self) -> bool {
        !self.list_failed
            && self
                .all
                .is_none_or(|all| self.done + self.failed.len() < all)
    }
}

impl Page {
    pub fn new(
        desk: Entity<Desk>,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(text::FILTER));
        let list = cx.focus_handle().tab_stop(true);
        let events = [
            cx.subscribe(&desk, |page: &mut Self, _, event, cx| {
                page.on_event(event, cx)
            }),
            cx.subscribe_in(
                &field,
                window,
                |page: &mut Self, field, event, window, cx| match event {
                    // The input method takes this one, and the next one is for us.
                    InputEvent::PressEnter { .. } if field.read(cx).is_composing() => {}
                    // Nobody has looked for anything. This can be a second Enter for the button that led here.
                    InputEvent::PressEnter { .. } if page.typed.trim().is_empty() => {}
                    // Not at once to what the first row does: the rows can still be those from before the last letter.
                    InputEvent::PressEnter { .. } => page.go_to_list(window, cx),
                    InputEvent::Change | InputEvent::Focus | InputEvent::Blur => {}
                },
            ),
            // The field tells of no change while a word is being composed, and Unikey composes until the word ends.
            cx.observe(&field, |page: &mut Self, field, cx| {
                let typed = field.read(cx).value();
                if typed != page.typed {
                    page.typed = typed;
                    page.look(cx);
                    page.tell_later(cx);
                }
            }),
            // A button goes with what it has done, and its note can be over by itself.
            cx.on_focus_lost(window, |page: &mut Self, window, cx| {
                let near = window.focus_lost_restore_target(cx);
                if near.is_some_and(|near| page.around.contains(&near, window)) {
                    page.rest(window, cx);
                }
            }),
            cx.on_focus_in(&list, window, |page: &mut Self, _, cx| {
                page.keys.come();
                cx.notify();
            }),
            cx.on_blur(&list, window, |page: &mut Self, _, cx| {
                page.keys = Keys::Away;
                cx.notify();
            }),
        ];
        let mut page = Self {
            desk,
            source,
            field,
            typed: SharedString::default(),
            which: Which::Masked,
            choices: cx.focus_handle(),
            shown: None,
            looked_for: SharedString::default(),
            rows: Arc::default(),
            found: Vec::new(),
            is_stale: true,
            work: None,
            once_more: false,
            at: 0,
            scroll: UniformListScrollHandle::new(),
            list,
            keys: Keys::default(),
            around: cx.focus_handle(),
            tries_again: false,
            reads_again: false,
            problem: None,
            told: (0, SharedString::default()),
            pause: None,
            clock: None,
            _events: events,
        };
        page.check_if_old(cx);
        page.look(cx);
        page
    }

    /// While agents do not see the source, nobody looks whether its columns change. So a list from then can be of another
    /// day.
    fn check_if_old(&mut self, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let masked = workspace.masked_columns(self.source);
        let is_known = masked.is_some_and(|masked| masked.known().is_some());
        let is_being_read = masked.is_some_and(|masked| masked.is_being_read());
        let has_failed = masked.is_some_and(|masked| masked.error().is_some());
        let is_off = workspace.agent_mode(self.source) == AgentMode::Off;
        if !is_being_read && !has_failed && (is_off || !is_known) {
            self.check_again(cx);
        }
    }

    pub(super) fn check_again(&mut self, cx: &mut Context<Self>) {
        self.tries_again = self.error(cx).is_some();
        // Refused only if the source goes.
        let command = Command::FindMasked {
            source: self.source,
        };
        let _ = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        if self.which.needs_every_column()
            && let Some(source) = self.its_source(cx)
        {
            self.desk
                .read(cx)
                .runtime()
                .catalogs()
                .read_all_again(&source);
        }
        self.look_again(cx);
    }

    pub(super) fn its_source(&self, cx: &Context<Self>) -> Option<Arc<Source>> {
        self.desk.read(cx).workspace().source(self.source).cloned()
    }

    /// Why the last search for masked columns found nothing.
    pub(super) fn error<'a>(&self, cx: &'a Context<Self>) -> Option<&'a RunError> {
        let workspace = self.desk.read(cx).workspace();
        workspace.masked_columns(self.source)?.error()
    }

    pub(super) fn is_being_read(&self, cx: &Context<Self>) -> bool {
        let workspace = self.desk.read(cx).workspace();
        let masked = workspace.masked_columns(self.source);
        masked.is_some_and(|masked| masked.is_being_read())
    }

    pub(super) fn known(&self, cx: &Context<Self>) -> Known {
        Known::of(self.source, self.desk.read(cx).workspace())
    }

    pub(super) fn progress(&self, cx: &Context<Self>) -> Option<Progress> {
        let source = self
            .its_source(cx)
            .filter(|_| self.which.needs_every_column())?;
        let view = self.desk.read(cx).runtime().catalogs().view(&source);
        Some(Progress::of(&view))
    }

    fn on_event(&mut self, event: &Event, cx: &mut Context<Self>) {
        match event {
            Event::SourceChanged(source) if *source == self.source => self.look_again(cx),
            Event::CatalogChanged(source)
                if *source == self.source && self.which.needs_every_column() =>
            {
                self.open_schemas(cx);
                self.look_again(cx);
            }
            Event::AgentsChanged => cx.notify(),
            _ => {}
        }
    }

    // ------------------------------------------------------------ the rows

    /// Something is known now that the rows do not have.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        self.tries_again &= self.is_being_read(cx);
        self.reads_again &= self.progress(cx).is_some_and(|now| now.is_under_way());
        if self.known(cx).list.is_some() && self.problem == self.not_yet(cx) {
            self.problem = None;
        }
        self.is_stale = true;
        self.look(cx);
    }

    /// Makes the rows, if something has changed, and looks through them for what was typed.
    fn look(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.work.is_some() {
            self.once_more = true;
            return;
        }
        let input = mem::take(&mut self.is_stale).then(|| self.input(cx));
        let (before, which) = (self.rows.clone(), self.which);
        let typed = self.typed.clone();
        let words = find::words(&typed);
        let work = cx.background_executor().spawn(async move {
            let rows = input.map_or(before, |input| Arc::new(input.rows()));
            let found = rows.all.iter().enumerate();
            let found = found.filter(|(_, row)| row.has(&words)).map(|(at, _)| at);
            let found: Vec<_> = found.collect();
            (rows, found)
        });
        self.work = Some(cx.spawn(async move |page, cx| {
            let (rows, found) = work.await;
            // The only error is that the page is gone.
            let _ = page.update(cx, |page, cx| page.take((which, typed), rows, found, cx));
        }));
    }

    fn take(
        &mut self,
        (which, typed): (Which, SharedString),
        rows: Arc<Rows>,
        found: Vec<usize>,
        cx: &mut Context<Self>,
    ) {
        self.work = None;
        let before = self.chosen().map(|row| row.column.clone());
        let is_same = self.shown == Some(which) && self.looked_for == typed;
        let rows_before = mem::replace(&mut self.rows, rows);
        self.found = found;
        self.shown = Some(which);
        self.looked_for = typed;
        // To free tens of thousands of names takes longer than a frame.
        cx.background_executor()
            .spawn(async move { drop(rows_before) })
            .detach();
        let found = self.found.iter().filter_map(|at| self.rows.all.get(*at));
        let before = before.filter(|_| is_same);
        let same = before.as_ref().and_then(|before| {
            let mut found = found.map(|row| &row.column);
            found.position(|column| column == before)
        });
        if before.is_some() && same.is_none() {
            self.keys.lose_row();
        }
        self.at = match is_same {
            // Its row can be gone, because it was masked or unmasked. Then the next one is there.
            true => same
                .unwrap_or(self.at)
                .min(self.found.len().saturating_sub(1)),
            false => 0,
        };
        if !is_same {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        if mem::take(&mut self.once_more) {
            self.look(cx);
        }
        cx.notify();
    }

    fn input(&self, cx: &Context<Self>) -> Input {
        let source = self
            .its_source(cx)
            .filter(|_| self.which.needs_every_column());
        let view = source.map(|source| self.desk.read(cx).runtime().catalogs().view(&source));
        let schemas = view.iter().flat_map(|view| {
            let schemas = view.contents.values().filter_map(|one| one.known.as_ref());
            schemas.map(|known| known.content.clone())
        });
        Input {
            known: self.known(cx),
            which: self.which,
            schemas: schemas.collect(),
        }
    }

    /// Nothing is read by itself. Whoever wants to see every column wants every schema read.
    fn open_schemas(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.its_source(cx) else {
            return;
        };
        let catalogs = self.desk.read(cx).runtime().catalogs().clone();
        let view = catalogs.view(&source);
        let Some(list) = &view.schemas.known else {
            return catalogs.open(&source, CatalogScope::Schemas);
        };
        let schemas = list.content.schemas.iter();
        for schema in schemas.filter(|one| !one.is_system && one.no_access.is_none()) {
            let was_asked = view
                .contents
                .get(&schema.name)
                .is_some_and(|one| one.known.is_some() || !matches!(one.reading, Reading::Idle));
            if !was_asked {
                catalogs.open(&source, CatalogScope::Schema(schema.name.clone()));
            }
        }
    }

    /// For those that could not be read.
    pub(super) fn read_failed_again(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = self.its_source(cx) {
            let catalogs = self.desk.read(cx).runtime().catalogs();
            let view = catalogs.view(&source);
            let failed = view.contents.iter();
            let failed = failed.filter(|(_, one)| matches!(one.reading, Reading::Failed(_)));
            for (schema, _) in failed {
                catalogs.read_again(&source, CatalogScope::Schema(schema.clone()));
            }
            if matches!(view.schemas.reading, Reading::Failed(_)) {
                catalogs.read_again(&source, CatalogScope::Schemas);
            }
        }
        self.reads_again = true;
        self.look_again(cx);
    }

    // ------------------------------------------------------------ what the person does

    pub(super) fn choose(&mut self, which: Which, cx: &mut Context<Self>) {
        if self.which == which {
            return;
        }
        self.which = which;
        self.problem = None;
        if which.needs_every_column() {
            self.open_schemas(cx);
        }
        self.look_again(cx);
        self.tell_later(cx);
    }

    /// The way to a column that is not masked.
    pub(super) fn mask_another(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(Which::All, cx);
        self.field.update(cx, |field, cx| field.focus(window, cx));
    }

    /// Somebody wants to do something with the chosen row.
    pub(super) fn hold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keys = Keys::Row;
        self.list.focus(window, cx);
    }

    pub(super) fn go_to_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hold(window, cx);
        self.say_row(cx);
        cx.notify();
    }

    /// For what has gone with the focus. The list is what every button here is about, and an arrow key goes on there.
    pub(crate) fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.found.is_empty() {
            true => self.around.focus(window, cx),
            false => {
                self.keys = Keys::Nobody;
                self.list.focus(window, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn row(&self, at: usize) -> Option<&Row> {
        self.rows.all.get(*self.found.get(at)?)
    }

    fn chosen(&self) -> Option<&Row> {
        self.row(self.at)
    }

    pub(super) fn step_to(&mut self, at: usize, cx: &mut Context<Self>) {
        self.keys = Keys::Row;
        self.at = at.min(self.found.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.at, ScrollStrategy::Nearest);
        self.say_row(cx);
        cx.notify();
    }

    /// What the button of this row does.
    pub(super) fn act(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(row) = self.row(at) else {
            return;
        };
        let (column, is_masked) = (row.column.clone(), row.is_masked());
        self.at = at;
        self.problem = None;
        if is_masked && self.known(cx).list.is_none() {
            self.problem = self.not_yet(cx);
        } else if is_masked {
            cx.emit(PageEvent::Unmask(column));
        } else {
            // Nobody has to be asked before something is hidden.
            let name = words::column(&column);
            let masks = vec![(column, MaskWish::Mask)];
            if self.wish(masks, Vec::new(), cx) {
                self.tell(text::is_masked_now(&name), cx);
            }
        }
        cx.notify();
    }

    fn not_yet(&self, cx: &Context<Self>) -> Option<Words> {
        let source = self.its_source(cx)?;
        Some(text::not_yet(&foreign::name(&source.name)))
    }

    /// The human has seen the columns of the new tables and wants the rest as it is.
    pub(super) fn leave_rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Only those that stood there: another one can have come in this moment.
        let seen = self.rows.new.clone();
        if self.wish(Vec::new(), seen, cx) {
            self.choose(Which::Masked, cx);
            // Its button is gone.
            self.rest(window, cx);
        }
    }

    fn wish(
        &mut self,
        columns: Vec<(ColumnRef, MaskWish)>,
        seen: Vec<u32>,
        cx: &mut Context<Self>,
    ) -> bool {
        let command = Command::SetMasks {
            source: self.source,
            columns,
            seen,
        };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        self.problem = sent.as_ref().err().map(refusal);
        sent.is_ok()
    }

    // ------------------------------------------------------------ for a screen reader

    fn tell(&mut self, words: String, cx: &mut Context<Self>) {
        self.pause = None;
        self.told = (self.told.0 + 1, words.into());
        cx.notify();
    }

    fn say_row(&mut self, cx: &mut Context<Self>) {
        let is_checked = self.known(cx).list.is_some();
        if let Some(words) = self.chosen().map(|row| row.read_out(is_checked)) {
            self.tell(words, cx);
        }
    }

    fn tell_later(&mut self, cx: &mut Context<Self>) {
        self.pause = Some(cx.spawn(async move |page, cx| {
            cx.background_executor().timer(PAUSE).await;
            // The only error is that the page is gone.
            let _ = page.update(cx, |page, cx| {
                let words = text::found(page.found.len(), page.rows.all.len());
                page.tell(words, cx);
            });
        }));
    }
}

impl Focusable for Page {
    fn focus_handle(&self, cx: &gpui_kit::App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}
