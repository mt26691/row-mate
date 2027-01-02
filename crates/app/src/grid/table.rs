//! The rows themselves, in the kit's table.

use super::{
    draw::{Drawn, EDGE, Faces, Ink, PADDING},
    gets::Mark,
    scroll::{self, Rest},
    value::{self, Look, Text},
    widths,
};
use crate::{
    commands::grid as actions,
    looks::{Looks, Ways},
    strings::{gets, grid as words, progress::Said},
    theme::{self, tokens},
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Render, ScrollStrategy, SharedString, Styled,
    Subscription, TestSupportExt, WeakEntity, Window,
    component::{
        Sizable, Size, h_flex,
        table::{self, DataTable, TableDelegate, TableEvent, TableState},
        v_flex,
    },
    div, point, px,
};
use std::ops::Range;
use tandem_core::{Cells, Run, RunId, RunState, VisibleRows};
use tandem_runtime::{Cell, ColumnKind, ColumnMeta, ResultRows};

const HEADER: Pixels = px(36.);
/// One step of a key that changes the width of a column.
const STEP: Pixels = px(24.);
/// Room for the numbers of the rows while nobody knows how many there will be.
const MOST_DIGITS: usize = 7;
const NUMBER_PADDING: Pixels = px(8.);
/// Between the type of a column and the word behind it.
const GAP: Pixels = px(6.);
/// How many characters of its name a column needs at most, at the smallest letters.
const NAME: usize = 600;

/// A column of the result as its header shows it.
pub struct Column {
    /// Without anything in it that nobody would see.
    pub name: Text,
    pub type_name: Text,
    pub kind: ColumnKind,
    /// For a screen reader.
    spoken: SharedString,
    nameless: bool,
    /// Said in the header and nowhere else: the human sees every value as it is.
    mark: Mark,
}

impl Column {
    fn of(meta: &ColumnMeta) -> Self {
        let nameless = meta.name.is_empty();
        let (name, spoken) = match nameless {
            true => (Text::plain(words::NO_NAME), words::NO_NAME.to_owned()),
            false => (
                value::visible(&meta.name, NAME),
                value::spoken(Cell::Text(&meta.name), ColumnKind::Text),
            ),
        };
        let type_name = value::visible(&meta.type_name, NAME);
        Self {
            spoken: words::column(&spoken, &type_name.shown).into(),
            name,
            type_name,
            kind: meta.kind,
            nameless,
            mark: Mark::None,
        }
    }

    fn says(&self) -> SharedString {
        match words_of(self.mark) {
            Some((mark, _)) => format!("{}, {mark}", self.spoken).into(),
            None => self.spoken.clone(),
        }
    }

    /// The last digits of numbers stand below each other.
    fn right(&self) -> bool {
        matches!(self.kind, ColumnKind::Integer | ColumnKind::Number)
    }
}

/// What the header says for agents, and the same where that does not fit.
fn words_of(mark: Mark) -> Option<(&'static str, &'static str)> {
    match mark {
        Mark::None => None,
        Mark::Part => Some((gets::PARTLY_FOR_AGENTS, gets::PARTLY_SHORT)),
        Mark::All => Some((gets::FOR_AGENTS, gets::SHORT)),
    }
}

/// What the kit's table asks for its contents. Its column 0 has the numbers of the rows, and ours begin at 1.
pub struct Rows {
    /// Let go of as soon as the runtime wants the memory back.
    rows: Option<ResultRows>,
    /// So many of them, which is what the bar says too.
    count: usize,
    metas: Vec<ColumnMeta>,
    columns: Vec<Column>,
    /// Of our columns. The kit keeps its own, and tells when they change.
    widths: Vec<Pixels>,
    /// Whether rows were there when the widths were decided, or a person has changed them.
    settled: bool,
    numbers: Pixels,
    faces: Faces,
    active: Option<(usize, usize)>,
    /// Whether a person went to it. At first it is the first cell, which nobody has chosen.
    chosen: bool,
    focused: bool,
    visible: Range<usize>,
    /// Wants to know when other rows are seen.
    table: WeakEntity<Table>,
    /// In the place of the rows if there are none.
    empty: Said,
}

pub struct Table {
    state: Entity<TableState<Rows>>,
    run: Option<RunId>,
    rest: Rest,
    /// Whether the tab is on top. Nobody sees rows in one that is not.
    is_seen: bool,
    looks: Looks<Seen>,
    _events: [Subscription; 2],
}

