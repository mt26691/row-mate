//! The results of a SQL tab as a person uses them: what stands in a cell, what the bar says and offers, and where the
//! keys go.
//!
//! How each difficult value looks is tested in `src/grid/value.rs`. Here it has to arrive in its cell.

use crate::support::{Given, Opened, has_focus};
use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Int32Array, Int64Array, StringArray,
    TimestampMicrosecondArray,
};
use gpui_kit::{
    ElementId, Pixels, Role, ScrollDelta, TestAppContext, Window, point, px,
    test::{TestQueryExt, TestWindowExt},
};
use std::{sync::Arc, time::Duration};
use tandem_core::{
    Command, ConnectCause, Refusal, RunError, RunLimits, RunTarget, TextEdit, TextRange,
};
use tandem_runtime::{ColumnKind, ColumnMeta};
use tandem_testkit::{Gate, Script, Watch, column, connect_error, database_error, records, script};

const SECOND: Duration = Duration::from_secs(1);

/// A tab on `orders-dev` with this text in it, and the cursor at its end.
fn a_tab_with(text: &str, cx: &mut TestAppContext) -> Opened {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, cx| window.click(("source", 1u64), cx));
    paste(&opened, text, cx);
    opened
}

fn paste(opened: &Opened, text: &str, cx: &mut TestAppContext) {
    let text = gpui_kit::ClipboardItem::new_string(text.to_owned());
    opened.look(cx, |window, cx| {
        cx.write_to_clipboard(text);
        window.press("secondary-v", cx);
    });
}

/// What a key has changed reaches the other views only after it, so each one gets a turn of its own.
fn press(opened: &Opened, keys: &[&str], cx: &mut TestAppContext) {
    for key in keys {
        opened.look(cx, |window, cx| window.press(key, cx));
    }
    arrive(opened, cx);
}

/// Lets all rows arrive that can. The desk takes them in turns, with a pause between two.
fn arrive(opened: &Opened, cx: &mut TestAppContext) {
    for _ in 0..10 {
        opened.pass(cx, Duration::from_millis(4));
    }
}

/// Opens a tab, runs `SELECT 1` in it, which does what `script` says, and waits until all is quiet.
fn run(script: Script, cx: &mut TestAppContext) -> Opened {
    let opened = a_tab_with("SELECT 1", cx);
    opened.connector.on("SELECT 1", script);
    press(&opened, &["secondary-enter"], cx);
    opened
}

fn cell(row: u64, column: u64) -> ElementId {
    ("table-cell", row << 32 | column).into()
}

fn label(window: &Window, id: impl Into<ElementId>) -> Option<String> {
    Some(window.try_find(id)?.label()?.to_owned())
}

