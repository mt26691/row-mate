//! The lower half of a SQL tab: how far its newest run has come, and its rows.
//!
//! | File | |
//! | --- | --- |
//! | `value` | what a value looks like, and what a screen reader says for it |
//! | `time` | dates and times in words |
//! | `draw` | paints one value in its cell |
//! | `table` | the rows, in the kit's table |
//! | `widths` | how wide a column is at first |
//! | `scroll` | slow scrolling far down in a long result |
//! | `bar` | the bar above the rows, and what its button does |
//! | `gets` | what agents get of the rows: the word in the bar, its card, and the marks in the header |
//!
//! **Rows never seem to belong to another run.** [`Grid::follow`] is the only one that listens to the desk. It takes the
//! run and its rows in one go and gives both to the bar and the table, before anything is drawn. Rows that are still
//! there from an earlier run stand below a bar that says so.
//!
//! An error stands below the rows that had arrived, and above those of an earlier run. It takes as much room as it
//! needs, but leaves them a third of the pane. `Progress` draws it.

mod bar;
mod draw;
mod gets;
mod scroll;
mod table;
#[cfg(test)]
mod tests;
mod time;
mod value;
mod widths;

use crate::{
    desk::Desk,
    editor::{Asked, Editor, PlaceChanged, Progress},
    errors, parts,
    strings::{
        grid as words, password,
        progress::{self, Said},
    },
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use bar::{Bar, Place};
use gets::{Gets, GetsEvent};
use gpui_kit::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Subscription, TestSupportExt, Window,
    component::v_flex, div, prelude::FluentBuilder, px, relative,
};
use std::sync::Arc;
use table::{Seen, Table};
use tandem_core::{
    Command, Event, Extent, Run, RunEnd, RunId, RunState, Selection, SourceId, TabId, Workspace,
};
use tandem_runtime::ResultRows;

/// The two lines in the place of rows.
const EMPTY: (&str, &str) = ("rows-empty", "rows-empty-more");

pub struct Grid {
    desk: Entity<Desk>,
    tab: TabId,
    shown: Shown,
    /// Stands here while there are no rows, and below them if the run has failed.
    progress: Entity<Progress>,
    bar: Entity<Bar>,
    gets: Entity<Gets>,
    table: Entity<Table>,
    /// Around all of them. Has the focus while nothing else here can have it.
    around: FocusHandle,
    _events: [Subscription; 4],
}

/// The human wants to see which columns of this source are masked.
pub(crate) struct ShowMasked(pub SourceId);

impl EventEmitter<ShowMasked> for Grid {}

/// What fills the lower half.
#[derive(Clone, PartialEq, Eq)]
enum Shown {
    Progress,
    /// The bar, and the rows below it.
    Rows(RunId),
    /// What the newest run says, which has brought nothing, and below it the rows of this one before it.
    Before(RunId),
    /// The bar, and words in the place of the rows.
    Words(Said),
    /// Only words. There is nothing to count.
    Nothing(Said),
}

impl Shown {
    fn place(&self) -> Place {
        match self {
            Self::Progress => Place::Hidden,
            Self::Rows(_) | Self::Words(_) => Place::Above,
            Self::Before(run) => Place::AboveEarlier(*run),
            Self::Nothing(said) => Place::Alone(said.clone()),
        }
    }
}

impl Grid {
    pub fn new(
        desk: Entity<Desk>,
        editor: Entity<Editor>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let table = cx.new(|cx| Table::new(window, cx));
        let gets = cx.new(|cx| Gets::new(desk.clone(), editor.clone(), tab, window, cx));
        let events = [
            cx.subscribe_in(&desk, window, |grid, _, event, window, cx| match event {
                // On another source there is no run any more.
                Event::RunChanged { tab, .. } | Event::TabChanged(tab) if *tab == grid.tab => {
                    grid.follow(window, cx);
                }
                // Whether the rows are still those of the text.
                Event::TabEdited { tab, .. } if *tab == grid.tab => grid.follow_text(window, cx),
                // What agents may see, and which columns are masked.
                Event::SourceChanged(_) | Event::AgentsChanged => grid.follow_agents(window, cx),
                _ => {}
            }),
            // Whether their statement can run again.
            cx.subscribe_in(&editor, window, |grid, _, _: &PlaceChanged, window, cx| {
                grid.follow_text(window, cx);
            }),
            cx.subscribe_in(&gets, window, |grid, _, event, window, cx| match event {
                GetsEvent::Closed => grid.take_focus(window, cx),
                GetsEvent::ShowMasked(source) => cx.emit(ShowMasked(*source)),
            }),
            cx.subscribe(&table, |grid: &mut Self, _, seen, cx| grid.tell(seen, cx)),
        ];
        let mut grid = Self {
            shown: Shown::Progress,
            progress: cx.new(|cx| Progress::new(desk.clone(), editor.clone(), tab, window, cx)),
            bar: cx.new(|cx| Bar::new(desk.clone(), editor, gets.clone(), tab, cx)),
            gets,
            table,
            around: cx.focus_handle(),
            desk,
            tab,
            _events: events,
        };
        grid.follow(window, cx);
        grid
    }

