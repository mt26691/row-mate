//! The whole window on a fake connector and a store in memory, for looking at a screen that `desktop` cannot show yet.
//! Nothing in it is real, and nothing of it is in the app that people get.
//!
//! ```bash
//! cargo build -p tandem-desktop --lib -p tandem-app --example look --features tandem-app/driver,tandem-desktop/driver
//! ```
//!
//! Then start `target/debug/examples/look` on a display, with `GPUI_KIT_DRIVER` to press buttons from outside. Runs
//! answer as the fake connector is told to below. Arguments, in any order:
//!
//! - `sources`: there are four. Otherwise there is none yet.
//! - `found`: files of other programs name three more, and one file was ignored.
//! - `no-host`, `no-port`, `no-trust`, `bad-certificate`, `no-login`, `no-database`, `no-slot`, `no-idea`, `no-answer`: how connecting fails.
//! - `no-keychain`, `no-disk`: what refuses a source that is saved.
//! - `slow`: the data never comes. `in-use`, `newer`, `damaged`, `not-upgraded`, `not-private`, `not-readable`,
//!   `not-writable`, `no-folder`, `broken`: it cannot be used.
//!
//! The form understands the address `postgres://linh_ro:secret@replica-2.db.example.com:5432/billing`.
//!
//! What a run does depends on the word in its statement:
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

use std::{env, error::Error, future::pending, sync::Arc, time::Duration};
use store::MemoryStore;
use tandem_app::desk::{NoWiring, Trouble, Wiring};
use tandem_core::{
    ConnectCause, ConnectError, Environment, PasswordState, PostgresConfig, Secret, Source,
    SourceConfig, SourceId, TlsMode,
};
use tandem_runtime::{
    FoundSource, FoundSources, Ids, IgnoredFile, IgnoredWhy, Parts, Runtime, SourceDraft,
    SourceReport, TlsReport, Workers,
};
use tandem_testkit::{FakeConnector, Script, database_error, script};

