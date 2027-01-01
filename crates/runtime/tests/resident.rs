//! The number that the runtime keeps about its results, against what the system says about the process. In a program of
//! its own, because other tests would change the second one.
#![cfg(test)]
#![cfg(target_os = "linux")]

#[allow(dead_code)]
#[path = "runtime/odd.rs"]
mod odd;
#[allow(dead_code)]
#[path = "runtime/support.rs"]
mod support;

use std::env;
use std::fs;
use std::process::Command as Program;
use std::sync::Arc;
use std::time::{Duration, Instant};

use odd::{Odd, Way};
use support::App;
use tandem_core::{Extent, RunEnd, RunId, RunLimits, RunTarget};
use tandem_runtime::{Cell, MEMORY_CAP, Workers};
use tandem_testkit::FakeConnector;
use tandem_testkit::arrow::array::{Array, ArrayRef, Int64Array, StringArray, StringBuilder};

const MB: usize = 1024 * 1024;
const FULL: RunEnd = RunEnd::Succeeded(Extent::Memory);

/// Bytes of this process that are in memory, now and at most.
fn resident() -> (usize, usize) {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let value = |name: &str| {
        let line = status.lines().find(|line| line.starts_with(name)).unwrap();
        let number = line.split_whitespace().nth(1).unwrap();
        number.parse::<usize>().unwrap() * 1024
    };
    (value("VmRSS:"), value("VmHWM:"))
}

/// What the statement says is what comes, without an end.
fn make(what: &str, number: usize) -> Option<Vec<ArrayRef>> {
    let integers = |rows: usize| Arc::new(Int64Array::from(vec![number as i64; rows])) as ArrayRef;
    let text = |rows: usize, length: usize| {
        let mut values = StringBuilder::new();
        for row in 0..rows {
            match row % 10 {
                9 => values.append_null(),
                _ => values.append_value("x".repeat(length)),
            }
        }
        Arc::new(values.finish()) as ArrayRef
    };
    Some(match what {
        "narrow integers" => (0..4).map(|_| integers(500)).collect(),
        "wide text" => (0..3).map(|_| text(500, 400)).collect(),
        "tiny batches" => vec![integers(1), text(1, 5)],
        "pieces" => {
            let all = integers(20_000);
            (0..2).map(|at| all.slice(at * 1_000, 500)).collect()
        }
        "huge values" => vec![Arc::new(StringArray::from(vec!["x".repeat(300 * MB)]))],
        "never touched" if number < 50 => {
            // Zeros come from the system without being written, so they are not resident until somebody reads them.
            vec![Arc::new(Int64Array::from(vec![0; 2_000_000]))]
        }
        "never touched" => return None,
        other => panic!("{other}"),
    })
}

struct Desk {
    app: App,
    listener: tokio::runtime::Runtime,
    _workers: Workers,
}

impl Desk {
    fn new(cap: usize) -> Self {
        let workers = Workers::start().unwrap();
        let odd = Odd::new(&FakeConnector::new(), Way::Makes(make));
        let app = App::on(workers.handle(), Arc::new(odd), Arc::default());
        app.runtime().keep_results_within(cap);
        let listener = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        Self {
            app,
            listener,
            _workers: workers,
        }
    }

    fn run(&mut self, what: &str) -> (RunId, RunEnd) {
        let tab = self.app.tab(what);
        let limits = RunLimits::rows(RunLimits::MOST_ROWS);
        let run = self.app.run_this(tab, RunTarget::All, limits);
        let end = self.listener.block_on(self.app.until_over(run));
        (run, end)
    }

    fn counted(&self) -> usize {
        self.app.runtime().results().memory()
    }
}