/// The cells on the screen, and those that a person has chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Seen {
    pub visible: Option<VisibleRows>,
    pub chosen: Option<(RunId, Option<Cells>)>,
}

impl EventEmitter<Seen> for Table {}

const WAYS: Ways<Table, Seen> = Ways {
    slot: |table| &mut table.looks,
    now: |table, cx| table.seen(cx),
    tell: |_, seen, cx| {
        cx.emit(seen.clone());
        true
    },
};

impl Table {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let rows = Rows {
            rows: None,
            count: 0,
            metas: Vec::new(),
            columns: Vec::new(),
            widths: Vec::new(),
            settled: false,
            numbers: px(0.),
            faces: Faces::of(cx),
            active: None,
            chosen: false,
            focused: false,
            visible: 0..0,
            table: cx.weak_entity(),
            empty: Said::default(),
        };
        let state = cx.new(|cx| {
            TableState::new(rows, window, cx)
                .cell_selectable(true)
                .row_header(false)
                .row_selectable(false)
                .col_selectable(false)
                .col_movable(false)
                .sortable(false)
                .loop_selection(false)
        });
        Self {
            _events: [
                cx.subscribe(&state, |table, _, event, cx| table.on_event(event, cx)),
                // Scrolled, or another cell.
                cx.observe(&state, |table, _, cx| Looks::moved(table, WAYS, cx)),
            ],
            state,
            run: None,
            rest: Rest::default(),
            is_seen: true,
            looks: Looks::default(),
        }
    }

    /// How the columns of these rows are called.
    pub fn names(&self, cx: &App) -> Vec<String> {
        let columns = self.state.read(cx).delegate().metas.iter();
        columns.map(|meta| String::clone(&meta.name)).collect()
    }

    /// What the header of each column says for agents. None says anything if there are no `marks`.
    pub fn mark(&mut self, marks: &[Mark], cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let columns = state.delegate_mut().columns.iter_mut().enumerate();
            let mut is_other = false;
            for (at, column) in columns {
                let mark = marks.get(at).copied().unwrap_or(Mark::None);
                is_other |= std::mem::replace(&mut column.mark, mark) != mark;
            }
            if is_other {
                state.refresh(cx);
            }
        });
    }

    /// Whether this tab is on top.
    pub fn be_seen(&mut self, is_seen: bool, cx: &mut Context<Self>) {
        if self.is_seen != is_seen {
            self.is_seen = is_seen;
            Looks::moved(self, WAYS, cx);
        }
    }

    fn seen(&self, cx: &App) -> Seen {
        let Some(run) = self.run else {
            return Seen::default();
        };
        let state = self.state.read(cx);
        let rows = state.delegate();
        let numbers = |range: Range<usize>| range.map(|row| row as u64);
        let visible = rows.visible.start..rows.visible.end.min(rows.count);
        let visible = (self.is_seen && !visible.is_empty()).then(|| VisibleRows {
            run,
            cells: Cells::new(
                numbers(visible.clone()),
                visible_columns(state),
                visible.len() as u64,
            ),
        });
        let chosen = state.selected_cells().filter(|_| rows.chosen);
        let chosen = chosen.map(|(rows, columns)| {
            // Ours begin at 1.
            let columns = columns.start.max(1) - 1..columns.end.max(1) - 1;
            let count = rows.len() as u64;
            Cells::new(numbers(rows), columns, count)
        });
        Seen {
            visible,
            chosen: Some((run, chosen)),
        }
    }

    /// Shows the first `count` of `rows`, which belong to this run.
    pub fn show(
        &mut self,
        run: &Run,
        rows: ResultRows,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let other = self.run.replace(run.id) != Some(run.id);
        let over = matches!(run.state, RunState::Finished(_));
        self.state.update(cx, |state, cx| {
            let table = state.delegate_mut();
            let known = table.metas == rows.columns();
            if other {
                table.settle(&rows, count, over, window, cx);
            }
            table.rows = Some(rows);
            table.count = count;
            table.empty = words::no_rows(run);
            if other {
                state.refresh(cx);
                scroll_to_start(state, known);
                match count {
                    0 => state.clear_selection(cx),
                    _ => state.set_selected_cell(0, 1, cx),
                }
            }
            cx.notify();
        });
    }

    /// Lets go of the rows, which is what frees their memory. The widths stay for the next run with these columns.
    pub fn let_go(&mut self, cx: &mut Context<Self>) {
        if self.run.take().is_none() {
            return;
        }
        Looks::moved(self, WAYS, cx);
        self.state.update(cx, |state, cx| {
            let table = state.delegate_mut();
            table.rows = None;
            table.count = 0;
            cx.notify();
        });
    }

    fn on_event(&mut self, event: &TableEvent, cx: &mut Context<Self>) {
        match event {
            &TableEvent::SelectCell(row, column) => self.state.update(cx, |state, cx| {
                let table = state.delegate_mut();
                let before = table.active.replace((row, column));
                // The first one of a run is where the table begins, and not where somebody went.
                table.chosen = before.is_some();
                if before.is_some_and(|before| before != (row, column)) {
                    // The kit would put the row into the middle, and nobody finds the place again.
                    let handle = &state.vertical_scroll_handle;
                    handle.scroll_to_item(row, ScrollStrategy::Nearest);
                }
                // The kit has drawn this already, and its events come after it.
                cx.notify();
            }),
            // Without an active cell most keys of the kit do nothing.
            TableEvent::ClearSelection => self.state.update(cx, |state, cx| {
                let table = state.delegate_mut();
                let count = table.count;
                table.chosen = false;
                if let Some((row, column)) = table.active.take().filter(|(row, _)| *row < count) {
                    state.set_selected_cell(row, column, cx);
                }
            }),
            TableEvent::ColumnWidthsChanged(widths) => self.state.update(cx, |state, cx| {
                let table = state.delegate_mut();
                table.widths = widths.iter().skip(1).copied().collect();
                table.settled = true;
                cx.notify();
            }),
            _ => {}
        }
    }

    fn go_to(&mut self, row: impl FnOnce(usize) -> usize, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let count = state.delegate().count;
            if count > 0 {
                let (_, column) = state.delegate().active.unwrap_or((0, 1));
                let row = row(count);
                state.set_selected_cell(row, column, cx);
                let handle = &state.vertical_scroll_handle;
                handle.scroll_to_item(row, ScrollStrategy::Nearest);
            }
        });
    }

    fn widen(&mut self, by: Pixels, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let table = state.delegate_mut();
            let column = table.active.map(|(_, column)| column);
            let width = column.and_then(|column| table.widths.get_mut(column - 1));
            if let Some(width) = width {
                *width = (*width + by).clamp(widths::NARROWEST, widths::WIDEST);
                table.settled = true;
                state.refresh(cx);
            }
        });
    }

    fn fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if let Some((_, column)) = state.delegate().active {
                state.fit_col(column, window, cx);
            }
        });
    }
}

