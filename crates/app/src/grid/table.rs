//! The rows themselves, in the kit's table.

use super::{
    draw::{Drawn, EDGE, Faces, Ink, PADDING},
    scroll::{self, Rest},
    value::{self, Look, Text},
    widths,
};
use crate::{
    commands::grid as actions,
    strings::{grid as words, progress::Said},
    theme::{self, tokens},
};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Render, ScrollStrategy, SharedString, Styled, Subscription,
    TestSupportExt, Window,
    component::{
        Sizable, Size,
        table::{self, DataTable, TableDelegate, TableEvent, TableState},
        v_flex,
    },
    div, point, px,
};
use std::ops::Range;
use tandem_core::{Run, RunId, RunState};
use tandem_runtime::{Cell, ColumnKind, ColumnMeta, ResultRows};

const HEADER: Pixels = px(36.);
/// One step of a key that changes the width of a column.
const STEP: Pixels = px(24.);
/// Room for the numbers of the rows while nobody knows how many there will be.
const MOST_DIGITS: usize = 7;
const NUMBER_PADDING: Pixels = px(8.);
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
        }
    }

    /// The last digits of numbers stand below each other.
    fn right(&self) -> bool {
        matches!(self.kind, ColumnKind::Integer | ColumnKind::Number)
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
    focused: bool,
    visible: Range<usize>,
    /// In the place of the rows if there are none.
    empty: Said,
}

pub struct Table {
    state: Entity<TableState<Rows>>,
    run: Option<RunId>,
    rest: Rest,
    _events: Subscription,
}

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
            focused: false,
            visible: 0..0,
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
            _events: cx.subscribe(&state, |table, _, event, cx| table.on_event(event, cx)),
            state,
            run: None,
            rest: Rest::default(),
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
                let before = state.delegate_mut().active.replace((row, column));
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
                match table.active.filter(|(row, _)| *row < table.count) {
                    Some((row, column)) => state.set_selected_cell(row, column, cx),
                    None => table.active = None,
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
        table::Column::new(
            key,
            column.map_or("".into(), |column| column.spoken.clone()),
        )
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
        let header = self.header(self.columns.get(at)?, cx);
        let header = header.map(|line| line.width(window) + PADDING * 2. + EDGE);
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
        _: &mut Context<TableState<Self>>,
    ) {
        self.visible = visible;
    }

    fn render_th(
        &mut self,
        at: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let column = at.checked_sub(1).and_then(|at| self.columns.get(at));
        let lines = column.map(|column| self.header(column, cx));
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
