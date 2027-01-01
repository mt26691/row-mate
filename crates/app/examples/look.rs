//! The whole window on a fake connector and a store in memory, for looking at a screen that `desktop` cannot show yet.
//! Nothing in it is real, and nothing of it is in the app that people get.
//!
//! ```bash
//! cargo build -p tandem-desktop --lib -p tandem-app --example look --features tandem-app/driver,tandem-desktop/driver
//! ```
//!
//! Then start `target/debug/examples/look` on a display, with `GPUI_KIT_DRIVER` to press buttons from outside. Without
//! an argument there is no source, with `sources` there are four. What a run does depends on the word in its statement:
//!
//! | In the statement | |
//! | --- | --- |
//! | `pg_sleep` | nothing comes until Cancel |
//! | `generate_series` | 500 rows, twice a second |
//! | `lost` | the connection is lost after 3,500 rows |
//! | `wrong` | the server answers with an error |
//! | anything else | two rows |

#[path = "../tests/ui/support/store.rs"]
mod store;

use std::{env, error::Error, sync::Arc, time::Duration};
use store::MemoryStore;
use tandem_app::desk::Wiring;
use tandem_core::{
    Environment, PasswordState, PostgresConfig, Source, SourceConfig, SourceId, TlsMode,
};
use tandem_runtime::{Ids, Parts, Runtime, Workers};
use tandem_testkit::{FakeConnector, database_error, script};

fn main() -> Result<(), Box<dyn Error>> {
    let sources = match env::args().nth(1).as_deref() {
        Some("sources") => vec![
            source(1, "orders-replica", Environment::Production),
            source(2, "orders-primary", Environment::Production),
            source(3, "orders-staging", Environment::Staging),
            source(4, "checkout_dev", Environment::Development),
        ],
        _ => Vec::new(),
    };
    let connector = FakeConnector::new();
    connector.on_any(|statement| {
        let pause = Duration::from_millis(500);
        let rows = [[Some("1"), Some("Nguyễn Thị Hằng")], [Some("2"), None]];
        let has = |word| statement.contains(word);
        Some(match () {
            () if has("pg_sleep") => script().hang(),
            () if has("generate_series") => {
                (0..100).fold(script(), |script, _| script.rows(500).wait(pause))
            }
            () if has("lost") => script().rows(3_500).wait(pause).lose_connection(),
            () if has("wrong") => {
                script().fail(database_error("42703", "column \"wrong\" does not exist"))
            }
            () => script().text(["id", "full_name"], &rows),
        })
    });

    let workers = Workers::start()?;
    let ids = Ids::unsaved();
    let parts = Parts {
        postgres: Arc::new(connector),
        store: Arc::new(MemoryStore::default()),
        ids: ids.clone(),
    };
    let (runtime, answers) = Runtime::start(workers.handle(), parts);
    let closer = runtime.closer();
    let wiring = Wiring {
        sources,
        runtime,
        answers,
        ids,
    };
    tandem_app::run_with(wiring, move || workers.finish(&closer))?;
    Ok(())
}

fn source(id: u64, name: &str, environment: Environment) -> Source {
    Source {
        id: SourceId::new(id),
        name: name.into(),
        environment,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "localhost".into(),
            port: 5432,
            database: "orders".into(),
            role: "tester".into(),
            schema: None,
            tls: TlsMode::Off,
            authority: None,
        }),
        password: PasswordState::NotGiven,
    }
}