fn says(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<String> {
    let id = id.into();
    opened.look(cx, |window, _| label(window, id))
}

/// The two sentences of the bar.
#[track_caller]
fn bar_says(opened: &Opened, title: &str, more: &str, cx: &mut TestAppContext) {
    let said = ["run-state", "run-more"].map(|id| says(opened, id, cx).unwrap_or_default());
    assert_eq!(said, [title, more]);
}

fn there(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    let id = id.into();
    opened.look(cx, |window, _| window.try_find(id).is_some())
}

/// The cell that the next arrow key starts from.
fn active(opened: &Opened, cx: &mut TestAppContext) -> Option<(u64, u64)> {
    opened.look(cx, |window, _| {
        (0..200)
            .flat_map(|row| (1..8).map(move |column| (row, column)))
            .find(|(row, column)| {
                let cell = window.try_find(cell(*row, *column));
                cell.and_then(|cell| cell.selected()) == Some(true)
            })
    })
}

fn is_active(window: &Window, row: u64, column: u64) -> bool {
    let cell = window.try_find(cell(row, column));
    cell.is_some_and(|cell| cell.selected() == Some(true) && cell.visible())
}

fn width(opened: &Opened, column: usize, cx: &mut TestAppContext) -> Pixels {
    opened.look(cx, |window, _| {
        window.find(("col-header", column)).bounds().size.width
    })
}

fn texts(name: &str) -> ColumnMeta {
    column(name, "text", ColumnKind::Text)
}

/// One column with this text in every row.
fn texts_of(rows: u64, text: String) -> Script {
    script().made(vec![texts("note")], rows, move |rows| {
        records(vec![Arc::new(StringArray::from_iter_values(
            rows.map(|_| &text),
        ))])
    })
}

/// The runtime may keep a column as numbers, and the next batch of it as the text of the server.
#[gpui_kit::test]
fn a_value_looks_the_same_in_whichever_form_it_arrives(cx: &mut TestAppContext) {
    let columns = || {
        vec![
            column("id", "bigint", ColumnKind::Integer),
            column("paid", "boolean", ColumnKind::Boolean),
            column("due", "date", ColumnKind::Date),
            column(
                "local",
                "timestamp without time zone",
                ColumnKind::Timestamp,
            ),
            column("at", "timestamp with time zone", ColumnKind::TimestampTz),
        ]
    };
    const MOMENT: i64 = 1_798_773_423_500_000;
    let native: [ArrayRef; 5] = [
        Arc::new(Int64Array::from(vec![Some(1_234_567), None])),
        Arc::new(BooleanArray::from(vec![Some(true), None])),
        Arc::new(Date32Array::from(vec![Some(20_819), None])),
        Arc::new(TimestampMicrosecondArray::from(vec![Some(MOMENT), None])),
        Arc::new(TimestampMicrosecondArray::from(vec![Some(MOMENT), None]).with_timezone("UTC")),
    ];
    let texts = [
        "1234567",
        "t",
        "2027-01-01",
        "2027-01-01 03:17:03.5",
        // As a server writes it whose time zone is another one.
        "2027-01-01 10:17:03.5+07",
    ];
    let texts = texts.map(|text| Arc::new(StringArray::from(vec![Some(text), None])) as ArrayRef);
    let batch = |columns: [ArrayRef; 5]| move |_| records(columns.to_vec());
    let made = script()
        .made(columns(), 2, batch(native.clone()))
        .made(columns(), 2, batch(texts))
        .made(columns(), 2, batch(native));
    let opened = run(made, cx);
    let row = |row| [1, 2, 3, 4, 5].map(|column| (row, column));
    let said = |at: [(u64, u64); 5], cx: &mut TestAppContext| {
        at.map(|(row, column)| says(&opened, cell(row, column), cx).unwrap())
    };
    let expected = [
        "1234567",
        "true",
        "2027-01-01",
        "2027-01-01 03:17:03.5",
        "2027-01-01 03:17:03.5+00",
    ];
    for filled in [0, 2, 4] {
        assert_eq!(said(row(filled), cx), expected, "row {filled}");
        assert_eq!(said(row(filled + 1), cx), ["no value, NULL"; 5]);
    }
}

/// Nobody else says it to a person who does not see the screen. Once, and not each time the tab is shown again.
#[gpui_kit::test]
fn a_screen_reader_hears_how_a_run_has_ended(cx: &mut TestAppContext) {
    let opened = run(script().rows(1_250), cx);
    let said = |cx: &mut TestAppContext| says(&opened, "rows-announced", cx);
    let first = "500 rows, more available";
    assert_eq!(said(cx).as_deref(), Some(first));
    opened.pass(cx, SECOND * 4);
    assert_eq!(said(cx), None);
    press(&opened, &["secondary-t", "ctrl-shift-tab"], cx);
    assert_eq!(said(cx), None);
    opened.look(cx, |window, cx| window.click("load-more", cx));
    arrive(&opened, cx);
    let second = "1,000 rows, more available";
    assert_eq!(said(cx).as_deref(), Some(second));
}

#[gpui_kit::test]
fn every_value_says_what_it_is(cx: &mut TestAppContext) {
    let columns = vec![
        column("id", "integer", ColumnKind::Integer),
        column("amount", "numeric(14,2)", ColumnKind::Number),
        column(
            "paid_at",
            "timestamp with time zone",
            ColumnKind::TimestampTz,
        ),
        texts("note"),
    ];
    let made = script().made(columns, 6, |_| {
        let columns: Vec<ArrayRef> = vec![
            Arc::new(Int32Array::from(vec![1234567, 2, 3, 4, 5, 6])),
            Arc::new(StringArray::from(vec![
                "1.50", "1.5", "-0.00", "NaN", "0", "1290000",
            ])),
            Arc::new(
                TimestampMicrosecondArray::from(vec![1_798_773_423_500_000; 6])
                    .with_timezone("UTC"),
            ),
            Arc::new(StringArray::from(vec![
                None,
                Some(""),
                Some("NULL"),
                Some("  paid "),
                Some("a\nb\u{202e}c"),
                Some("Nguyễn Thị Hằng"),
            ])),
        ];
        records(columns)
    });
    let opened = run(made, cx);
    let column = |at: u64, cx: &mut TestAppContext| {
        let rows = [0, 1, 2, 3, 4, 5];
        rows.map(|row| says(&opened, cell(row, at), cx).unwrap())
    };
    assert_eq!(column(0, cx)[0], "Row 1");
    assert_eq!(column(1, cx)[0], "1234567");
    assert_eq!(
        column(2, cx),
        ["1.50", "1.5", "-0.00", "NaN", "0", "1290000"]
    );
    assert_eq!(column(3, cx)[0], "2027-01-01 03:17:03.5+00");
    assert_eq!(
        column(4, cx),
        [
            "no value, NULL",
            "empty text",
            "NULL",
            "[2 spaces]paid[1 space]",
            "a[line break]b[U+202E]c",
            "Nguyễn Thị Hằng"
        ]
    );
    assert_eq!(
        says(&opened, "status-times", cx).as_deref(),
        Some("Times in UTC")
    );
}

#[gpui_kit::test]
fn a_value_of_300_mb_is_cut_before_it_is_drawn(cx: &mut TestAppContext) {
    let made = script().made(vec![texts("body")], 1, |_| {
        records(vec![Arc::new(StringArray::from(vec![
            "ằ ".repeat(75 << 20),
        ]))])
    });
    let opened = run(made, cx);
    let watch = Watch::start();
    let said = says(&opened, cell(0, 1), cx).unwrap();
    let worked = watch.worked();
    assert!(worked < SECOND, "{worked:?}");
    assert!(said.len() < 4_000);
    assert!(said.ends_with("[cut, 300 MB in all]"), "{said}");
}

#[gpui_kit::test]
fn a_column_has_a_name_and_a_type_whatever_the_server_calls_it(cx: &mut TestAppContext) {
    let long = "n".repeat(200);
    let columns = vec![
        texts("id"),
        texts("id"),
        texts(""),
        texts(&long),
        texts("total\u{202e}"),
    ];
    let made = script().made(columns, 1, |_| {
        let cell = |text| Arc::new(StringArray::from(vec![text])) as ArrayRef;
        records(vec![
            cell("one"),
            cell("two"),
            cell("3"),
            cell("4"),
            cell("5"),
        ])
    });
    let opened = run(made, cx);
    let names = [1usize, 2, 3, 4, 5].map(|at| says(&opened, ("col-header", at), cx).unwrap());
    assert_eq!(names[0], "id, text");
    assert_eq!(names[1], "id, text");
    assert_eq!(names[2], "no name, text");
    assert_eq!(names[3], format!("{long}, text"));
    assert_eq!(names[4], "total[U+202E], text");
    assert_eq!(says(&opened, cell(0, 1), cx).as_deref(), Some("one"));
    assert_eq!(says(&opened, cell(0, 2), cx).as_deref(), Some("two"));
    assert!(width(&opened, 4, cx) <= px(330.));
}

#[gpui_kit::test]
fn the_last_of_1600_columns_can_be_reached_by_key(cx: &mut TestAppContext) {
    let columns: Vec<_> = (1..=1_600).map(|at| texts(&format!("c{at}"))).collect();
    let made = script().made(columns, 3, |rows| {
        let of = |at| StringArray::from_iter_values(rows.clone().map(|row| format!("{at}/{row}")));
        records((1..=1_600).map(|at| Arc::new(of(at)) as _).collect())
    });
    let opened = run(made, cx);
    press(&opened, &["f6", "end", "down"], cx);
    opened.look(cx, |window, _| {
        assert!(is_active(window, 1, 1_600));
        assert_eq!(label(window, cell(1, 1_600)).as_deref(), Some("1600/1"));
    });
    press(&opened, &["home"], cx);
    opened.look(cx, |window, _| assert!(is_active(window, 1, 1)));
}

#[gpui_kit::test]
fn a_screen_reader_finds_a_grid_with_its_size(cx: &mut TestAppContext) {
    let opened = run(script().rows(25), cx);
    opened.look(cx, |window, _| {
        let table = window.find("table");
        assert_eq!(table.role(), Some(Role::Grid));
        assert_eq!(table.label(), Some("Rows"));
        assert_eq!(window.find(cell(0, 1)).role(), Some(Role::GridCell));
        assert_eq!(window.find("grid").role(), Some(Role::Region));
        assert_eq!(window.find("grid").label(), Some("Results"));
        let header = window.find(("col-header", 1usize));
        assert_eq!(header.role(), Some(Role::ColumnHeader));
        assert_eq!(header.label(), Some("id, bigint"));
        assert_eq!(label(window, ("row", 2usize)).as_deref(), Some("Row 3"));
    });
}

#[gpui_kit::test]
fn the_keys_move_the_active_cell_and_the_view_follows(cx: &mut TestAppContext) {
    let opened = run(script().rows(500), cx);
    opened.look(cx, |window, _| assert!(is_active(window, 0, 1)));
    press(&opened, &["f6", "down", "right", "down"], cx);
    assert_eq!(active(&opened, cx), Some((2, 2)));
    press(&opened, &["home", "up"], cx);
    assert_eq!(active(&opened, cx), Some((1, 1)));
    press(&opened, &["pagedown"], cx);
    let (page, _) = active(&opened, cx).unwrap();
    assert!((6..60).contains(&page), "{page}");
    press(&opened, &["pageup", "up"], cx);
    assert_eq!(active(&opened, cx), Some((0, 1)));

    press(&opened, &["secondary-down"], cx);
    opened.look(cx, |window, _| {
        assert!(is_active(window, 499, 1));
        assert_eq!(label(window, cell(499, 1)).as_deref(), Some("500"));
    });
    // Nothing is below the last row, and the first one is not below it either.
    press(&opened, &["down"], cx);
    opened.look(cx, |window, _| assert!(is_active(window, 499, 1)));
    press(&opened, &["secondary-up"], cx);
    opened.look(cx, |window, _| assert!(is_active(window, 0, 1)));
}

/// The kit puts a row that it scrolls to into the middle. A person who goes one row down would lose the place.
#[gpui_kit::test]
fn one_step_beyond_the_edge_scrolls_by_one_row(cx: &mut TestAppContext) {
    let opened = run(script().rows(500), cx);
    press(&opened, &["f6", "pagedown"], cx);
    let top = |opened: &Opened, cx: &mut TestAppContext| {
        opened.look(cx, |window, _| {
            (0..500).find(|row| {
                let number = window.try_find(cell(*row, 0));
                number.is_some_and(|number| number.visible())
            })
        })
    };
    let mut before = top(&opened, cx).unwrap();
    for _ in 0..5 {
        press(&opened, &["down"], cx);
        let now = top(&opened, cx).unwrap();
        assert!(now - before <= 1, "from {before} to {now}");
        before = now;
    }
}

#[gpui_kit::test]
fn escape_does_not_take_the_keys_away(cx: &mut TestAppContext) {
    let opened = run(script().rows(50), cx);
    press(&opened, &["f6", "down", "escape", "escape", "down"], cx);
    assert_eq!(active(&opened, cx), Some((2, 1)));
}

#[gpui_kit::test]
fn a_click_makes_a_cell_active(cx: &mut TestAppContext) {
    let opened = run(script().rows(50), cx);
    opened.look(cx, |window, cx| window.click(cell(3, 2), cx));
    assert_eq!(active(&opened, cx), Some((3, 2)));
    press(&opened, &["up"], cx);
    assert_eq!(active(&opened, cx), Some((2, 2)));
    // The number of a row is no value.
    opened.look(cx, |window, cx| window.click(cell(5, 0), cx));
    assert_eq!(active(&opened, cx), Some((2, 2)));
}

/// Copying and a menu of its own come with S6. Until then nothing may hint at them, and the key opens the menu of the
/// tab, as everywhere in it.
#[gpui_kit::test]
fn a_right_click_opens_nothing(cx: &mut TestAppContext) {
    let opened = run(script().rows(50), cx);
    press(&opened, &["f6"], cx);
    opened.look(cx, |window, cx| {
        window.right_click(cell(3, 2), cx);
        assert!(window.try_find("popup-menu").is_none());
        assert!(has_focus(window, "table"));
    });
    press(&opened, &["shift-f10"], cx);
    opened.look(cx, |window, _| {
        let entries = window.find_all_by_role(Role::MenuItem);
        assert_eq!(entries[0].label(), Some("Rename"));
    });
    press(&opened, &["escape"], cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "table")));
}

