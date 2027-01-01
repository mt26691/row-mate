use std::sync::Arc;
use std::thread;

use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Float64Array, Int8Array, Int16Array, Int32Array,
    Int64Array, LargeStringArray, RecordBatch, StringArray, StringViewArray,
    TimestampMicrosecondArray, TimestampNanosecondArray, UInt8Array, UInt16Array, UInt32Array,
    UInt64Array,
};
use tandem_connector_api::ColumnKind;

use super::*;

const RUN: RunId = RunId::new(1);

fn column() -> ColumnMeta {
    ColumnMeta {
        name: "x".into(),
        type_name: "text".into(),
        kind: ColumnKind::Text,
    }
}

fn batch(values: ArrayRef) -> RowBatch {
    RecordBatch::try_from_iter_with_nullable([("", values, true)])
        .unwrap()
        .into()
}

fn numbers(values: Vec<i64>) -> RowBatch {
    batch(Arc::new(Int64Array::from(values)))
}

fn result(columns: usize) -> (HumanResults, Arc<Rows>, Writer) {
    let mut results = HumanResults::default();
    let rows = results.expect(RUN);
    rows.describe(vec![column(); columns]).unwrap();
    let (evicted, _) = tokio::sync::mpsc::unbounded_channel();
    let store = Store::new(results.memory.clone(), evicted);
    (results, rows.clone(), Writer::new(Arc::new(store), rows))
}

fn append(writer: &mut Writer, batch: RowBatch) {
    let parcel = writer.pack(batch);
    assert!(writer.has_room_for(&parcel));
    writer.add(parcel);
}

