//! The whole window on a fake connector and a store in memory, for looking at a screen that `desktop` cannot show yet.
//! Nothing in it is real, and nothing of it is in the app that people get.
//!
//! ```bash
//! cargo build -p tandem-desktop --lib -p tandem-app --example look --features tandem-app/driver,tandem-desktop/driver
//! ```
//!
//! Then start `target/debug/examples/look` on a display, with `GPUI_KIT_DRIVER` to press buttons from outside. Runs
//! answer as the fake connector is told to below, and the editor colors the few words that the fake language knows.
//! Arguments, in any order:
//!
//! - `sources`: there are four. Otherwise there is none yet.
//! - `six`, `twelve`, `sixty`: so many tabs of an earlier session. `closed`: some that were closed then. All of them
//!   need `sources`, and nothing of them is stored.
//! - `split`: two of them stand on the right side. `set-aside`: the file of that session was damaged.
//! - `groups`: there are six sources, in three groups and without one. `folded`: two of the groups are folded.
//! - `found`: files of other programs name three more, and one file was ignored.
//! - `no-host`, `no-port`, `no-trust`, `bad-certificate`, `no-login`, `no-database`, `no-slot`, `no-idea`, `no-answer`: how connecting fails.
//! - `asks`: the servers want the password `secret`. `remembers`: Tandem has an old one for each of the `sources`.
//! - `no-keychain`, `no-disk`: what refuses a source that is saved. Without a disk, tabs are not saved either.
//! - `slow-keychain`: it takes ten seconds to delete a password, as if somebody was asked.
//! - `not-understood`: two of the `sources` are from a newer version.
//! - `many-tables`, `no-tables`, `no-billing`, `no-functions`, `slow-schema`, `columns-later`: what the schemas contain
//!   and how they come, see `look/catalog.rs`.
//! - `listens`: agents can call on port 7433, and nobody does. `calls`: each one that is connected calls three seconds
//!   later, which the example plays. `stranger`: somebody else calls instead, with a token that nobody has. `agents`: two
//!   were connected before the start, and without `listens` they cannot call any more. `no-rules`: what was decided about
//!   agents cannot be read.
//! - `reads`: the example plays that the masked columns are found and that results are checked. Without it, Tandem says
//!   that it cannot do either yet. With `reads-once` the columns of a source are found the first time and never again.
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
//! | `generate_series` | 50 rows, twice a second |
//! | `lost` | the connection is lost after 400 rows |
//! | `gone` | the connection is lost before the first row, and the rows of the run before stay |
//! | `deaf` | 400 rows, then nothing, and no answer to Cancel either |
//! | `amont` | there is no such column, and the server says where |
//! | `vacuumed`, `payouts`, `slow`, `busy`, `aborted` | the five common causes, `vacuumed` after 300 rows |
//! | `partition` | a message of 20 lines, a detail of 5,000 characters in one |
//! | `wrong` | an error without a place and a cause |
//! | `broken` | Tandem itself has a fault |
//! | `orders` | 34 rows of several types |
//! | `customers` | 34 rows with five columns that `reads` masks, one of them in part |
//! | `contacts` | 12 rows that come from columns under other names |
//! | `difficult` | values that a careless grid shows alike |
//! | `directions` | numbers and marks in text that goes from right to left |
//! | `signs` | signs that look like a hyphen, a comma, a point, a colon or an apostrophe |
//! | `events` | 1,250 rows, so the run stops at the limit |
//! | `steadily` | the same, and after the first 500 they come twice a second |
//! | `division` | an error after 300 rows |
//! | `nobody` | no rows |
//! | `wide` | 100,000 rows of 50 columns |
//! | `late` | the same, after three seconds |
//! | `SET` | no result |
//! | anything else | two rows |
//!
//! With the argument `little-memory` all results together have 4 MB, so `wide` stops early and older results go. Go back
//! to its tab before `late` has its rows, and not one of them has room.

// The tests use more of it.
#[allow(dead_code)]
#[path = "../tests/ui/support/store.rs"]
mod store;

#[path = "look/catalog.rs"]
mod catalog;

#[cfg(feature = "driver")]
#[path = "look/calls.rs"]
mod calls;

#[cfg(feature = "driver")]
#[path = "look/checks.rs"]
mod checks;