#[gpui_kit::test]
fn a_million_rows_reach_the_last_one_and_slow_scrolling_works_there(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    opened.connector.on("SELECT 1", script().rows(1_000_000));
    let tab = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].clone());
    let command = tandem_core::Command::RunTab {
        tab: tab.id,
        revision: tab.revision,
        target: tandem_core::RunTarget::All,
        limits: RunLimits::rows(RunLimits::MOST_ROWS),
        reason: None,
    };
    opened.send(cx, command).unwrap();
    for _ in 0..200 {
        opened.settle(cx);
        opened.pass(cx, Duration::from_millis(20));
        let state = says(&opened, "run-state", cx).unwrap_or_default();
        if state.ends_with("all loaded") {
            break;
        }
    }
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("1,000,000 rows, all loaded")
    );
    press(&opened, &["f6", "secondary-down"], cx);
    let last = |window: &Window| window.try_find(cell(999_999, 1));
    opened.look(cx, |window, cx| {
        let before = last(window).unwrap();
        assert_eq!(before.label(), Some("1000000"));
        assert!(before.visible());
        let before = before.bounds().top();
        // Each of these alone is less than the position can hold there.
        for _ in 0..40 {
            let slow = ScrollDelta::Pixels(point(px(0.), px(0.3)));
            window.scroll("table", slow, cx);
        }
        let moved = last(window).map(|cell| cell.bounds().top() - before);
        let moved = moved.unwrap();
        assert!((px(10.)..px(14.)).contains(&moved), "{moved}");
    });
}

