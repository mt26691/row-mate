//! The human has priority: agents that ask for as much as they may do not make anybody wait.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tandem_core::{Command, SourceId, TextEdit, TextRange};
use tandem_runtime::{Call, CatalogScope, Visitor, Workers};
use tandem_testkit::connector_api::Schema;
use tandem_testkit::{FakeConnector, Watch, schema_list, table};

use crate::support::App;

const ONE: SourceId = SourceId::new(1);

/// As many as would be at work together if each had its thread, and more than that.
const AGENTS: usize = 6;

/// What one press costs the thread of the human, without the time in which others had its core. What it waits for a lock
/// is in it.
fn middle_press(app: &mut App) -> Duration {
    let tab = app.tab("SELECT 1");
    let mut times: Vec<_> = (0..300)
        .map(|_| {
            let edit = Command::EditTab {
                tab,
                base_revision: app.workspace.tab(tab).unwrap().revision,
                edits: vec![TextEdit {
                    range: TextRange::new(0, 0),
                    text: " ".into(),
                }],
            };
            let watch = Watch::start();
            app.press(edit);
            // The tree asks for this each time it is drawn.
            let source = app.workspace.source(ONE).unwrap().clone();
            assert!(!app.runtime().catalogs().view(&source).contents.is_empty());
            let took = watch.elapsed();
            while app.answers.try_next().is_some() {}
            took
        })
        .collect();
    times.sort();
    // One in twenty is left out, because any other thread can have the lock in the wrong moment for a few instructions.
    times[285]
}

/// The longest work that an agent can ask for: every word is in the names, and they are as many as there may be.
fn a_lot() -> Call {
    let words = ["o", "r", "d", "e", "rs", "or", "rd", "de", "er", "ord"];
    Call::SchemaSearch {
        source: ONE,
        text: words
            .iter()
            .cycle()
            .take(600)
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
            .into(),
    }
}

/// An app with a catalog of so many tables, and each has so many columns.
fn with_tables(workers: &Workers, tables: usize, columns: usize) -> App {
    let fake = FakeConnector::new();
    let mut schema = Schema::new("public");
    let columns: Vec<_> = (0..columns).map(|n| format!("order_{n}")).collect();
    let columns: Vec<_> = columns.iter().map(|name| (name.as_str(), "text")).collect();
    let many = (0..tables).map(|n| Arc::new(table("public", &format!("orders_{n}"), &columns)));
    schema.relations = many.collect();
    fake.set_catalog(schema_list(&[schema.clone()]), vec![schema]);
    let mut app = App::on(workers.handle(), Arc::new(fake), Arc::default());
    app.show(ONE);
    let source = app.workspace.source(ONE).unwrap().clone();
    let catalogs = app.runtime().catalogs().clone();
    catalogs.open(&source, CatalogScope::Schemas);
    catalogs.open(&source, CatalogScope::Schema("public".into()));
    while catalogs
        .view(&source)
        .contents
        .get("public")
        .is_none_or(|one| one.known.is_none())
    {
        while app.answers.try_next().is_some() {}
        thread::sleep(Duration::from_millis(1));
    }
    app
}

/// Agents that ask for this again as soon as they have an answer.
struct Busy {
    stop: Arc<AtomicBool>,
    answered: Arc<AtomicUsize>,
    threads: Vec<JoinHandle<()>>,
}

impl Busy {
    fn with(app: &App, workers: &Workers, agents: Vec<Visitor>, call: &Call) -> Self {
        let (stop, answered) = (Arc::default(), Arc::default());
        let threads = agents.into_iter().map(|visitor| {
            let (stop, answered): (Arc<AtomicBool>, Arc<AtomicUsize>) =
                (Arc::clone(&stop), Arc::clone(&answered));
            let (view, handle, call) = (
                app.runtime().agent_view(),
                workers.handle().clone(),
                call.clone(),
            );
            thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let answer = handle.block_on(view.call(&visitor, call.clone()));
                    answered.fetch_add(usize::from(answer.is_ok()), Ordering::SeqCst);
                }
            })
        });
        let threads = threads.collect();
        Self {
            stop,
            answered,
            threads,
        }
    }

    fn answered(&self) -> usize {
        self.answered.load(Ordering::SeqCst)
    }

    fn end(self) {
        self.stop.store(true, Ordering::SeqCst);
        for agent in self.threads {
            agent.join().unwrap();
        }
    }
}

/// Measured with searches through a large catalog.
#[test]
fn a_human_does_not_wait_for_agents_that_are_busy() {
    let workers = Workers::start().unwrap();
    let mut app = with_tables(&workers, 3_000, 3);
    let agents: Vec<_> = (0..AGENTS).map(|_| app.visitor()).collect();
    let alone = middle_press(&mut app);
    let busy = Busy::with(&app, &workers, agents, &a_lot());
    while busy.answered() == 0 {
        thread::sleep(Duration::from_millis(1));
    }
    // Three times, and until one more search is through, however fast the presses are: agents that hear "no" at once would
    // disturb nobody.
    let (first, began) = (busy.answered(), Instant::now());
    let mut beside = Duration::MAX;
    let mut rounds = 0;
    while rounds < 3 || busy.answered() == first && began.elapsed() < Duration::from_secs(60) {
        beside = beside.min(middle_press(&mut app));
        rounds += 1;
    }
    let during = busy.answered() - first;
    busy.end();
    assert!(during > 0, "nobody was busy");
    let most = alone * 3 + Duration::from_millis(1);
    assert!(beside < most, "{beside:?} beside them, {alone:?} alone");
    workers.finish(&app.runtime().closer());
}

/// It asks for as much at once as it may, of a catalog in which one search takes longer than a call may take here.
#[test]
fn another_agent_does_not_wait_for_the_one_that_asks_for_everything() {
    let workers = Workers::start().unwrap();
    let mut app = with_tables(&workers, 5_000, 20);
    let (greedy, other) = (app.visitor(), app.visitor());
    let busy = Busy::with(&app, &workers, vec![greedy; 8], &a_lot());
    // Until all of them have had their first turn, and wait for the next one.
    thread::sleep(Duration::from_millis(300));
    let view = app.runtime().agent_view();
    let mut times: Vec<_> = (0..20)
        .map(|_| {
            let began = Instant::now();
            let answer = workers
                .handle()
                .block_on(view.call(&other, Call::SourcesList));
            answer.unwrap();
            began.elapsed()
        })
        .collect();
    busy.end();
    times.sort();
    assert!(times[10] < Duration::from_millis(200), "{times:?}");
    workers.finish(&app.runtime().closer());
}