/// Runs one of the cases below in a process that has done nothing else, and returns what it printed.
fn alone(case: &str) -> String {
    let myself = env::current_exe().unwrap();
    let mut program = Program::new(myself);
    program.args([case, "--exact", "--ignored", "--nocapture"]);
    let output = program.output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{case}: {text}{errors}");
    assert!(text.contains("1 passed"), "{case} did not run: {text}");
    text.lines()
        .filter(|line| line.contains(':') && !line.starts_with("test"))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn the_cap_holds_for_the_process_too() {
    for case in [
        "narrow_integers",
        "wide_text",
        "tiny_batches",
        "pieces",
        "results_that_come_and_go",
        "huge_values",
        "a_cell_far_down",
    ] {
        print!("{}", alone(case));
    }
}

/// Fills the memory with one kind of batch, and compares the two numbers.
fn fill(what: &str, cap: usize) {
    let mut desk = Desk::new(cap);
    let before = resident().0;
    let (_, end) = desk.run(what);
    assert_eq!(end, FULL);
    let (counted, now) = (desk.counted(), resident().0 - before);
    let off = (counted as f64 / now as f64 - 1.0) * 100.0;
    let (counted_mb, now_mb) = (counted / MB, now / MB);
    println!("{what}: counted {counted_mb} MB, resident {now_mb} MB, {off:+.1} %");
    assert!((cap * 9 / 10..=cap).contains(&counted));
    assert!((-10.0..20.0).contains(&off));
}

#[test]
#[ignore = "started by the_cap_holds_for_the_process_too"]
fn narrow_integers() {
    fill("narrow integers", 200 * MB);
}

#[test]
#[ignore = "started by the_cap_holds_for_the_process_too"]
fn wide_text() {
    fill("wide text", 200 * MB);
}

#[test]
#[ignore = "started by the_cap_holds_for_the_process_too"]
fn tiny_batches() {
    fill("tiny batches", 50 * MB);
}

#[test]
#[ignore = "started by the_cap_holds_for_the_process_too"]
fn pieces() {
    fill("pieces", 200 * MB);
}

#[test]
#[ignore = "started by the_cap_holds_for_the_process_too"]
fn results_that_come_and_go() {
    const CAP: usize = 100 * MB;
    let mut desk = Desk::new(CAP);
    let before = resident().0;
    for round in 0..15 {
        let what = ["narrow integers", "wide text", "pieces"][round % 3];
        let (_, end) = desk.run(what);
        assert_eq!(end, FULL, "each one makes room for the next");
    }
    let most = resident().1 - before;
    println!("come and go: at most {} MB for a cap of 100 MB", most / MB);
    assert!(most < CAP * 2, "the allocator keeps what was freed");
}

#[test]
#[ignore = "started by the_cap_holds_for_the_process_too"]
fn huge_values() {
    let mut desk = Desk::new(MEMORY_CAP);
    let before = resident().0;
    let (run, end) = desk.run("huge values");
    assert_eq!(end, FULL);
    let rows = desk.app.runtime().results().rows(run).unwrap();
    assert_eq!(rows.len(), 1, "the second one has no room");
    let Some(Cell::Text(value)) = rows.cell(0, 0) else {
        panic!("no text");
    };
    assert_eq!(value.len(), 300 * MB);
    let (now, most) = resident();
    println!(
        "huge values: counted {} MB, resident {} MB, at most {} MB",
        desk.counted() / MB,
        (now - before) / MB,
        (most - before) / MB
    );
}

#[test]
#[ignore = "started by the_cap_holds_for_the_process_too"]
fn a_cell_far_down() {
    let mut desk = Desk::new(2_000 * MB);
    let (run, end) = desk.run("never touched");
    assert_eq!(end, RunEnd::Succeeded(Extent::All));
    let rows = desk.app.runtime().results().rows(run).unwrap();
    assert_eq!(rows.len(), 100_000_000);
    let before = resident().0;
    let start = Instant::now();
    for row in [999_999, 99_999_999] {
        assert_eq!(rows.cell(row, 0), Some(Cell::Integer(0)));
    }
    let took: Duration = start.elapsed();
    let touched = resident().0 - before;
    println!(
        "far down: read {} KB more into memory, in {took:?}",
        touched / 1024
    );
    assert!(touched < MB, "the rows before it take 800 MB");
}