#[gpui_kit::test]
fn the_width_of_a_column_is_decided_once_and_then_by_the_person(cx: &mut TestAppContext) {
    let gate = Gate::new();
    let texts =
        |text: String| move |_| records(vec![Arc::new(StringArray::from(vec![text.clone()]))]);
    let made = script()
        .made(vec![texts_column()], 1, texts("short".into()))
        .hold(&gate)
        .made(vec![texts_column()], 1, texts("long ".repeat(20)));
    let opened = run(made, cx);
    let before = width(&opened, 1, cx);
    gate.open();
    opened.settle(cx);
    assert!(says(&opened, cell(1, 1), cx).unwrap().starts_with("long"));
    assert_eq!(width(&opened, 1, cx), before, "nothing jumps");

    press(&opened, &["f6", "alt-right"], cx);
    let wider = width(&opened, 1, cx);
    assert!(wider > before);
    press(&opened, &["alt-left"], cx);
    assert_eq!(width(&opened, 1, cx), before);
    press(&opened, &["alt-down"], cx);
    let fitted = width(&opened, 1, cx);
    assert!(fitted > wider, "{fitted}");

    // The same columns again. What the person has chosen stays.
    press(&opened, &["f6", "secondary-enter"], cx);
    assert_eq!(width(&opened, 1, cx), fitted);
}

fn texts_column() -> ColumnMeta {
    texts("note")
}

#[gpui_kit::test]
fn a_person_loads_all_rows_step_by_step(cx: &mut TestAppContext) {
    let opened = run(script().rows(1_250), cx);
    let state = "500 rows, more available";
    assert_eq!(says(&opened, "run-state", cx).as_deref(), Some(state));
    press(&opened, &["f6", "down", "alt-right"], cx);
    let chosen = width(&opened, 1, cx);
    opened.look(cx, |window, cx| window.click("load-more", cx));
    arrive(&opened, cx);
    let state = says(&opened, "run-state", cx);
    assert_eq!(state.as_deref(), Some("1,000 rows, more available"));
    assert_eq!(active(&opened, cx), Some((1, 1)), "nobody has moved it");
    assert_eq!(width(&opened, 1, cx), chosen);
    opened.look(cx, |window, cx| window.click("load-more", cx));
    arrive(&opened, cx);
    let state = says(&opened, "run-state", cx);
    assert_eq!(state.as_deref(), Some("1,250 rows, all loaded"));
    for button in ["load-more", "rerun", "run-again"] {
        assert!(!there(&opened, button, cx), "{button}");
    }
    assert_eq!(opened.connector.statements().len(), 1);
}

/// As in the time that stands there at the end, or it would jump.
#[gpui_kit::test]
fn the_time_of_a_run_goes_on_after_load_more_without_the_pause(cx: &mut TestAppContext) {
    let (first, more) = (Gate::new(), Gate::new());
    let slow = script().hold(&first).rows(600).hold(&more).rows(500);
    let opened = run(slow, cx);
    opened.pass(cx, SECOND * 4);
    first.open();
    arrive(&opened, cx);
    opened.pass(cx, SECOND * 8);
    opened.look(cx, |window, cx| window.click("load-more", cx));
    opened.pass(cx, SECOND * 2);
    let time = says(&opened, "run-more", cx);
    let time = time.as_deref().unwrap_or_default();
    assert!(time.starts_with("Running for 6."), "{time}");
}

#[gpui_kit::test]
fn loading_more_needs_no_mouse_and_gives_the_keys_back_to_the_rows(cx: &mut TestAppContext) {
    let opened = run(script().rows(750), cx);
    press(&opened, &["f6"], cx);
    opened.look(cx, |window, cx| {
        assert!(has_focus(window, "table"));
        window.focus_prev(cx);
        window.render_frame(cx);
        assert!(has_focus(window, "load-more"));
        window.press("enter", cx);
    });
    arrive(&opened, cx);
    let state = says(&opened, "run-state", cx);
    assert_eq!(state.as_deref(), Some("750 rows, all loaded"));
    opened.look(cx, |window, _| assert!(has_focus(window, "table")));
}

#[gpui_kit::test]
fn after_a_minute_only_a_rerun_gets_more(cx: &mut TestAppContext) {
    let opened = run(script().rows(1_250), cx);
    opened.pass(cx, SECOND * 8);
    bar_says(
        &opened,
        "500 rows, more available",
        "More can be loaded for 52 s.",
        cx,
    );
    opened.pass(cx, SECOND * 53);
    bar_says(
        &opened,
        "500 rows, more available",
        "Rows may differ after a rerun.",
        cx,
    );
    assert!(!there(&opened, "load-more", cx));
    opened.look(cx, |window, cx| {
        let button = window.find("rerun");
        assert_eq!(button.label(), Some("Rerun to load more"));
        window.click("rerun", cx);
    });
    arrive(&opened, cx);
    let state = says(&opened, "run-state", cx);
    assert_eq!(state.as_deref(), Some("1,000 rows, more available"));
    assert_eq!(opened.connector.statements(), ["SELECT 1", "SELECT 1"]);
}

/// Or every rerun would double what the next "Load more" brings.
#[gpui_kit::test]
fn load_more_brings_500_rows_also_after_a_rerun(cx: &mut TestAppContext) {
    let opened = run(script().rows(10_000), cx);
    let mut said = Vec::new();
    for button in ["load-more", "rerun", "load-more", "rerun", "load-more"] {
        if button == "rerun" {
            opened.pass(cx, SECOND * 61);
        }
        opened.look(cx, |window, cx| window.click(button, cx));
        arrive(&opened, cx);
        said.extend(says(&opened, "run-state", cx));
    }
    let expected = ["1,000", "1,500", "2,000", "2,500", "3,000"];
    assert_eq!(
        said,
        expected.map(|rows| format!("{rows} rows, more available"))
    );
}

