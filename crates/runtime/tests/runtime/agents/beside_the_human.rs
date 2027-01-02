//! The human has priority: agents that ask for as much as they may do not make anybody wait.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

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

/// Measured with searches through a large catalog, which is the longest work that an agent can ask for.
#[test]
fn a_human_does_not_wait_for_agents_that_are_busy() {
    let workers = Workers::start().unwrap();
    let fake = FakeConnector::new();
    let mut schema = Schema::new("public");
    let columns = [("id", "bigint"), ("email", "text"), ("at", "timestamp")];
    let many = (0..3_000).map(|n| Arc::new(table("public", &format!("orders_{n}"), &columns)));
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

    let agents: Vec<Visitor> = (0..AGENTS).map(|_| app.visitor()).collect();
    let alone = middle_press(&mut app);
    let (stop, answered) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicUsize::new(0)),
    );
    let busy: Vec<_> = agents
        .into_iter()
        .map(|visitor| {
            let (view, stop) = (app.runtime().agent_view(), stop.clone());
            let (handle, answered) = (workers.handle().clone(), answered.clone());
            thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let call = Call::SchemaSearch {
                        source: ONE,
                        text: "r".into(),
                    };
                    let answer = handle.block_on(view.call(&visitor, call));
                    answered.fetch_add(usize::from(answer.is_ok()), Ordering::SeqCst);
                }
            })
        })
        .collect();
    while answered.load(Ordering::SeqCst) == 0 {
        thread::sleep(Duration::from_millis(1));
    }
    let beside = (0..3).map(|_| middle_press(&mut app)).min().unwrap();
    let during = answered.load(Ordering::SeqCst);
    stop.store(true, Ordering::SeqCst);
    for agent in busy {
        agent.join().unwrap();
    }
    assert!(during > 1, "nobody was busy");
    let most = alone * 3 + Duration::from_millis(1);
    assert!(beside < most, "{beside:?} beside them, {alone:?} alone");
    workers.finish(&app.runtime().closer());
}