use arrow::array::{ArrayRef, BooleanArray, Int64Array, StringArray, TimestampMicrosecondArray};
use std::{
    env,
    error::Error,
    future::pending,
    sync::Arc,
    time::{Duration, SystemTime},
};
use store::MemoryStore;
use tandem_app::desk::{ForAgents, NoWiring, Trouble, Wiring};
use tandem_core::{
    Client, ClientId, ClosedTab, ConnectCause, ConnectError, DatabaseCause, DatabaseError,
    Environment, GroupName, NoRun, PasswordState, PostgresConfig, Revision, RunId, Secret,
    SetAside, Side, Source, SourceConfig, SourceId, StoreError, Stored, StoredAgents,
    StoredSources, StoredWorkspace, Tab, TabId, TlsMode, TokenHash, Unreadable, UnreadableSource,
};
use tandem_runtime::{
    ColumnKind, DatabaseReport, Findings, FoundSource, FoundSources, Ids, IgnoredFile, IgnoredWhy,
    Parts, Runtime, SourceDraft, SourceReport, TlsReport, Workers,
};
use tandem_testkit::{
    FakeConnector, Script, column, database_error, policy::Gate, records, script,
};

fn main() -> Result<(), Box<dyn Error>> {
    let asked: Vec<_> = env::args().skip(1).collect();
    let asked = |what: &str| asked.iter().any(|asked| asked == what);
    let mut sources = match asked("sources") {
        true => vec![
            source(1, "orders-replica", Environment::Production),
            source(2, "orders-primary", Environment::Production),
            source(3, "orders-staging", Environment::Staging),
            source(4, "checkout_dev", Environment::Development),
        ],
        false if asked("groups") => grouped(),
        false => Vec::new(),
    };
    let store = MemoryStore::default();
    if asked("remembers") {
        for source in &mut sources {
            source.password = PasswordState::InKeychain;
            store.keep_password(source.id, "the one of last year");
        }
    }
    let connector = FakeConnector::new();
    if asked("asks") {
        connector.demand_password("secret");
    }
    connector.on_any(|statement| {
        let pause = Duration::from_millis(500);
        let rows = [[Some("1"), Some("Nguyễn Thị Hằng")], [Some("2"), None]];
        let has = |word| statement.contains(word);
        if let Some(error) = refusing(statement) {
            let rows = if has("vacuumed") { 300 } else { 0 };
            return Some(script().wait(pause).rows(rows).fail(error));
        }
        Some(match () {
            () if has("pg_sleep") => script().hang(),
            () if has("generate_series") => {
                (0..100).fold(script(), |script, _| script.rows(50).wait(pause))
            }
            () if has("lost") => script().rows(400).wait(pause).lose_connection(),
            () if has("gone") => script().wait(pause).lose_connection(),
            () if has("deaf") => script().rows(400).deaf().hang(),
            () if has("broken") => script().panic(),
            () if has("customers") => customers(),
            () if has("contacts") => contacts(),
            () if has("orders") => orders(),
            () if has("difficult") => difficult(),
            () if has("directions") => directions(),
            () if has("signs") => signs(),
            () if has("events") => script().rows(1_250),
            () if has("steadily") => {
                let more = |script: Script, _| script.rows(500).wait(pause);
                (0..30).fold(script().rows(501), more)
            }
            () if has("division") => script()
                .rows(300)
                .fail(database_error("22012", "division by zero")),
            () if has("nobody") => script().text(["id", "full_name"], &[] as &[[Option<&str>; 2]]),
            () if has("wide") => wide(script()),
            () if has("late") => wide(script().wait(pause * 6)),
            () if statement.starts_with("SET") => script(),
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
    let schemas = catalog::give(&connector, &asked);
    connector.on_connect(connecting(&asked));
    connector.set_report(SourceReport {
        took: Duration::ZERO,
        found: Findings::Database(DatabaseReport {
            server: "PostgreSQL 16.4".into(),
            tls: Some(TlsReport {
                version: "TLS 1.3".into(),
                verified: true,
            }),
            role: "linh_ro".into(),
            readable_tables: 18,
            writable_tables: 0,
        }),
    });
    if asked("found") {
        connector.set_found(found());
    }
    store.lock_keychain(asked("no-keychain"));
    if asked("slow-keychain") {
        store.take_time(Duration::from_secs(10));
    }
    let mut sources = StoredSources::from(sources);
    if asked("not-understood") {
        let newer = sources.readable.split_off(2).into_iter();
        let newer = newer.map(|source| UnreadableSource {
            id: source.id,
            name: source.name,
            environment: Some(source.environment),
            group: None,
            why: Unreadable::Config,
        });
        sources.unreadable = newer.collect();
    }
    store.fill_disk(asked("no-disk"));

    let workers = Workers::start()?;
    let ids = Ids::unsaved();
    let parts = Parts {
        postgres: Arc::new(connector),
        store: Arc::new(store),
        ids: ids.clone(),
    };
    let (runtime, answers) = Runtime::start(workers.handle(), parts);
    if asked("little-memory") {
        runtime.keep_results_within(4 << 20);
    }
    let closer = runtime.closer();
    let wiring = Wiring {
        stored: Stored {
            sources,
            workspace: earlier(&asked),
            set_aside: asked("set-aside").then(|| SetAside {
                path: "/home/user/.local/share/tandem/tandem-damaged-1.db".into(),
                last_written: Some((SystemTime::now() - Duration::from_secs(8 * 60)).into()),
            }),
            agents: match asked("no-rules") {
                true => Err(StoreError::NotReadable),
                false => Ok(agents(asked("agents"))),
            },
            ..Stored::default()
        },
        runtime,
        answers,
        ids,
        gate: Box::new(Gate),
        account: Box::new(|source| format!("3f00c9/{source}")),
        for_agents: asked("listens").then(|| ForAgents {
            port: 7433,
            program: Some("/opt/tandem/bin/tandem".into()),
        }),
    };
    let (slow, trouble) = (asked("slow"), trouble(&asked));
    let opening = async move {
        if slow {
            pending::<()>().await;
        }
        match trouble {
            Some(trouble) => Err(NoWiring {
                trouble,
                folder: Some("/home/user/.local/share/tandem".into()),
            }),
            None => Ok(wiring),
        }
    };
    let before_exit = move || workers.finish(&closer);
    #[cfg(feature = "driver")]
    {
        let once = asked("reads-once");
        let (who, reads) = (calls::Who::asked_for(&asked), once || asked("reads"));
        let play = move |desk: &_, cx: &mut _| {
            if let Some(who) = who {
                calls::follow(who, desk, cx);
            }
            if reads {
                checks::follow(schemas, once, desk, cx);
            }
        };
        tandem_app::run_and_play(opening, before_exit, play)?;
    }
    #[cfg(not(feature = "driver"))]
    drop(schemas);
    #[cfg(not(feature = "driver"))]
    tandem_app::run_with(opening, pending(), async || pending().await, before_exit)?;
    Ok(())
}

fn agents(known: bool) -> StoredAgents {
    let yesterday = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    let names = ["Claude Code", "Payments terminal"].into_iter().zip(1_u8..);
    let clients = names.filter(|_| known).map(|(name, number)| {
        let id = ClientId::new(number.into());
        let client = Client {
            id,
            name: name.into(),
            token: TokenHash::new([number; 32]),
            token_since: yesterday.into(),
        };
        (id, client.into())
    });
    StoredAgents {
        clients: clients.collect(),
        ..StoredAgents::default()
    }
}

/// Names that do not fit, and one in Vietnamese.
fn grouped() -> Vec<Source> {
    let all = [
        ("checkout_dev", Environment::Local, None),
        ("prod-replica", Environment::Production, Some("prod")),
        ("prod-primary", Environment::Production, Some("prod")),
        ("staging-primary", Environment::Staging, Some("test")),
        ("refund-rehearsal", Environment::Production, Some("test")),
        (
            "warehouse_dev",
            Environment::Development,
            Some("kho hàng của các đối tác miền Trung"),
        ),
    ];
    let all = all.into_iter().zip(1..);
    let source = |((name, environment, group), number): ((&str, _, Option<&str>), _)| {
        let mut source = source(number, name, environment);
        source.group = group.and_then(|group| GroupName::new(group).ok());
        source
    };
    all.map(source).collect()
}

/// Tabs as they come back after a restart. The words in their statements say what a run does.
fn earlier(asked: &impl Fn(&str) -> bool) -> StoredWorkspace {
    const TABS: [(u64, &str, &str); 12] = [
        (
            1,
            "orders by status",
            "SELECT id, customer, status\nFROM orders\nORDER BY id DESC;",
        ),
        (1, "attempts for 8841", "SELECT pg_sleep(600);"),
        (1, "refunds today", "SELECT * FROM refunds;"),
        (1, "failed captures", "SELECT amont FROM captures;"),
        (1, "payments", "SELECT * FROM payments;"),
        (3, "payments", "SELECT * FROM payments;"),
        (1, "", "-- Đối soát hoàn tiền trong ngày\nSELECT 1;"),
        (1, "captures per minute", ""),
        (1, "customers", ""),
        (3, "slow statements", ""),
        (1, "đơn hoàn nhiều lần", "SELECT deaf;"),
        (4, "feature flags", ""),
    ];
    const CLOSED: [(u64, &str, u64); 6] = [
        (1, "refunds of yesterday", 20),
        (2, "release stuck orders", 70),
        (1, "customers by city", 400),
        (3, "lock waits", 2 * 60 * 60),
        (4, "lý do hoàn tiền", 26 * 60 * 60),
        (1, "hoàn tiền tháng 12", 300 * 60 * 60),
    ];
    let tab = |number: usize, source, name: &str, text: &str| {
        let number = 1_000 + number as u64;
        Arc::new(Tab {
            id: TabId::new(number),
            source: SourceId::new(source),
            title: (!name.is_empty()).then(|| name.into()),
            from_text: None,
            side: Side::Left,
            text: text.into(),
            revision: Revision::FIRST,
            // Otherwise it says that nothing ever ran there.
            run: (!text.is_empty()).then(|| RunId::new(number)),
            no_run: NoRun::Never,
            opened_by: None,
        })
    };
    let many = [("six", 6), ("twelve", 12), ("sixty", 60)];
    let many = many.into_iter().find(|(name, _)| asked(name));
    let mut stored = StoredWorkspace::default();
    for at in 0..many.map_or(0, |(_, many)| many) {
        let (source, name, text) = TABS[at % TABS.len()];
        let name = match at / TABS.len() {
            _ if name.is_empty() => String::new(),
            0 => name.to_owned(),
            again => format!("{name} {}", again + 1),
        };
        stored.tabs.push(tab(at, source, &name, text));
    }
    if asked("split") {
        for at in [3, 1] {
            Arc::make_mut(&mut stored.tabs[at]).side = Side::Right;
            stored.layout.right = Some(stored.tabs[at].id);
        }
    }
    if asked("folded") {
        let folded = ["prod", "test"].into_iter();
        stored.layout.folded = folded
            .filter_map(|name| GroupName::new(name).ok())
            .collect();
    }
    stored.layout.left = stored.tabs.first().map(|tab| tab.id);
    if asked("closed") {
        let closed = CLOSED.iter().enumerate().map(|(at, (source, name, ago))| {
            let closed_at = SystemTime::now() - Duration::from_secs(*ago);
            ClosedTab {
                tab: tab(500 + at, *source, name, "SELECT 1;"),
                closed_at: closed_at.into(),
                index: 0,
            }
        });
        stored.closed = closed.collect();
    }
    stored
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

fn orders() -> Script {
    let columns = vec![
        column("id", "bigint", ColumnKind::Integer),
        column("customer", "text", ColumnKind::Text),
        column("status", "order_status", ColumnKind::Other),
        column("amount", "numeric(14,0)", ColumnKind::Number),
        column("paid", "boolean", ColumnKind::Boolean),
        column(
            "created_at",
            "timestamp with time zone",
            ColumnKind::TimestampTz,
        ),
        column("note", "text", ColumnKind::Text),
    ];
    let names = [
        "Nguyễn Thị Hằng",
        "Trần Quốc Bảo",
        "Lê Ngọc Ánh",
        "Phạm Hữu Đức",
        "Hoàng Thuỳ Dương",
        "Đặng Văn Lộc",
        "Vũ Khánh Huyền",
    ];
    let notes = [
        None,
        Some(""),
        Some("Giao buổi sáng, gọi trước 30 phút"),
        None,
        Some("  "),
    ];
    script().made(columns, 34, move |rows| {
        let at = |of: &dyn Fn(usize) -> String| -> ArrayRef {
            let all = rows.clone().map(|row| of(row as usize));
            Arc::new(StringArray::from_iter_values(all))
        };
        let ids = rows.clone().map(|row| 8_841 - row as i64);
        let moments = rows
            .clone()
            .map(|row| 1_798_773_423_120_000 - row as i64 * 421_000_000);
        records(vec![
            Arc::new(Int64Array::from_iter_values(ids)),
            at(&|row| names[row * 5 % 7].into()),
            at(&|row| ["paid", "pending", "refunded"][row % 3].into()),
            at(&|row| (1_290_000 + row * 37_500).to_string()),
            Arc::new(BooleanArray::from_iter(
                rows.clone().map(|row| Some(row % 3 != 1)),
            )),
            Arc::new(TimestampMicrosecondArray::from_iter_values(moments).with_timezone("UTC")),
            Arc::new(StringArray::from_iter(
                rows.clone().map(|row| notes[row as usize % 5]),
            )),
        ])
    })
}

/// Nobody of them is real.
fn customers() -> Script {
    let names = [
        "Nguyễn Thị Hằng",
        "Trần Quốc Bảo",
        "Lê Ngọc Ánh",
        "Phạm Hữu Đức",
        "Hoàng Thuỳ Dương",
    ];
    let cities = ["Đà Nẵng", "Huế", "Cần Thơ"];
    let kind = |type_name: &str| match type_name {
        "int8" => ColumnKind::Integer,
        "timestamptz" => ColumnKind::TimestampTz,
        "jsonb" => ColumnKind::Json,
        _ => ColumnKind::Text,
    };
    let columns =
        catalog::CUSTOMERS.map(|(name, type_name)| column(name, type_name, kind(type_name)));
    script().made(columns.to_vec(), 34, move |rows| {
        let at = |of: &dyn Fn(usize) -> String| -> ArrayRef {
            let all = rows.clone().map(|row| of(row as usize));
            Arc::new(StringArray::from_iter_values(all))
        };
        let moments = rows
            .clone()
            .map(|row| 1_798_773_423_120_000 - row as i64 * 86_400_000_000);
        records(vec![
            Arc::new(Int64Array::from_iter_values(
                rows.clone().map(|row| 20_431 + row as i64),
            )),
            at(&|row| names[row % 5].into()),
            at(&|row| format!("customer{}@example.com", 20_431 + row)),
            at(&|row| format!("+84 900 000 {row:03}")),
            at(&|row| cities[row % 3].into()),
            Arc::new(TimestampMicrosecondArray::from_iter_values(moments).with_timezone("UTC")),
            at(&|_| "example.com".into()),
            at(&|row| format!(r#"{{"language": "vi", "newsletter": {}}}"#, row % 2 == 0)),
        ])
    })
}

fn contacts() -> Script {
    let columns = ["id", "contact", "label"].map(|name| column(name, "text", ColumnKind::Text));
    script().made(columns.to_vec(), 12, |rows| {
        let of = |of: &dyn Fn(u64) -> String| -> ArrayRef {
            Arc::new(StringArray::from_iter_values(rows.clone().map(of)))
        };
        records(vec![
            of(&|row| (20_431 + row).to_string()),
            of(&|row| format!("customer{}@example.com", 20_431 + row)),
            of(&|row| format!("No. {row}")),
        ])
    })
}

fn difficult() -> Script {
    let long = "Chuyển khoản lần hai, khách báo đã trừ tiền. ".repeat(40);
    let rows = [
        [Some("NULL"), None],
        [Some("the word NULL"), Some("NULL")],
        [Some("empty text"), Some("")],
        [Some("one space"), Some(" ")],
        [Some("spaces around and inside"), Some("  paid  twice ")],
        [Some("tab, line break"), Some("a\tb\r\nc")],
        [Some("backslash N"), Some("\\N")],
        [Some("no-break space"), Some("1\u{a0}290\u{a0}000")],
        [Some("zero-width space"), Some("pa\u{200b}id")],
        [
            Some("turns the direction"),
            Some("\u{202e}diap\u{202c} 1.50"),
        ],
        [Some("control characters"), Some("\u{1b}[31mred\0")],
        [Some("Vietnamese, composed"), Some("Nguyễn Thị Hằng")],
        [
            Some("Vietnamese, decomposed"),
            Some("Nguye\u{302}\u{303}n Thi\u{323} Ha\u{306}\u{300}ng"),
        ],
        [Some("Hebrew, Arabic"), Some("שלום, مرحبا")],
        [Some("Chinese, emoji"), Some("订单 已付款 👍")],
        [Some("ends with dots"), Some("and so on…")],
        [Some("long"), Some(long.as_str())],
        [Some("like an operator"), Some(">= <> != ->")],
    ];
    script().text(["what", "value\u{202e}"], &rows)
}

/// Beside each value its characters in the order in which they are stored.
fn directions() -> Script {
    stored(&[
        "100 درهم",
        "1,500.00 درهم",
        "2027-01-01 א",
        "#4711 א",
        "7א",
        "200 100 א",
        "-5 שלום",
        "+84 912 345 678 א",
        "INV 200 100 א",
        "12 א 34 ב 56",
        "  12 א",
        "12\tא\u{200b}ב",
        "א\tב",
        "א→ב",
        "a א\tב c",
        "a א→ב c",
        "لا إله، لله",
        "👍🏽 🇻🇳 हिन्दी ที่นี่",
        "100",
    ])
}

fn signs() -> Script {
    stored(&[
        "-500",
        "\u{2010}500",
        "\u{2011}500",
        "\u{2212}500",
        "–500",
        "1,000",
        "1\u{201a}000",
        "1.000",
        "1\u{2024}000",
        "10:30",
        "10\u{2236}30",
        "'5",
        "’5",
        "\u{2032}5",
        "2 – 3 — “khách” ‘hàng’…",
    ])
}

fn stored(values: &[&str]) -> Script {
    let codes = |text: &str| {
        let ascii = |c: char| match c {
            '!'..='~' => c.to_string(),
            c => format!("<{:x}>", u32::from(c)),
        };
        text.chars().map(ascii).collect::<String>()
    };
    let codes: Vec<_> = values.iter().map(|text| codes(text)).collect();
    let rows = values.iter().zip(&codes);
    let rows: Vec<_> = rows
        .map(|(text, codes)| [Some(*text), Some(&**codes)])
        .collect();
    script().text(["value", "stored"], &rows)
}

fn wide(script: Script) -> Script {
    let columns = (1..=50).map(|at| column(&format!("column_{at}"), "text", ColumnKind::Text));
    script.made(columns.collect(), 100_000, |rows| {
        let of = |at| StringArray::from_iter_values(rows.clone().map(|row| format!("{row} {at}")));
        records((1..=50).map(|at| Arc::new(of(at)) as _).collect())
    })
}

fn source(id: u64, name: &str, environment: Environment) -> Source {
    Source {
        id: SourceId::new(id),
        name: name.into(),
        environment,
        config: postgres("localhost", "orders", "tester"),
        password: PasswordState::NotGiven,
        group: None,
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
        instance: None,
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

/// As PostgreSQL 16 words it.
fn refusing(statement: &str) -> Option<DatabaseError> {
    let because = |cause, code, message| DatabaseError {
        cause: Some(cause),
        ..database_error(code, message)
    };
    if let Some(position) = statement.find("amont") {
        return Some(DatabaseError {
            hint: Some("Perhaps you meant to reference the column \"orders.amount\".".into()),
            position: Some(position),
            ..database_error("42703", "column \"amont\" does not exist")
        });
    }
    let has = |word| statement.contains(word);
    Some(match () {
        () if has("vacuumed") => DatabaseError {
            detail: Some(
                "User query might have needed to see row versions that must be removed.".into(),
            ),
            ..because(
                DatabaseCause::StoppedByReplica,
                "40001",
                "canceling statement due to conflict with recovery",
            )
        },
        () if has("payouts") => DatabaseError {
            table: Some("payouts".into()),
            ..because(
                DatabaseCause::MissingPrivilege,
                "42501",
                "permission denied for table payouts",
            )
        },
        () if has("slow") => because(
            DatabaseCause::TimeLimit {
                after: Some(Duration::from_secs(30)),
            },
            "57014",
            "canceling statement due to statement timeout",
        ),
        () if has("busy") => because(
            DatabaseCause::NoFreeConnection,
            "53300",
            "remaining connection slots are reserved for roles with the SUPERUSER attribute",
        ),
        () if has("aborted") => because(
            DatabaseCause::AbortedTransaction,
            "25P02",
            "current transaction is aborted, commands ignored until end of transaction block",
        ),
        () if has("partition") => {
            let lines = (1..20).map(|n| format!("  partition orders_2026_{n:02} đã bị khoá"));
            DatabaseError {
                detail: Some("0123456789 ".repeat(5_000 / 11)),
                ..database_error(
                    "P0001",
                    &format!("không đọc được:\n{}", lines.collect::<Vec<_>>().join("\n")),
                )
            }
        }
        () if has("wrong") => database_error("XX000", "could not open relation with OID 24601"),
        () => return None,
    })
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
