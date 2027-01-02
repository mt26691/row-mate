//! Numbers, not promises. `cargo test --release -p tandem-runtime --test runtime speed -- --ignored --nocapture`

use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tandem_core::{RunLimits, RunTarget};
use tandem_runtime::{CatalogScope, Reading, Workers};
use tandem_testkit::connector_api::{Column, ColumnDefault, Schema};
use tandem_testkit::{FakeConnector, schema_list, script, table};

use crate::support::App;

#[test]
#[ignore = "measures"]
fn speed_of_reading_while_rows_arrive() {
    let workers = Workers::start().unwrap();
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1_000_000));
    let mut app = App::on(workers.handle(), Arc::new(fake), Arc::default());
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

/// What the interface thread has to do for a tree with 5,000 tables of 20 columns.
#[test]
#[ignore = "measures"]
fn speed_of_a_large_catalog() {
    let workers = Workers::start().unwrap();
    let fake = FakeConnector::new();
    let content = || {
        let mut public = Schema::new("public");
        let tables = (0..5_000).map(|n| {
            let mut table = table("public", &format!("payments_{n:04}"), &[]);
            let column = |number| Column {
                number: Some(number),
                name: format!("column_{number}"),
                type_name: "timestamp with time zone".into(),
                nullable: true,
                default: Some(ColumnDefault::Expression("now()".into())),
                comment: None,
                fields: Vec::new(),
            };
            table.columns = Some((1..=20).map(column).collect());
            Arc::new(table)
        });
        public.relations = tables.collect();
        public
    };
    fake.set_catalog(schema_list(&[content()]), vec![content()]);
    let app = App::on(workers.handle(), Arc::new(fake), Arc::default());
    let source = app.workspace.sources().next().unwrap().clone();
    let catalogs = app.runtime().catalogs();
    let wait = || {
        loop {
            let view = catalogs.view(&source);
            match view.contents["public"].reading {
                Reading::UnderWay { .. } => std::thread::sleep(Duration::from_millis(1)),
                _ => break,
            }
        }
    };
    let public = || CatalogScope::Schema("public".into());
    let time = |what: &str, work: &mut dyn FnMut()| {
        let before = Instant::now();
        work();
        println!("{what}: {:?}", before.elapsed());
    };
    time("open", &mut || catalogs.open(&source, public()));
    time("read for the first time", &mut || wait());
    let old = catalogs.view(&source);
    time("read again", &mut || {
        catalogs.read_again(&source, public());
        wait();
    });
    time("view", &mut || drop(black_box(catalogs.view(&source))));
    for text in ["pay", "9", "nothing"] {
        time(text, &mut || {
            let found = catalogs.search(std::slice::from_ref(&source), text);
            let found = workers.handle().block_on(found);
            black_box(found[0].schemas[0].count());
        });
    }
    let mut old = Some(old);
    time("drop a view that is shared", &mut || drop(old.take()));
    let mut alone = Some(content());
    time("drop one that is not", &mut || drop(alone.take()));
}