fn main() -> Result<(), Box<dyn Error>> {
    let asked: Vec<_> = env::args().skip(1).collect();
    let asked = |what: &str| asked.iter().any(|asked| asked == what);
    let sources = match asked("sources") {
        true => vec![
            source(1, "orders-replica", Environment::Production),
            source(2, "orders-primary", Environment::Production),
            source(3, "orders-staging", Environment::Staging),
            source(4, "checkout_dev", Environment::Development),
        ],
        false => Vec::new(),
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
    let replica = postgres("replica-2.db.example.com", "billing", "linh_ro");
    connector.on_address(
        "postgres://linh_ro:secret@replica-2.db.example.com:5432/billing",
        SourceDraft {
            config: replica,
            password: Some(Secret::new("secret")),
        },
    );
    connector.on_connect(connecting(&asked));
    connector.set_report(SourceReport {
        took: Duration::ZERO,
        server: "PostgreSQL 16.4".into(),
        tls: Some(TlsReport {
            version: "TLS 1.3".into(),
            verified: true,
        }),
        role: "linh_ro".into(),
        readable_tables: 18,
        writable_tables: 0,
    });
    if asked("found") {
        connector.set_found(found());
    }
    let store = MemoryStore::default();
    store.lock_keychain(asked("no-keychain"));
    store.fill_disk(asked("no-disk"));

    let workers = Workers::start()?;
    let ids = Ids::unsaved();
    let parts = Parts {
        postgres: Arc::new(connector),
        store: Arc::new(store),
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
    let (slow, trouble) = (asked("slow"), trouble(&asked));
    let opening = async move {
        if slow {
            pending::<()>().await;
        }
        match trouble {
            Some(trouble) => Err(NoWiring {
                trouble,
                folder: Some("/home/linh/.local/share/tandem".into()),
            }),
            None => Ok(wiring),
        }
    };
    tandem_app::run_with(opening, pending(), move || workers.finish(&closer))?;
    Ok(())
}

fn trouble(asked: &impl Fn(&str) -> bool) -> Option<Trouble> {
    let all = [
        ("in-use", Trouble::InUse),
        ("newer", Trouble::Newer),
        ("damaged", Trouble::Damaged),
        ("not-upgraded", Trouble::NotUpgraded),
        ("not-private", Trouble::NotPrivate),
        ("not-readable", Trouble::NotReadable),
        ("not-writable", Trouble::NotWritable),
        ("no-folder", Trouble::NoFolder),
        ("broken", Trouble::Broken),
    ];
    let found = all.into_iter().find(|(name, _)| asked(name));
    found.map(|(_, trouble)| trouble)
}

fn source(id: u64, name: &str, environment: Environment) -> Source {
    Source {
        id: SourceId::new(id),
        name: name.into(),
        environment,
        config: postgres("localhost", "orders", "tester"),
        password: PasswordState::NotGiven,
    }
}

fn postgres(host: &str, database: &str, role: &str) -> SourceConfig {
    SourceConfig::Postgres(PostgresConfig {
        host: host.into(),
        port: 5432,
        database: database.into(),
        role: role.into(),
        schema: None,
        tls: TlsMode::at_first(host),
        authority: None,
    })
}

fn found() -> FoundSources {
    let found = |name: &str, place: &str, config| FoundSource {
        name: name.into(),
        place: place.into(),
        draft: SourceDraft {
            config,
            password: None,
        },
    };
    FoundSources {
        sources: vec![
            found(
                "replica-1.db.example.com / checkout",
                "~/.pgpass",
                postgres("replica-1.db.example.com", "checkout", "linh_ro"),
            ),
            found(
                "localhost:5432 / checkout_dev",
                "~/.pgpass",
                postgres("localhost", "checkout_dev", "linh"),
            ),
            found(
                "service “staging”",
                "~/.pg_service.conf",
                postgres("staging.db.example.com", "checkout", ""),
            ),
        ],
        ignored: vec![IgnoredFile {
            path: env::home_dir().unwrap_or_default().join("old/.pgpass"),
            why: IgnoredWhy::OthersCanRead,
        }],
    }
}

/// The words are those of PostgreSQL and of the systems, as far as they have any.
fn connecting(asked: &impl Fn(&str) -> bool) -> Script {
    let failures = [
        (
            "no-host",
            ConnectCause::UnknownHost,
            None,
            "failed to lookup address information: Name or service not known",
        ),
        (
            "no-port",
            ConnectCause::ClosedPort,
            None,
            "Connection refused (os error 111)",
        ),
        (
            "no-trust",
            ConnectCause::UntrustedCertificate,
            None,
            "The certificate of the server was issued by “Example Internal Root CA”, and this computer does not know \
             that authority. If you do, name its certificate file in the source. Your password was not sent.",
        ),
        (
            "bad-certificate",
            ConnectCause::BadCertificate,
            None,
            "The certificate of the server expired on 2026-11-30. Your password was not sent.",
        ),
        (
            "no-login",
            ConnectCause::WrongPassword,
            Some("28P01"),
            "password authentication failed for user \"linh_ro\"",
        ),
        (
            "no-database",
            ConnectCause::UnknownDatabase,
            Some("3D000"),
            "database \"billing\" does not exist",
        ),
        (
            "no-slot",
            ConnectCause::NoFreeSlot,
            Some("53300"),
            "sorry, too many clients already",
        ),
        (
            "no-idea",
            ConnectCause::Other,
            Some("57P03"),
            "the database system is starting up",
        ),
    ];
    let wait = script().wait(Duration::from_millis(42));
    if asked("no-answer") {
        return wait.hang();
    }
    let failure = failures.into_iter().find(|(name, ..)| asked(name));
    match failure {
        Some((_, cause, code, message)) => wait.fail(ConnectError {
            cause,
            code: code.map(Into::into),
            message: message.into(),
        }),
        None => wait,
    }
}