/// A rerun must send the statement of the rows, also when the text around it is another one now.
#[gpui_kit::test]
fn a_rerun_sends_the_same_statement_or_nothing(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    opened.connector.on("SELECT 1", script().rows(1_250));
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(says(&opened, "run-older", cx), None);
    press(&opened, &["home"], cx);
    paste(&opened, "SELECT 2;\n", cx);
    opened.pass(cx, SECOND * 61);
    let older = says(&opened, "run-older", cx).unwrap();
    assert!(older.starts_with("Result of revision "), "{older}");
    assert!(older.ends_with("The text has changed since."), "{older}");
    opened.look(cx, |window, cx| window.click("rerun", cx));
    arrive(&opened, cx);
    assert_eq!(opened.connector.statements(), ["SELECT 1", "SELECT 1"]);

    // Without its neighbour it is still one.
    press(&opened, &["secondary-home", "shift-down"], cx);
    press(&opened, &["backspace"], cx);
    opened.pass(cx, SECOND * 61);
    assert!(there(&opened, "run-older", cx));
    opened.look(cx, |window, cx| window.click("rerun", cx));
    arrive(&opened, cx);
    assert_eq!(opened.connector.statements(), ["SELECT 1"; 3]);

    opened.pass(cx, SECOND * 61);
    press(&opened, &["secondary-a", "x"], cx);
    let more = says(&opened, "run-more", cx).unwrap();
    assert!(more.ends_with(" ms"), "{more}");
    assert!(!there(&opened, "rerun", cx));
}

/// Its letters may still stand there. What counts is what Run would make of them.
#[gpui_kit::test]
fn what_is_no_statement_any_more_cannot_run_again(cx: &mut TestAppContext) {
    let one = "SELECT * FROM orders WHERE id = 1";
    for button in ["rerun", "run-again"] {
        let opened = a_tab_with(one, cx);
        let script = match button {
            "rerun" => script().rows(1_250),
            _ => script().rows(3).wait(SECOND * 60),
        };
        opened.connector.on(one, script);
        press(&opened, &["secondary-enter"], cx);
        match button {
            "rerun" => opened.pass(cx, SECOND * 61),
            _ => {
                press(&opened, &["secondary-."], cx);
                opened.pass(cx, SECOND * 6);
            }
        }
        for (key, typed) in [
            ("end", "2"),
            ("end", " OR true"),
            ("home", "INSERT INTO archive "),
            ("home", "-- "),
            ("secondary-a", "SELECT 'SELECT * FROM orders WHERE id = 1'"),
        ] {
            let what = format!("{typed:?}, {button}");
            assert!(there(&opened, button, cx), "{what}");
            press(&opened, &[key], cx);
            paste(&opened, typed, cx);
            // Nobody has read the new text yet, and somebody is fast.
            opened.look(cx, |window, cx| {
                if window.try_find(button).is_some() {
                    window.click(button, cx);
                }
            });
            arrive(&opened, cx);
            assert_eq!(opened.connector.statements(), [one], "{what}");
            assert!(!there(&opened, button, cx), "{what}");
            assert!(there(&opened, "run-older", cx), "{what}");
            assert!(there(&opened, cell(0, 1), cx), "{what}");

            press(&opened, &["secondary-z"], cx);
            assert!(!there(&opened, "run-older", cx), "{what}");
        }
        opened.look(cx, |window, cx| window.click(button, cx));
        arrive(&opened, cx);
        assert_eq!(opened.connector.statements(), [one, one], "{button}");
    }
}

/// The keys of the tab must go somewhere when the button under them is gone.
#[gpui_kit::test]
fn an_edit_that_takes_the_button_away_gives_the_keys_to_the_rows(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    let stopped = script().rows(3).wait(SECOND * 60);
    opened.connector.on("SELECT 1", stopped);
    press(&opened, &["secondary-enter", "secondary-."], cx);
    opened.pass(cx, SECOND * 6);
    press(&opened, &["f6"], cx);
    opened.look(cx, |window, cx| {
        window.focus_prev(cx);
        window.render_frame(cx);
        assert!(has_focus(window, "run-again"));
    });
    // Somebody else, such as an agent.
    let tab = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].clone());
    let edit = TextEdit {
        range: TextRange::new(8, 8),
        text: "2".into(),
    };
    let sent = opened.send(
        cx,
        Command::EditTab {
            tab: tab.id,
            base_revision: tab.revision,
            edits: vec![edit],
        },
    );
    assert!(sent.is_ok());
    arrive(&opened, cx);
    assert!(!there(&opened, "run-again", cx));
    opened.look(cx, |window, _| assert!(has_focus(window, "table")));
}

#[gpui_kit::test]
fn a_piece_of_a_statement_runs_again_only_while_nobody_changes_the_text(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1 + 1", cx);
    opened.connector.on("SELECT 1", script().rows(1_250));
    press(&opened, &["end", "left", "left", "left", "left"], cx);
    press(&opened, &["shift-home", "secondary-enter"], cx);
    opened.pass(cx, SECOND * 61);
    opened.look(cx, |window, cx| window.click("rerun", cx));
    arrive(&opened, cx);
    assert_eq!(opened.connector.statements(), ["SELECT 1", "SELECT 1"]);
    opened.pass(cx, SECOND * 61);
    assert!(there(&opened, "rerun", cx));
    press(&opened, &["end"], cx);
    paste(&opened, ";\nSELECT 2", cx);
    assert!(!there(&opened, "rerun", cx));
    assert!(there(&opened, "run-older", cx));
}

/// Nobody can load so many that one tab would hold more than it may, and the bar must not say otherwise.
#[gpui_kit::test]
fn the_bar_promises_only_what_its_button_does(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    opened.connector.on("SELECT 1", script().rows(1_000_001));
    let workspace = |desk: &tandem_app::desk::Desk| desk.workspace().tabs()[0].clone();
    let tab = opened.desk.read_with(cx, |desk, _| workspace(desk));
    let sent = opened.send(
        cx,
        Command::RunTab {
            tab: tab.id,
            revision: tab.revision,
            target: RunTarget::All,
            limits: RunLimits::rows(600_000),
            reason: None,
        },
    );
    assert!(sent.is_ok());
    for _ in 0..500 {
        opened.settle(cx);
        opened.pass(cx, Duration::from_millis(20));
        if there(&opened, "rerun", cx) {
            break;
        }
    }
    bar_says(
        &opened,
        "600,000 rows, more available",
        "Rows may differ after a rerun.",
        cx,
    );
    press(&opened, &["secondary-a", "x"], cx);
    assert!(!there(&opened, "rerun", cx));
    let more = says(&opened, "run-more", cx).unwrap();
    assert!(more.ends_with("ms") || more.ends_with(" s"), "{more}");
    assert!(!more.contains("loaded for"), "{more}");
}