fn scroll_to_start(state: &mut TableState<Rows>, same_columns: bool) {
    let down = state.vertical_scroll_handle.0.borrow();
    down.base_handle.set_offset(point(px(0.), px(0.)));
    if !same_columns {
        let across = &state.horizontal_scroll_handle;
        across.set_offset(point(px(0.), px(0.)));
    }
}

impl Rows {
    /// Takes over the columns of a new run, and decides how wide they are.
    fn settle(&mut self, rows: &ResultRows, count: usize, over: bool, window: &Window, cx: &App) {
        self.faces = Faces::of(cx);
        self.active = None;
        self.chosen = false;
        let known = self.metas == rows.columns();
        if !known {
            self.metas = rows.columns().to_vec();
            self.columns = self.metas.iter().map(Column::of).collect();
        }
        if !known || !self.settled {
            self.widths = widths::decide(&self.columns, Some((rows, count)), &self.faces, window);
            self.settled = count > 0;
        }
        let digits = match over {
            true => count.to_string().len().max(3),
            false => MOST_DIGITS,
        };
        self.numbers = self.number(&"0".repeat(digits), cx).width(window);
    }

    fn number(&self, text: &str, cx: &App) -> Drawn {
        let palette = theme::palette(cx);
        let ink = Ink {
            font: self.faces.value.clone(),
            size: tokens::size::BODY,
            color: palette.text_3.into(),
        };
        Drawn::plain(Text::plain(text), ink, &self.faces, palette)
            .right(true)
            .padding(NUMBER_PADDING, NUMBER_PADDING)
            .edge()
    }

    fn look(&self, row: usize, column: usize, width: Pixels) -> Option<Look> {
        let kind = self.columns.get(column)?.kind;
        let cell = self.rows.as_ref()?.cell(row, column)?;
        // Few characters are narrower than two pixels, and nothing behind the edge of the cell is worth shaping.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let room = (f32::from(width) / 2.) as usize;
        Some(value::look(cell, kind, room.max(16)))
    }