    /// Takes over what the newest run is now, also while this tab is hidden.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        let results = desk.runtime().results();
        let mut run = newest_run(workspace, self.tab).cloned();
        let (mut shown, mut rows) = match run.as_deref() {
            Some(run) => look(run, results.rows(run.id)),
            None => (Shown::Progress, None),
        };
        if shown == Shown::Progress
            && let Some(before) = workspace.rows_before(self.tab)
            && let (Shown::Rows(id), earlier) = look(before, results.rows(before.id))
        {
            (run, shown, rows) = (Some(before.clone()), Shown::Before(id), earlier);
        }
        // Before anything changes, because a part that is gone cannot say whether it had the focus.
        let inside = self.around.contains_focused(window, cx);
        let above = matches!(shown, Shown::Before(_));
        self.progress
            .update(cx, |progress, cx| progress.stand_above_rows(above, cx));
        self.table
            .update(cx, |table, cx| match (run.as_deref(), rows) {
                (Some(run), Some((rows, count))) => table.show(run, rows, count, window, cx),
                _ => table.let_go(cx),
            });
        let lost = self
            .bar
            .update(cx, |bar, cx| bar.follow(shown.place(), window, cx));
        let other = std::mem::discriminant(&self.shown) != std::mem::discriminant(&shown);
        if shown != self.shown {
            self.shown = shown;
            cx.notify();
        }
        let lost = self.look_at_agents(window, cx) || lost;
        if inside && (other || lost) {
            self.take_focus(window, cx);
        }
    }

    /// What agents get of the rows can change, and the rows stay as they are.
    fn follow_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.look_at_agents(window, cx) {
            self.take_focus(window, cx);
        }
    }

    /// Answers whether the focus was in the card and that is gone.
    fn look_at_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let run = match &self.shown {
            Shown::Rows(run) | Shown::Before(run) => Some(*run),
            Shown::Progress | Shown::Words(_) | Shown::Nothing(_) => None,
        };
        let table = self.table.clone();
        let (lost, marks) = self.gets.update(cx, |gets, cx| {
            let lost = gets.follow(run, |cx| table.read(cx).names(cx), window, cx);
            (lost, gets.marks())
        });
        self.table.update(cx, |table, cx| table.mark(&marks, cx));
        lost
    }

    /// Whether the tab is on top.
    pub fn be_seen(&self, is_seen: bool, cx: &mut Context<Self>) {
        self.table
            .update(cx, |table, cx| table.be_seen(is_seen, cx));
    }

    /// Tells the workspace what the person has before them, also while no agent may know it: one of them may in a moment.
    fn tell(&mut self, seen: &Seen, cx: &mut Context<Self>) {
        let newest = self.desk.read(cx).workspace().tab(self.tab);
        let newest = newest.and_then(|tab| tab.run);
        // Rows of an earlier run are nothing that an agent could read.
        let visible = seen.visible.clone();
        let visible = visible.filter(|rows| newest == Some(rows.run));
        let tab = self.tab;
        self.desk.update(cx, |desk, cx| {
            // Refused only if something newer has come in between, and then the next look tells it.
            let _ = desk.send(Command::ViewportChanged { tab, visible }, cx);
            if let Some((run, cells)) = seen.chosen.clone().filter(|(run, _)| newest == Some(*run))
            {
                let selection = Selection::Cells { run, cells };
                let _ = desk.send(Command::SelectionChanged { tab, selection }, cx);
            }
        });
    }

    /// The run is the same, and the text beside it another.
    fn follow_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = self.shown.place();
        let lost = self.bar.update(cx, |bar, cx| bar.follow(place, window, cx));
        let lost = self.look_at_agents(window, cx) || lost;
        if lost {
            self.take_focus(window, cx);
        }
    }

    pub fn take_focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle(cx), cx);
    }

    /// Of everything in this half.
    pub fn around(&self) -> &FocusHandle {
        &self.around
    }

    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.around.contains_focused(window, cx)
    }
}

/// Where the keys go in this half.
impl Focusable for Grid {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.shown {
            Shown::Rows(_) | Shown::Before(_) => self.table.focus_handle(cx),
            Shown::Progress | Shown::Words(_) | Shown::Nothing(_) => self.around.clone(),
        }
    }
}

fn newest_run(workspace: &Workspace, tab: TabId) -> Option<&Arc<Run>> {
    workspace.run(workspace.tab(tab)?.run?)
}

/// What to show of a run, and its rows with how many of them the workspace knows.
fn look(run: &Run, rows: Option<ResultRows>) -> (Shown, Option<(ResultRows, usize)>) {
    let told = usize::try_from(run.tally.rows).unwrap_or(usize::MAX);
    let Some(rows) = rows.filter(|_| !run.evicted) else {
        let still = matches!(run.state, RunState::Paused { .. } | RunState::Finished(_));
        return match run.evicted || (still && told > 0) {
            true => (Shown::Nothing(words::evicted(run)), None),
            false => (Shown::Progress, None),
        };
    };
    // Rows arrive a moment before the workspace hears of them, and the bar counts what the workspace knows.
    let count = rows.len().min(told);
    let succeeded = matches!(run.state, RunState::Finished(RunEnd::Succeeded(_)));
    match (rows.columns().is_empty(), count) {
        (_, 0) if !succeeded => (Shown::Progress, None),
        // There were some, and that is the opposite of a statement that found nothing.
        (_, 0) if no_room(run) => (Shown::Nothing(words::no_room()), None),
        (true, 0) => (Shown::Nothing(words::no_result(run)), None),
        (true, _) => (Shown::Words(words::no_columns()), None),
        (false, _) => (Shown::Rows(run.id), Some((rows, count))),
    }
}