#[gpui_kit::test]
fn rows_of_the_run_before_say_so_at_once_and_go_when_the_next_one_answers(cx: &mut TestAppContext) {
    let opened = run(script().rows(7), cx);
    assert!(there(&opened, cell(0, 1), cx));
    let gate = Gate::new();
    let next = script().hold(&gate).text(["note"], &[[Some("new")]]);
    opened.connector.on("SELECT 1", next);
    opened.look(cx, |window, cx| window.press("secondary-enter", cx));
    let before = Some("These 7 rows are from an earlier run, just now.");
    opened.without_runtime(cx, |cx, opened| {
        assert_eq!(says(opened, "rows-before", cx).as_deref(), before);
        assert!(there(opened, cell(0, 1), cx));
        assert!(!there(opened, ("status", 0usize), cx));
    });
    opened.settle(cx);
    assert_eq!(says(&opened, "rows-before", cx).as_deref(), before);
    gate.open();
    opened.settle(cx);
    assert!(!there(&opened, "rows-before", cx));
    assert_eq!(says(&opened, cell(0, 1), cx).as_deref(), Some("new"));
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("1 row, all loaded")
    );
}

#[gpui_kit::test]
fn an_empty_result_shows_its_columns_and_says_that_it_is_empty(cx: &mut TestAppContext) {
    let none: &[[Option<&str>; 2]] = &[];
    let opened = run(script().text(["id", "note"], none), cx);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("0 rows, all loaded")
    );
    assert_eq!(
        says(&opened, "rows-empty", cx).as_deref(),
        Some("No rows match")
    );
    let more = says(&opened, "rows-empty-more", cx).unwrap();
    assert!(more.ends_with("and returned 0 rows."), "{more}");
    assert_eq!(
        says(&opened, ("col-header", 2usize), cx).as_deref(),
        Some("note, text")
    );
    // No key breaks anything where there is nothing to go to.
    press(
        &opened,
        &[
            "f6",
            "down",
            "end",
            "secondary-down",
            "alt-right",
            "alt-down",
        ],
        cx,
    );
}

#[gpui_kit::test]
fn a_statement_without_a_result_says_that_it_ran(cx: &mut TestAppContext) {
    let set = "SET application_name = 'x'";
    let opened = a_tab_with(set, cx);
    opened.connector.on(set, script());
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("SET is done")
    );
    let more = says(&opened, "run-more", cx).unwrap();
    assert!(more.ends_with("and returned no rows."), "{more}");
    assert!(!there(&opened, "table", cx));
    // "0 rows, all loaded" would be true of a query that found nothing.
    assert_eq!(
        says(&opened, ("status", 0usize), cx).as_deref(),
        Some("SET is done")
    );
}

#[gpui_kit::test]
fn rows_that_had_arrived_stay_when_a_run_ends_early(cx: &mut TestAppContext) {
    let wrong = script()
        .rows(300)
        .fail(database_error("22012", "division by zero"));
    let lost = script().rows(300).lose_connection();
    for (script, button) in [(wrong, None), (lost, Some("Connect and run again"))] {
        let opened = run(script, cx);
        bar_says(&opened, "Failed after 300 rows", "", cx);
        assert!(there(&opened, cell(0, 1), cx));
        // What it was and what can be done stands below the rows, and only there.
        assert!(there(&opened, "error", cx));
        assert!(!there(&opened, "run-again", cx));
        assert_eq!(says(&opened, "error-again", cx).as_deref(), button);
    }
    let opened = run(script().rows(300).wait(SECOND * 60), cx);
    press(&opened, &["secondary-."], cx);
    opened.pass(cx, SECOND * 6);
    let title = says(&opened, "run-state", cx).unwrap();
    assert!(title.starts_with("Cancelled after"), "{title}");
    assert!(there(&opened, "run-again", cx));
    assert!(there(&opened, cell(0, 1), cx));
}

#[gpui_kit::test]
fn a_result_that_reaches_the_cap_stops_and_says_so(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    opened
        .desk
        .update(cx, |desk, _| desk.runtime().keep_results_within(1 << 20));
    // The first batch has room, and the second has not.
    let wide = |rows: std::ops::Range<u64>| {
        let rows = rows.map(|_| "x".repeat(3_000));
        records(vec![Arc::new(StringArray::from_iter_values(rows))])
    };
    let columns = || vec![texts("note")];
    let wide = script()
        .made(columns(), 200, wide)
        .made(columns(), 200, wide);
    opened.connector.on("SELECT 1", wide);
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, SECOND * 3);
    let title = says(&opened, "run-state", cx).unwrap();
    assert!(title.starts_with("Stopped after "), "{title}");
    let more = says(&opened, "run-more", cx).unwrap();
    assert!(more.contains("memory"), "{more}");
    assert!(there(&opened, cell(0, 1), cx));
}

/// Nobody knows what the statement found, or whether it has stopped.
#[gpui_kit::test]
fn a_cancel_without_an_answer_does_not_say_that_no_rows_match(cx: &mut TestAppContext) {
    let none: &[[Option<&str>; 1]] = &[];
    for silent in [script(), script().text(["note"], none)] {
        let opened = run(silent.deaf().hang(), cx);
        opened.pass(cx, SECOND);
        press(&opened, &["secondary-."], cx);
        opened.pass(cx, SECOND * 6);
        bar_says(
            &opened,
            "Cancel got no answer",
            "orders-dev did not react for 5 s, so Tandem closed the connection. The statement may still run there. \
             No rows had arrived.",
            cx,
        );
        assert!(!there(&opened, "rows-empty", cx));
    }

    // With rows there is a button, and it needs the statement to stand there still.
    let opened = run(script().rows(500).deaf().hang(), cx);
    opened.pass(cx, SECOND);
    press(&opened, &["secondary-."], cx);
    opened.pass(cx, SECOND * 6);
    assert!(there(&opened, "run-again", cx));
    opened.look(cx, |window, cx| window.click("editor", cx));
    press(&opened, &["secondary-end"], cx);
    opened.look(cx, |window, cx| window.input("2", cx));
    opened.pass(cx, SECOND);
    assert!(!there(&opened, "run-again", cx));
}