    fn value(&self, row: usize, column: usize, width: Pixels, cx: &App) -> Option<Drawn> {
        let look = self.look(row, column, width)?;
        let right = self.columns[column].right();
        Some(Drawn::value(look, &self.faces, theme::palette(cx)).right(right))
    }

    fn header(&self, column: &Column, cx: &App) -> [Drawn; 2] {
        let palette = theme::palette(cx);
        let quiet = palette.text_3.into();
        let name = Ink {
            font: self.faces.name.clone(),
            size: tokens::size::BODY,
            color: if column.nameless {
                quiet
            } else {
                palette.text.into()
            },
        };
        let type_name = Ink {
            font: self.faces.label.clone(),
            size: tokens::size::META,
            color: quiet,
        };
        let line = |text: &Text, ink| {
            Drawn::plain(text.clone(), ink, &self.faces, palette).right(column.right())
        };
        [line(&column.name, name), line(&column.type_name, type_name)]
    }

    /// Behind the type of a column. In full if there is room for both, or for it alone, and short otherwise.
    fn mark(
        &self,
        column: &Column,
        type_name: &Drawn,
        room: Pixels,
        window: &Window,
        cx: &App,
    ) -> Option<(Drawn, bool)> {
        let (full, short) = words_of(column.mark)?;
        let palette = theme::palette(cx);
        let ink = Ink {
            font: self.faces.label.clone(),
            size: tokens::size::META,
            color: palette.agent.into(),
        };
        let line = |text| Drawn::plain(Text::plain(text), ink.clone(), &self.faces, palette);
        let (type_name, full) = (type_name.width(window), line(full));
        let width = full.width(window);
        Some(match width {
            width if type_name + GAP + width <= room => (full, true),
            width if width <= room => (full.right(column.right()), false),
            _ => (line(short).right(column.right()), false),
        })
    }
}

