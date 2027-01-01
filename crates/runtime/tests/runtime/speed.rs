//! Numbers, not promises. `cargo test --release -p tandem-runtime --test runtime speed -- --ignored --nocapture`

use std::hint::black_box;
use std::time::{Duration, Instant};

use tandem_core::{RunLimits, RunTarget};
use tandem_runtime::Workers;
use tandem_testkit::{FakeConnector, script};

use crate::support::App;

#[test]
#[ignore = "measures"]
fn speed_of_reading_while_rows_arrive() {
    let workers = Workers::start().unwrap();
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1_000_000));
    let mut app = App::on(
        workers.handle(),
        std::sync::Arc::new(fake),
        std::sync::Arc::default(),
    );
    let tab = app.tab("SELECT 1");
    let run = app.run_this(tab, RunTarget::All, RunLimits::rows(RunLimits::MOST_ROWS));
    let start = Instant::now();
    let (mut asked, mut slowest, mut asking) = (0_u32, Duration::ZERO, Duration::ZERO);
    let rows = loop {
        let before = Instant::now();
        let rows = black_box(app.runtime().results().rows(run));
        let took = before.elapsed();
        (asked, asking, slowest) = (asked + 1, asking + took, slowest.max(took));
        match rows {
            Some(rows) if rows.len() == 1_000_000 => break rows,
            _ => {}
        }
        while app.answers.try_next().is_some() {}
    };
    println!("1,000,000 rows arrived in {:?}", start.elapsed());
    println!(
        "rows(): {:?} on average of {asked}, at most {slowest:?}",
        asking / asked
    );

    let before = Instant::now();
    for cell in 0..1_000_u64 {
        black_box(rows.cell((cell * 7_919 % 1_000_000) as usize, 1));
    }
    println!("cell(): {:?}", before.elapsed() / 1_000);

    let before = Instant::now();
    for _ in 0..1_000 {
        black_box(rows.cell(black_box(999_999), 1));
    }
    println!("the last row: {:?}", before.elapsed() / 1_000);

    let before = Instant::now();
    for _ in 0..1_000 {
        app.runtime().results().viewed(black_box(run));
    }
    println!("viewed(): {:?}", before.elapsed() / 1_000);
}