#[test]
fn every_type_that_is_accepted_is_shown_as_it_is() {
    let in_utc = TimestampMicrosecondArray::from(vec![None, Some(7)]).with_timezone("UTC");
    let cases: [(ArrayRef, Cell<'_>); 14] = [
        (
            Arc::new(BooleanArray::from(vec![None, Some(true)])),
            Cell::Boolean(true),
        ),
        (
            Arc::new(Int8Array::from(vec![None, Some(i8::MIN)])),
            Cell::Integer(-128),
        ),
        (
            Arc::new(Int16Array::from(vec![None, Some(i16::MIN)])),
            Cell::Integer(-32_768),
        ),
        (
            Arc::new(Int32Array::from(vec![None, Some(i32::MIN)])),
            Cell::Integer(-2_147_483_648),
        ),
        (
            Arc::new(Int64Array::from(vec![None, Some(i64::MIN)])),
            Cell::Integer(i64::MIN),
        ),
        (
            Arc::new(UInt8Array::from(vec![None, Some(u8::MAX)])),
            Cell::Integer(255),
        ),
        (
            Arc::new(UInt16Array::from(vec![None, Some(u16::MAX)])),
            Cell::Integer(65_535),
        ),
        (
            Arc::new(UInt32Array::from(vec![None, Some(u32::MAX)])),
            Cell::Integer(4_294_967_295),
        ),
        (
            Arc::new(Date32Array::from(vec![None, Some(-1)])),
            Cell::Date(-1),
        ),
        (
            Arc::new(TimestampMicrosecondArray::from(vec![None, Some(-7)])),
            Cell::Timestamp(-7),
        ),
        (Arc::new(in_utc), Cell::Timestamp(7)),
        (
            Arc::new(StringArray::from(vec![None, Some("")])),
            Cell::Text(""),
        ),
        (
            Arc::new(LargeStringArray::from(vec![None, Some("NULL")])),
            Cell::Text("NULL"),
        ),
        (
            Arc::new(StringViewArray::from(vec![None, Some("một dòng\n")])),
            Cell::Text("một dòng\n"),
        ),
    ];
    for (values, expected) in cases {
        let (results, rows, mut writer) = result(1);
        let batch = batch(values);
        assert!(rows.accept(&batch), "{expected:?}");
        append(&mut writer, batch);
        let seen = results.rows(RUN).unwrap();
        assert_eq!(seen.cell(0, 0), Some(Cell::Null));
        assert_eq!(seen.cell(1, 0), Some(expected));
    }
}

#[test]
fn a_type_that_would_lose_something_is_not_accepted() {
    let unknown: [ArrayRef; 3] = [
        Arc::new(Float64Array::from(vec![1.5])),
        Arc::new(UInt64Array::from(vec![u64::MAX])),
        Arc::new(TimestampNanosecondArray::from(vec![1])),
    ];
    let (_, rows, _) = result(1);
    for values in unknown {
        assert!(!rows.accept(&batch(values)));
    }
    let (_, two, _) = result(2);
    assert!(!two.accept(&numbers(vec![1])), "a column is missing");
}

#[test]
fn a_result_is_found_while_the_runtime_keeps_it() {
    let mut results = HumanResults::default();
    let rows = results.expect(RUN);
    assert!(results.rows(RUN).is_none(), "its columns are not known yet");
    rows.describe(vec![column()]).unwrap();
    assert!(results.rows(RUN).unwrap().is_empty());
    assert!(results.rows(RunId::new(2)).is_none());
    drop(rows);
    assert!(results.rows(RUN).is_none(), "it went from memory");
}

#[test]
fn what_was_read_once_stays_as_it_was() {
    let (results, _, mut writer) = result(1);
    append(&mut writer, numbers(vec![1, 2]));
    let before = results.rows(RUN).unwrap();
    append(&mut writer, numbers(vec![3, 4]));
    assert_eq!((before.len(), before.cell(2, 0)), (2, None));
    let after = results.rows(RUN).unwrap();
    assert_eq!((after.len(), after.cell(2, 0)), (4, Some(Cell::Integer(3))));
}

#[test]
fn batches_of_any_size_are_one_list() {
    let (results, _, mut writer) = result(1);
    let mut next = 0;
    for size in [3, 0, 1, 500, 2, 0, 41] {
        append(&mut writer, numbers((next..next + size).collect()));
        next += size;
    }
    let rows = results.rows(RUN).unwrap();
    assert_eq!(rows.len() as i64, next);
    for row in 0..rows.len() {
        assert_eq!(rows.cell(row, 0), Some(Cell::Integer(row as i64)));
    }
}

#[test]
fn a_reader_never_sees_less_than_before_or_a_hole() {
    const BATCHES: i64 = 20_000;
    let (results, _kept, mut writer) = result(1);
    thread::scope(|scope| {
        scope.spawn(move || {
            for number in 0..BATCHES {
                append(&mut writer, numbers(vec![number]));
            }
        });
        let mut seen = 0;
        while seen < BATCHES as usize {
            let rows = results.rows(RUN).unwrap();
            assert!(rows.len() >= seen);
            seen = rows.len();
            if let Some(last) = seen.checked_sub(1) {
                for row in [last, last / 2, 0] {
                    assert_eq!(rows.cell(row, 0), Some(Cell::Integer(row as i64)));
                }
            }
        }
    });
}

#[test]
fn no_value_shows_itself() {
    let (results, _, mut writer) = result(1);
    append(
        &mut writer,
        batch(Arc::new(StringArray::from(vec!["zq-marker"]))),
    );
    let rows = results.rows(RUN).unwrap();
    assert_eq!(format!("{rows:?}"), "ResultRows { rows: 1, columns: 1 }");
    assert_eq!(format!("{:?}", rows.cell(0, 0)), "Some(Text([hidden]))");
}

#[test]
fn a_piece_of_an_array_counts_as_much_as_the_whole() {
    let all = Int64Array::from(vec![7; 100_000]);
    let (results, _kept, mut writer) = result(1);
    append(&mut writer, batch(Arc::new(all.slice(0, 1))));
    let one = results.memory();
    assert!((800_000..801_000).contains(&one), "{one}");

    append(&mut writer, batch(Arc::new(all.slice(1, 50_000))));
    append(&mut writer, batch(Arc::new(all.slice(50_001, 49_999))));
    let three = results.memory();
    assert!(three < 802_000, "but it is there only once: {three}");
}

#[test]
fn nothing_is_counted_any_more_when_everybody_has_let_go() {
    let (mut results, kept, mut writer) = result(1);
    for number in 0..100 {
        append(&mut writer, numbers(vec![number]));
    }
    append(&mut writer, numbers(Vec::new()));
    let held = results.rows(RUN).unwrap();
    let bytes = results.memory();
    assert!(bytes > 100 * 8 * 10, "small batches are expensive: {bytes}");
    drop((kept, writer));
    results.forget(RUN);
    assert_eq!(results.memory(), bytes, "somebody still has them");
    drop(held);
    assert_eq!(results.memory(), 0);
}

#[test]
fn an_empty_batch_costs_nothing() {
    let (results, _kept, mut writer) = result(1);
    for _ in 0..1_000 {
        append(&mut writer, numbers(Vec::new()));
    }
    assert_eq!(results.memory(), 0);
}

#[test]
fn rows_that_arrive_after_nobody_may_see_them_are_given_back_too() {
    let (results, kept, mut writer) = result(1);
    let memory = results.memory.clone();
    append(&mut writer, numbers(vec![1]));
    kept.leave();
    append(&mut writer, numbers(vec![2]));
    assert_eq!(memory.leaving(), memory.used());
    drop((kept, writer));
    // Below zero it would be a huge number, and every run would wait for room that never comes.
    assert_eq!((memory.used(), memory.leaving()), (0, 0));
}

#[test]
fn results_that_are_gone_are_forgotten() {
    let mut results = HumanResults::default();
    for number in 1..100 {
        drop(results.expect(RunId::new(number)));
    }
    assert_eq!(results.by_run.len(), 1);
}