/// Those that have at least one pixel on the screen, without the numbers of the rows.
fn visible_columns(state: &TableState<Rows>) -> Range<usize> {
    let across = &state.horizontal_scroll_handle;
    let (left, width) = (-across.offset().x, across.bounds().size.width);
    let (mut from, mut first, mut end) = (px(0.), None, 0);
    for (at, column) in state.delegate().widths.iter().enumerate() {
        let to = from + *column;
        if to > left && from < left + width {
            first.get_or_insert(at);
            end = at + 1;
        }
        from = to;
    }
    first.unwrap_or(0)..end
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len() + 1
    }

    fn rows_count(&self, _: &App) -> usize {
        self.count
    }

    fn column(&self, at: usize, _: &App) -> table::Column {
        let key = SharedString::from(at.to_string());
        let Some(at) = at.checked_sub(1) else {
            return table::Column::new(key, words::ROW_NUMBER)
                .width(self.numbers)
                .min_width(self.numbers)
                .p_0()
                .fixed_left()
                .selectable(false)
                .resizable(false)
                .movable(false);
        };
        let column = self.columns.get(at);
        table::Column::new(key, column.map_or("".into(), Column::says))
            .width(self.widths.get(at).copied().unwrap_or(widths::NARROWEST))
            .min_width(widths::NARROWEST)
            .max_width(widths::WIDEST)
            .p_0()
            .movable(false)
    }

    /// As wide as what is on the screen needs.
    fn fit_column(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        let at = at.checked_sub(1)?;
        let column = self.columns.get(at)?;
        let [name, type_name] = self.header(column, cx);
        let mark = self.mark(column, &type_name, widths::WIDEST, window, cx);
        let mark = mark.map_or(px(0.), |(mark, _)| mark.width(window) + GAP);
        let header = [name.width(window), type_name.width(window) + mark];
        let header = header.map(|line| line + PADDING * 2. + EDGE);
        let rows = self.visible.start..self.visible.end.min(self.count);
        rows.filter_map(|row| self.value(row, at, widths::WIDEST, cx))
            .map(|value| value.width(window))
            .chain(header)
            .max_by(|one, other| f32::from(*one).total_cmp(&(*other).into()))
    }

    fn visible_rows_changed(
        &mut self,
        visible: Range<usize>,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        self.visible = visible;
        // Also in a window that was made larger. This comes while it is drawn.
        let table = self.table.clone();
        cx.defer(move |cx| {
            // The only error is that the tab is gone.
            let _ = table.update(cx, |table, cx| Looks::moved(table, WAYS, cx));
        });
    }

    fn render_th(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let place = at.checked_sub(1);
        let column = place.and_then(|at| self.columns.get(at));
        let width = place.and_then(|at| self.widths.get(at)).copied();
        let room = width.unwrap_or(px(0.)) - PADDING * 2. - EDGE;
        let lines = column.map(|column| {
            let [name, type_name] = self.header(column, cx);
            let mark = self.mark(column, &type_name, room, window, cx);
            let below = h_flex().size_full().gap(GAP);
            let below = match mark {
                None => below.child(type_name),
                Some((mark, false)) => below.child(mark),
                Some((mark, true)) => {
                    let widths = [type_name.width(window), mark.width(window)];
                    let pieces = [type_name, mark].into_iter().zip(widths);
                    let pieces = pieces
                        .map(|(piece, width)| div().flex_none().w(width).h_full().child(piece));
                    match column.right() {
                        true => below.justify_end(),
                        false => below,
                    }
                    .children(pieces)
                }
            };
            [name.into_any_element(), below.into_any_element()]
        });
        // The kit keeps 8 pixels free on the right, for an arrow that says how a column is sorted.
        v_flex()
            .size_full()
            .justify_center()
            .pl(PADDING)
            .pr(PADDING + EDGE - px(8.))
            .children(
                lines
                    .into_iter()
                    .flatten()
                    .zip([18., 16.])
                    .map(|(line, height)| div().flex_none().w_full().h(px(height)).child(line)),
            )
    }

    fn render_td(
        &mut self,
        row: usize,
        at: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(column) = at.checked_sub(1) else {
            let number = self.number(&(row + 1).to_string(), cx);
            return div()
                .size_full()
                .bg(theme::palette(cx).chrome)
                .child(number)
                .into_any_element();
        };
        let width = self.widths.get(column).copied().unwrap_or(px(0.));
        match self.value(row, column, width, cx) {
            Some(value) => value
                .active(self.focused && self.active == Some((row, at)))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn cell_label(&self, row: usize, at: usize, _: &App) -> Option<SharedString> {
        let Some(column) = at.checked_sub(1) else {
            return Some(words::row(row + 1).into());
        };
        let cell = self.rows.as_ref()?.cell(row, column)?;
        Some(value::spoken(cell, self.columns.get(column)?.kind).into())
    }

    /// Not all of its values, which the kit would join: a screen reader goes through the cells.
    fn row_label(&self, row: usize, _: &App) -> Option<SharedString> {
        Some(words::row(row + 1).into())
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        super::message(super::EMPTY, &self.empty, theme::palette(cx))
    }
}

impl Focusable for Table {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

impl Render for Table {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.state.focus_handle(cx).is_focused(window);
        let faces = Faces::of(cx);
        let down = self.state.update(cx, |state, _| {
            let rows = state.delegate_mut();
            rows.focused = focused;
            rows.faces = faces;
            state.vertical_scroll_handle.0.borrow().base_handle.clone()
        });
        let state = self.state.clone();
        div()
            .id("rows")
            .test_support()
            .key_context(actions::CONTEXT)
            .on_action(cx.listener(|table, _: &actions::FirstRow, _, cx| table.go_to(|_| 0, cx)))
            .on_action(
                cx.listener(|table, _: &actions::LastRow, _, cx| table.go_to(|rows| rows - 1, cx)),
            )
            .on_action(cx.listener(|table, _: &actions::Wider, _, cx| table.widen(STEP, cx)))
            .on_action(cx.listener(|table, _: &actions::Narrower, _, cx| table.widen(-STEP, cx)))
            .on_action(cx.listener(|table, _: &actions::Fit, window, cx| table.fit(window, cx)))
            // The kit would mark the row of a menu, and there is none before S6.
            .capture_any_mouse_down(|event, _, cx| {
                if event.button == MouseButton::Right {
                    cx.stop_propagation();
                }
            })
            .relative()
            .size_full()
            .child(scroll::slow(down, &self.rest, move |cx| {
                state.update(cx, |_, cx| cx.notify());
            }))
            .child(
                DataTable::new(&self.state)
                    .accessibility_label(words::ROWS)
                    .bordered(false)
                    .fixed_cols_border(false)
                    .header_row_height(HEADER)
                    .with_size(Size::Size(tokens::row::REGULAR)),
            )
    }
}