/// There were rows, and not one of them had room. "No rows match" would be wrong.
#[gpui_kit::test]
fn rows_without_room_are_not_called_no_rows(cx: &mut TestAppContext) {
    let wide = |rows| texts_of(rows, "x".repeat(1_750));
    let (title, more) = (
        "No room for a single row. Run again to load.",
        "The statement returned rows, but other results fill the memory, or the first row alone is too large for it.",
    );

    // The result on the screen keeps its rows, whatever arrives behind it.
    let opened = a_tab_with("SELECT 1", cx);
    opened
        .desk
        .update(cx, |desk, _| desk.runtime().keep_results_within(1 << 20));
    let gate = Gate::new();
    opened.connector.on("SELECT 1", wide(500));
    let second = script().hold(&gate).made(vec![texts("note")], 400, |rows| {
        let rows = rows.map(|_| "y".repeat(1_750));
        records(vec![Arc::new(StringArray::from_iter_values(rows))])
    });
    opened.connector.on("SELECT 2", second);
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, SECOND * 3);
    press(&opened, &["secondary-t"], cx);
    paste(&opened, "SELECT 2", cx);
    press(&opened, &["secondary-enter", "ctrl-shift-tab"], cx);
    gate.open();
    opened.pass(cx, SECOND * 3);
    press(&opened, &["ctrl-tab"], cx);
    bar_says(&opened, title, more, cx);
    assert!(!there(&opened, "rows-empty", cx));
    opened.connector.on("SELECT 2", wide(400));
    opened.look(cx, |window, cx| window.click("run-again", cx));
    opened.pass(cx, SECOND * 3);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("400 rows, all loaded")
    );

    // One cell alone.
    let opened = a_tab_with("SELECT 1", cx);
    opened
        .desk
        .update(cx, |desk, _| desk.runtime().keep_results_within(1 << 20));
    let large = texts_of(1, "x".repeat(3 << 20));
    opened.connector.on("SELECT 1", large);
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, SECOND * 3);
    bar_says(&opened, title, more, cx);
    assert!(!there(&opened, "rows-empty", cx));
}

#[gpui_kit::test]
fn an_error_stays_when_its_rows_have_to_go(cx: &mut TestAppContext) {
    let many = || texts_of(400, "x".repeat(1_750));
    let failed = many().fail(database_error("22012", "division by zero"));
    let opened = a_tab_with("SELECT 1", cx);
    opened
        .desk
        .update(cx, |desk, _| desk.runtime().keep_results_within(1 << 20));
    opened.connector.on("SELECT 1", failed);
    opened.connector.on("SELECT 2", many());
    press(&opened, &["secondary-enter"], cx);
    press(&opened, &["secondary-t"], cx);
    paste(&opened, "SELECT 2", cx);
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, SECOND * 3);
    press(&opened, &["ctrl-shift-tab"], cx);
    let gone = "It had 400 rows. Newer results needed the space.";
    bar_says(&opened, "No longer in memory", gone, cx);
    assert!(there(&opened, "error-said", cx));
    assert!(!there(&opened, "run-again", cx), "it would fail again");
}

/// A tab that is not on top gives its rows away when another one needs the room, and says so when it is back.
#[gpui_kit::test]
fn a_hidden_result_makes_room_and_runs_again(cx: &mut TestAppContext) {
    let wide = || texts_of(400, "x".repeat(1_750));
    let opened = a_tab_with("SELECT 1", cx);
    opened
        .desk
        .update(cx, |desk, _| desk.runtime().keep_results_within(1 << 20));
    opened.connector.on("SELECT 1", wide());
    opened.connector.on("SELECT 2", wide());
    press(&opened, &["secondary-enter"], cx);
    assert!(there(&opened, cell(0, 1), cx));
    press(&opened, &["secondary-t"], cx);
    paste(&opened, "SELECT 2", cx);
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, SECOND * 3);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("400 rows, all loaded"),
        "the hidden tab has let go of its rows"
    );
    press(&opened, &["ctrl-shift-tab"], cx);
    bar_says(
        &opened,
        "No longer in memory. Run again to load.",
        "It had 400 rows. Newer results needed the space.",
        cx,
    );
    assert!(!there(&opened, "table", cx));
    opened.look(cx, |window, cx| window.click("run-again", cx));
    opened.pass(cx, SECOND * 3);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("400 rows, all loaded")
    );
}

#[gpui_kit::test]
fn each_tab_keeps_its_place(cx: &mut TestAppContext) {
    let opened = run(script().rows(500), cx);
    press(
        &opened,
        &["f6", "secondary-down", "up", "right", "alt-right"],
        cx,
    );
    let chosen = width(&opened, 2, cx);
    press(&opened, &["secondary-t"], cx);
    assert!(!there(&opened, "table", cx));
    press(&opened, &["ctrl-shift-tab"], cx);
    opened.look(cx, |window, _| assert!(is_active(window, 498, 2)));
    assert_eq!(width(&opened, 2, cx), chosen);
}

#[gpui_kit::test]
fn f6_goes_from_the_text_to_the_results_and_back(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT 1", cx);
    opened.connector.on("SELECT 1", script().rows(3));
    press(&opened, &["f6"], cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "grid")));
    press(&opened, &["f6", "secondary-enter", "f6"], cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "table")));
    press(&opened, &["f6"], cx);
    opened.look(cx, |window, _| assert!(!has_focus(window, "table")));
}

#[gpui_kit::test]
fn whoever_runs_from_the_rows_stays_in_them(cx: &mut TestAppContext) {
    let opened = run(script().rows(3), cx);
    press(&opened, &["f6", "down", "secondary-enter"], cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "table")));
    assert_eq!(
        active(&opened, cx),
        Some((0, 1)),
        "other rows, from the top"
    );
}