/// Whether the run stopped before its first row because the memory was full.
fn no_room(run: &Run) -> bool {
    let full = RunState::Finished(RunEnd::Succeeded(Extent::Memory));
    run.tally.rows == 0 && run.state == full
}

/// What the status bar says about the newest run of this tab: its rows, and the time it took.
pub fn status(desk: &Desk, tab: TabId) -> Vec<SharedString> {
    let Some(run) = newest_run(desk.workspace(), tab) else {
        return Vec::new();
    };
    let has_no_columns = || {
        let rows = desk.runtime().results().rows(run.id);
        rows.is_some_and(|rows| rows.columns().is_empty())
    };
    let title = || match run.tally.rows {
        rows if rows > 0 && errors::has_failed(run) => words::failed_after(rows),
        _ => progress::of(run, progress::THE_SOURCE, std::time::Duration::ZERO).title,
    };
    match &run.state {
        RunState::Queued if Asked::about(desk.workspace(), run).is_some() => {
            vec![password::NOT_CONNECTED.into(), password::WAITING.into()]
        }
        RunState::Queued | RunState::Running | RunState::Cancelling(_) => Vec::new(),
        RunState::Streaming
        | RunState::Finished(RunEnd::Cancelled(_) | RunEnd::Abandoned(_) | RunEnd::Failed(_)) => {
            vec![title().into()]
        }
        RunState::Paused { .. } | RunState::Finished(RunEnd::Succeeded(Extent::Limit)) => {
            vec![title().into(), progress::took(run).into()]
        }
        RunState::Finished(RunEnd::Succeeded(_)) => {
            let title = match run.tally.rows {
                0 if !no_room(run) && has_no_columns() => words::no_result(run).title,
                _ => title(),
            };
            vec![title.into(), progress::took(run).into()]
        }
    }
}

/// Words in the middle of the place where the rows would be.
fn message(ids: (&'static str, &'static str), said: &Said, palette: &Palette) -> Div {
    let Said { title, more } = said;
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .p(px(16.))
        .text_center()
        .text_size(tokens::size::BODY)
        .child(
            parts::said(ids.0, Role::Status, title.clone())
                .text_size(tokens::size::UI)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.clone()),
        )
        .child(
            parts::said(ids.1, Role::Status, more.clone())
                .max_w(px(420.))
                .text_color(palette.text_2)
                .child(more.clone()),
        )
}

impl Render for Grid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let desk = self.desk.read(cx);
        let run = newest_run(desk.workspace(), self.tab);
        let works = run.is_some_and(|run| {
            !matches!(run.state, RunState::Finished(_) | RunState::Paused { .. })
        });
        // A run that works may need the memory of the rows before it, and will take their place anyway.
        if let Shown::Rows(run) = self.shown {
            desk.runtime().results().viewed(run);
        } else if let Shown::Before(run) = self.shown
            && !works
        {
            desk.runtime().results().viewed(run);
        }
        let half = v_flex()
            .id("grid")
            .role(Role::Region)
            .aria_label(progress::RESULTS)
            .test_support()
            .track_focus(&self.around)
            .size_full()
            .border_t_1()
            .border_color(palette.line_strong);
        let below = match &self.shown {
            Shown::Progress => {
                return half.child(div().flex_1().min_h_0().child(self.progress.clone()));
            }
            // Drawn only when it changes itself. Above it a time counts ten times a second.
            Shown::Rows(_) | Shown::Before(_) => self
                .table
                .clone()
                .cached(StyleRefinement::default().size_full())
                .into_any_element(),
            Shown::Words(said) => message(EMPTY, said, palette).into_any_element(),
            Shown::Nothing(_) => self.bar.clone().into_any_element(),
        };
        let above = (!matches!(self.shown, Shown::Nothing(_))).then(|| self.bar.clone());
        let words = || {
            v_flex()
                .flex_none()
                .min_h_0()
                .max_h(relative(2. / 3.))
                .border_color(palette.line)
                .child(self.progress.clone())
        };
        let bar_is_enough = run.is_some_and(|run| bar::says_enough(desk.workspace(), run));
        let first = (matches!(self.shown, Shown::Before(_)) && !bar_is_enough)
            .then(|| words().border_b_1());
        let failed = run.is_some_and(|run| errors::has_rows_above(run));
        let last = failed.then(|| words().border_t_1());
        half.relative()
            .children(first)
            .children(above)
            .child(div().flex_1().min_h_0().child(below))
            .children(last)
            .when(works, |half| {
                half.child(parts::running_line(palette).absolute().top_0().left_0())
            })
    }
}