#[gpui_kit::test]
fn the_status_bar_says_how_many_rows_and_how_long(cx: &mut TestAppContext) {
    let opened = run(script().wait(SECOND / 5).rows(34), cx);
    opened.pass(cx, SECOND);
    assert_eq!(
        says(&opened, ("status", 0usize), cx).as_deref(),
        Some("34 rows, all loaded")
    );
    let took = says(&opened, ("status", 1usize), cx).unwrap();
    assert!(took.ends_with(" ms"), "{took}");

    let wrong = database_error("22012", "division by zero");
    let opened = run(script().rows(300).fail(wrong), cx);
    let said = says(&opened, ("status", 0usize), cx);
    assert_eq!(said.as_deref(), Some("Failed after 300 rows"));
}

// ------------------------------------------------------------ the rows of the run before

const BEFORE: &str = "These 3 rows are from an earlier run, just now.";

/// Three rows that the human has gone into, and then another run of the same statement, which does what `script` says.
fn rows_and_another_run(script_2: Script, cx: &mut TestAppContext) -> Opened {
    let opened = run(script().rows(3), cx);
    press(&opened, &["f6", "down", "down"], cx);
    assert_eq!(active(&opened, cx), Some((2, 1)));
    opened.connector.on("SELECT 1", script_2);
    press(&opened, &["secondary-enter"], cx);
    opened
}

/// RUN-1, GRID-1: the rows are still true, and they took time to get.
#[gpui_kit::test]
fn rows_stay_while_no_run_brings_an_answer(cx: &mut TestAppContext) {
    let opened = rows_and_another_run(script().lose_connection(), cx);
    let here = |opened: &Opened, cx: &mut TestAppContext| {
        assert_eq!(says(opened, "rows-before", cx).as_deref(), Some(BEFORE));
        assert_eq!(active(opened, cx), Some((2, 1)), "the place in the rows");
        let [words, bar, rows] = ["run", "results-bar", "table"]
            .map(|id| opened.look(cx, |window, _| window.find(id).bounds()));
        assert!(words.bottom() <= bar.top() && bar.bottom() <= rows.top());
    };
    here(&opened, cx);
    assert!(there(&opened, "error-how-far", cx));

    let error = connect_error(ConnectCause::UnknownHost);
    opened.connector.on_connect(script().fail(error));
    press(&opened, &["secondary-enter"], cx);
    here(&opened, cx);
    assert!(there(&opened, "error-how-far", cx));
    assert!(!there(&opened, "run-state", cx), "nothing says it twice");

    opened.connector.on_connect(script().hang());
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(says(&opened, "rows-before", cx).as_deref(), Some(BEFORE));
    assert!(!there(&opened, "run", cx), "one line says that it connects");
    press(&opened, &["secondary-."], cx);
    here(&opened, cx);

    // The keys still go to the rows, and the first answer takes their place.
    press(&opened, &["up"], cx);
    assert_eq!(active(&opened, cx), Some((1, 1)));
    opened.connector.on_connect(script());
    opened.connector.on("SELECT 1", script().rows(2));
    press(&opened, &["secondary-enter"], cx);
    assert_eq!(
        says(&opened, "run-state", cx).as_deref(),
        Some("2 rows, all loaded")
    );
    assert!(!there(&opened, "rows-before", cx) && !there(&opened, "run", cx));
}

/// The question for another one stands above the rows, also after the human has given up.
#[gpui_kit::test]
fn rows_stay_when_a_password_is_wrong(cx: &mut TestAppContext) {
    let opened = rows_and_another_run(script().lose_connection(), cx);
    let error = connect_error(ConnectCause::WrongPassword);
    opened.connector.on_connect(script().fail(error));
    press(&opened, &["secondary-enter"], cx);
    for end in [None, Some("secondary-.")] {
        end.inspect(|key| press(&opened, &[key], cx));
        assert!(there(&opened, "run", cx), "{end:?}");
        assert_eq!(says(&opened, "rows-before", cx).as_deref(), Some(BEFORE));
        assert!(there(&opened, cell(2, 1), cx), "{end:?}");
    }
}

/// It is not sent at all.
#[gpui_kit::test]
fn rows_stay_when_a_check_refuses_the_next_statement(cx: &mut TestAppContext) {
    let opened = rows_and_another_run(script().fail(RunError::Refused(Refusal::OnlyReads)), cx);
    assert_eq!(says(&opened, "rows-before", cx).as_deref(), Some(BEFORE));
    assert!(there(&opened, "error-how-far", cx) && there(&opened, cell(2, 1), cx));
}

/// An answer of the server is about the statement as it is now, so nothing of an earlier one stands beside it.
#[gpui_kit::test]
fn rows_go_when_the_server_answers_with_an_error(cx: &mut TestAppContext) {
    let error = database_error("42P01", "relation \"orders\" does not exist");
    let opened = rows_and_another_run(script().fail(error), cx);
    assert!(says(&opened, "error-how-far", cx).is_some());
    assert!(!there(&opened, "rows-before", cx) && !there(&opened, cell(0, 1), cx));
}

#[gpui_kit::test]
fn rows_stay_while_the_next_run_works_and_when_it_is_cancelled(cx: &mut TestAppContext) {
    let gate = Gate::new();
    let opened = rows_and_another_run(script().hold(&gate).rows(2), cx);
    let (first, bar) = opened.look(cx, |window, _| {
        let bounds = |id| window.find(id).bounds();
        (bounds("results-bar"), bounds("grid"))
    });
    assert_eq!(first.top() - bar.top(), px(1.), "nothing pushes them down");
    let works = says(&opened, "run-state", cx).unwrap();
    assert!(works.starts_with("Running for "), "{works}");
    assert_eq!(says(&opened, "rows-before", cx).as_deref(), Some(BEFORE));
    assert!(there(&opened, cell(2, 1), cx));

    press(&opened, &["secondary-."], cx);
    let words = ["run-state", "rows-before"].map(|id| says(&opened, id, cx).unwrap());
    assert!(words[0].starts_with("Cancelled after "), "{words:?}");
    assert_eq!(words[1], BEFORE);
    assert!(there(&opened, cell(2, 1), cx));
}
