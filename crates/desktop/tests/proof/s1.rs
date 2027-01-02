//! S1: a person connects, runs a statement, looks at the rows and cancels, on PostgreSQL 15 to 19.
//!
//! Every test is named after the feature in `knowledge/FEATURES.md` whose check it is. What a display cannot show better
//! is proved elsewhere, and only its end is looked at here:
//!
//! | Check | Proved by |
//! | --- | --- |
//! | SRC-1: no password in a file, also with a keychain that takes it and after a crash | `no_file_ever_holds_a_password` in `store` |
//! | SRC-1: the same causes on every version | `every_version_gives_the_same_causes` in `connector-postgres` |
//! | EDIT-3: where a statement begins and ends | the tests of `language` in `connector-postgres` |
//! | EDIT-5: the five common causes, two of which need a replica or a transaction of the human | `the_common_causes_have_a_sentence_and_keep_the_text_of_the_server` in `app` |
//! | RUN-2: less time to load more if the role has little | `a_shorter_limit_of_the_server_shortens_the_pause` in `connector-postgres` |
//! | GRID-1: every type has the text of `psql`, on 15 to 19 | `every_type_has_the_text_of_psql` in `connector-postgres` |
//!
//! Copying from the grid is due in S6, and 37 changed rows beside a paused read in S7.

use crate::{
    app::{App, new_home},
    typing::{Unikey, learn_letters, press_and_replace, press_letters},
};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use tandem_testkit::{
    Database, DifficultServer, Login, connector_api::SourceConfig, on_each_version, versions,
};

/// What a run may take to be over after Cancel, here and on the server.
const CANCELLED: Duration = Duration::from_secs(1);

/// As somebody would paste it.
pub fn address(login: &Login) -> String {
    let SourceConfig::Postgres(config) = &login.config else {
        panic!("not PostgreSQL")
    };
    let password = login
        .password
        .as_ref()
        .map_or_else(String::new, |password| format!(":{}", password.expose()));
    let mut address = format!(
        "postgres://{}{password}@{}:{}/{}",
        config.role, config.host, config.port, config.database
    );
    if let Some(authority) = &config.authority {
        address += &format!("?sslmode=verify-full&sslrootcert={}", authority.display());
    } else if password.is_empty() {
        // Without a word about it, localhost is not encrypted. These servers have no passwords.
    } else {
        address += "?sslmode=verify-full";
    }
    address
}

/// An app with one tab, which is on this database.
fn a_tab_on(db: &Database) -> App {
    let mut app = App::start();
    app.open_source(&label(db), &address(&db.login()));
    app
}

fn label(db: &Database) -> String {
    format!("orders-pg{}", db.version())
}

/// How many of our sessions have a statement or a transaction open, as the server sees it.
pub async fn open_on_the_server(db: &Database) -> String {
    db.value(
        "SELECT count(*) FROM pg_stat_activity
         WHERE application_name = 'Tandem' AND datname = current_database()
           AND (state <> 'idle' OR xact_start IS NOT NULL)",
    )
    .await
}

pub async fn until_open_on_the_server(db: &Database, sessions: &str) {
    let started = Instant::now();
    while open_on_the_server(db).await != sessions {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "not {sessions} on PostgreSQL {}",
            db.version()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn src_1_each_cause_gives_a_different_message_at_its_field() {
    let server = DifficultServer::take().await;
    let mut app = App::start();
    app.until("id:sidebar-add");
    app.drive("click id:sidebar-add");
    app.until("id:form-address");

    let fields = [
        "host", "port", "database", "schema", "role", "password", "tls",
    ];
    let mut fails = |cause: &str, login: &Login, at: &str, message: &str| {
        app.fill_address(&address(login));
        assert!(!app.is_there("id:form-failed"), "that was another address");
        app.drive("click id:form-test");
        app.until("id:form-failed");
        let marked: Vec<_> = fields
            .into_iter()
            .filter_map(|field| Some((field, app.says(&format!("id:form-{field}-note"))?)))
            .collect();
        let [(field, said)] = &marked[..] else {
            panic!("{cause}: {marked:?}");
        };
        assert_eq!(*field, at, "{cause}");
        assert!(said.starts_with(message), "{cause}: {said}");
        app.photograph(&format!("src-1-{cause}"));
    };
    fails(
        "unknown-host",
        &server.unknown_host(),
        "host",
        "No server has this name.",
    );
    fails(
        "closed-port",
        &server.closed_port(),
        "port",
        "The server refused the connection on port",
    );
    fails(
        "wrong-password",
        &server.wrong_password(),
        "password",
        "PostgreSQL refused this password for shop.",
    );
    fails(
        "untrusted-certificate",
        &server.untrusted_certificate(),
        "tls",
        "This computer does not trust the server’s certificate.",
    );
    fails(
        "unknown-database",
        &server.unknown_database(),
        "database",
        "There is no database “nowhere” on this server.",
    );
    let full = server.no_free_slot().await;
    fails(
        "no-free-slot",
        &server.login(),
        "host",
        "The server has no free connection.",
    );

    drop(full);
    app.drive("click id:form-test");
    let connected = app.until_says("id:form-connected", "Connected in");
    assert!(connected.ends_with("certificate verified."), "{connected}");
    assert!(!app.is_there("id:form-host-note"));
}

/// The one that people meet first has its own test, so that its name is in the output.
#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn src_1_wrong_password_is_named_and_the_right_one_works_at_once() {
    let server = DifficultServer::take().await;
    let mut app = App::start();
    app.fill_form("orders", &address(&server.wrong_password()));
    app.drive("click id:form-test");
    app.until_says("id:form-password-note", "refused this password for shop");
    app.drive("click id:form-password");
    app.drive("key secondary-a");
    let right = server.login().password.unwrap();
    app.drive(&format!("type {}", right.expose()));
    assert!(!app.is_there("id:form-password-note"), "it is another one");
    app.drive("click id:form-test");
    app.until("id:form-connected");
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn src_1_a_test_reports_time_version_tls_and_what_the_role_may_do() {
    on_each_version(async |db| {
        let role = db.role("reader").await;
        db.execute(&format!(
            "CREATE TABLE orders (id int); CREATE TABLE customers (id int); CREATE TABLE payouts (id int);
             GRANT SELECT ON orders, customers TO {role}; GRANT INSERT ON orders TO {role}"
        ))
        .await;
        let mut app = App::start();
        app.fill_form(&label(&db), &address(&db.login_as(&role)));
        app.drive("click id:form-test");
        let connected = app.until_says("id:form-connected", "Connected in");
        let version = format!("PostgreSQL {}", db.version());
        assert!(connected.contains(&version), "{connected}");
        assert!(connected.ends_with("not encrypted."), "{connected}");
        assert_eq!(
            app.says("id:form-rights").unwrap(),
            format!("Your role {role} can read 2 tables and write to 1 table.")
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn src_1_the_password_works_and_is_in_no_file() {
    let server = DifficultServer::take().await;
    let login = server.login();
    let home = new_home();
    let mut app = App::start_in(&home, |command| {
        command.env("TANDEM_LOG", "trace");
    });
    app.add_source("orders", &address(&login));
    // Nobody has a keychain on this display.
    app.until_says(
        "id:form-password-fate",
        "Tandem keeps it until you quit. After that it asks when you use the source.",
    );
    app.photograph("src-1-no-keychain");
    app.drive("click id:form-open");
    app.until("id:editor");
    app.run("SELECT current_user");
    app.until_says("id:run-state", "1 row, all loaded");
    assert_eq!(app.cell(0, 0).as_deref(), Some("shop"));
    app.press("ctrl+q");
    assert!(app.end().success(), "{}", app.stderr());

    let password = login.password.unwrap();
    let mut files = Vec::new();
    files_in(&home, &mut files);
    let holding = |text: &str| -> Vec<_> {
        let found = files.iter().filter(|file| {
            let content = fs::read(file).unwrap();
            content
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        });
        found
            .map(|file| file.file_name().unwrap().to_str().unwrap())
            .collect()
    };
    // The search finds what is there.
    assert!(holding("localhost").contains(&"tandem.db"), "{files:?}");
    assert!(holding("end took=").contains(&"tandem.log"), "{files:?}");
    assert_eq!(holding(password.expose()), [""; 0]);
}

fn files_in(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            files_in(&entry.path(), files);
        } else if kind.is_file() {
            files.push(entry.path());
        }
    }
}

/// Each statement takes a lock of the session with its number. The server keeps it, so it tells which ones it got.
#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn edit_3_only_the_second_of_three_statements_reaches_the_server() {
    const THREE: &str = "SELECT pg_advisory_lock(1);

-- Đối soát; not the end
DO $$
BEGIN
  PERFORM pg_advisory_lock(2);
  PERFORM 'a;b';
END
$$;

SELECT pg_advisory_lock(3);";
    on_each_version(async |db| {
        let locks = async || {
            db.value(
                "SELECT coalesce(string_agg(objid::text, ',' ORDER BY objid), 'none') FROM pg_locks
                 WHERE locktype = 'advisory' AND database =
                   (SELECT oid FROM pg_database WHERE datname = current_database())",
            )
            .await
        };
        let mut app = a_tab_on(&db);
        app.write(THREE);
        // From the end of the text into the middle of the function.
        app.drive("key up up up up up");
        app.until_says("id:editor-bracket", "Run sends lines 4 to 9");
        assert_eq!(locks().await, "none");
        app.drive("key secondary-enter");
        app.until_says("id:run-state", "DO is done");
        assert_eq!(locks().await, "2");
        app.photograph(&format!("edit-3-pg{}", db.version()));

        app.drive("key secondary-home secondary-enter");
        app.until_says("id:run-state", "1 row, all loaded");
        assert_eq!(locks().await, "1,2");
    })
    .await;
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn edit_5_the_right_word_in_the_third_statement_is_underlined_until_its_line_changes() {
    const FIVE: &str = "SELECT 1;
SELECT 2;
-- Đối soát 🧾: số tiền đã trả
SELECT 'Nguyễn Thị Hằng', amont
FROM orders;
SELECT 4;
SELECT 5;";
    on_each_version(async |db| {
        db.execute("CREATE TABLE orders (amount numeric(14,2)); INSERT INTO orders VALUES (1.50)")
            .await;
        let mut app = a_tab_on(&db);
        app.write(FIVE);
        app.drive("key up up secondary-enter");
        app.until_says("id:editor-error", "Error in line 4, at “amont”");
        assert_eq!(
            app.says("id:error-said").as_deref(),
            Some("42703: column \"amont\" does not exist")
        );
        app.until_says("id:error-more-0", "orders.amount");
        app.photograph(&format!("edit-5-pg{}", db.version()));

        // The key leads to the word, wherever the cursor was. What is typed there repairs exactly this word.
        app.drive(
            "key secondary-home f2 shift-right shift-right shift-right shift-right shift-right",
        );
        app.drive("type amount");
        assert!(!app.is_there("id:editor-error"), "its line has changed");
        app.drive("key secondary-enter");
        app.until_says("id:run-state", "1 row, all loaded");
        assert_eq!(app.cell(0, 0).as_deref(), Some("Nguyễn Thị Hằng"));
        assert_eq!(app.cell(0, 1).as_deref(), Some("1.50"));
        assert!(!app.is_there("id:error"));
    })
    .await;
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn edit_5_all_fields_are_shown_and_common_causes_have_a_plain_sentence() {
    on_each_version(async |db| {
        let role = db.role("reader").await;
        db.execute(&format!(
            "CREATE TABLE payouts (id int); ALTER ROLE {role} SET statement_timeout = '300ms'"
        ))
        .await;
        let mut app = App::start();
        app.open_source(&label(&db), &address(&db.login_as(&role)));

        app.run(
            "DO $$ BEGIN RAISE EXCEPTION 'the message' USING ERRCODE = 'P0042', DETAIL = 'the detail', HINT = 'the hint'; END $$",
        );
        app.until_says("id:error-said", "P0042: the message");
        app.until_says("id:error-more-0", "the detail");
        app.until_says("id:error-more-1", "the hint");

        app.run("SELECT * FROM payouts");
        app.until_says("id:error-said", "42501: permission denied for table payouts");
        app.until_says("id:error-plain", &format!("{role} may not"));

        app.run("SELECT pg_sleep(30)");
        app.until_says("id:error-said", "57014: canceling statement due to statement timeout");
        app.until_says("id:error-plain", "The server stops this role after");
        app.photograph(&format!("edit-5-time-limit-pg{}", db.version()));
    })
    .await;
}

/// The address is left out: nobody writes one in Vietnamese, and it is read as a whole.
const FIELDS: [&str; 5] = [
    "form-label",
    "form-host",
    "form-database",
    "form-schema",
    "form-role",
];

const VIETNAMESE: &str = "Nguyễn Ất Dậu, đối soát công nợ, tiếng Việt";

/// What a person types for it, and for one more word. The last syllable is still being composed when the keys are over.
const KEYS: [(&str, &str, &str); 2] = [
    (
        "telex",
        "Nguyeenx Aats Daauj, ddoosi soats coong nowj, tieengs Vieetj",
        "mowis",
    ),
    (
        "vni",
        "Nguye6n4 A61t Da6u5, d9o6i1 soa1t co6ng no75, tie6ng1 Vie65t",
        "mo7i1",
    ),
];

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn edit_6_unikey_writes_the_test_string_in_each_place_and_a_shortcut_does_not_disturb_it() {
    let db = Database::on(18).await;
    for (way, keys, one_more) in KEYS {
        let unikey = Unikey::start(way);
        let mut app = unikey.start_app();
        app.until("id:sidebar-add");
        app.drive("click id:sidebar-add");
        app.until("id:form-address");
        app.take_keyboard();
        for field in FIELDS {
            app.drive(&format!("click id:{field}"));
            press_letters(keys);
            // Leaving the field ends the composition.
            press_letters("\t");
            until_written(&mut app, field, way);
        }
        app.photograph(&format!("edit-6-{way}-form"));
        app.drive("click id:form-close");

        app.open_source(&label(&db), &address(&db.login()));
        app.write("SELECT '' AS written");
        app.drive("key home right right right right right right right right");
        app.take_keyboard();
        press_letters(keys);
        // While the last syllable is still open.
        app.press("ctrl+Return");
        app.until_says("id:run-state", "1 row, all loaded");
        assert_eq!(app.cell(0, 0).as_deref(), Some(VIETNAMESE), "{way}");
        press_letters(&format!(" {one_more}"));
        app.press("ctrl+Return");
        app.wait_for_cell(&format!("{VIETNAMESE} mới"));
        app.photograph(&format!("edit-6-{way}-editor"));
    }
}

/// macOS has such tools. Here they are imitated, and with the app that people get.
#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn edit_6_a_tool_that_takes_letters_back_writes_the_test_string_in_each_place() {
    let db = Database::on(18).await;
    learn_letters(VIETNAMESE);
    let mut app = App::start();
    app.until("id:sidebar-add");
    app.drive("click id:sidebar-add");
    app.until("id:form-address");
    app.take_keyboard();
    let write = || {
        let typed = KEYS[0].1.split(' ');
        for (at, (typed, word)) in typed.zip(VIETNAMESE.split(' ')).enumerate() {
            if at > 0 {
                press_letters(" ");
            }
            press_and_replace(typed, word);
        }
    };
    for field in FIELDS {
        app.drive(&format!("click id:{field}"));
        write();
        until_written(&mut app, field, "a tool");
    }
    app.drive("click id:form-close");

    app.open_source(&label(&db), &address(&db.login()));
    app.write("SELECT '' AS written");
    app.drive("key home right right right right right right right right");
    app.take_keyboard();
    write();
    app.press("ctrl+Return");
    app.until_says("id:run-state", "1 row, all loaded");
    assert_eq!(app.cell(0, 0).as_deref(), Some(VIETNAMESE));
}

fn until_written(app: &mut App, field: &str, way: &str) {
    let mut value = String::new();
    let started = Instant::now();
    while value != VIETNAMESE && started.elapsed() < Duration::from_secs(5) {
        value = app.find(&format!("id:{field}"))["value"]
            .as_str()
            .unwrap()
            .to_owned();
    }
    assert_eq!(value, VIETNAMESE, "{field}, {way}");
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn run_1_a_cancelled_sleep_is_over_within_a_second_also_on_the_server() {
    on_each_version(async |db| {
        let mut app = a_tab_on(&db);
        app.run("SELECT pg_sleep(60)");
        until_open_on_the_server(&db, "1").await;
        app.until_says("id:run-state", "Running for");

        let started = Instant::now();
        app.drive("key secondary-.");
        app.until_says("id:run-state", "Cancelled after");
        let here = started.elapsed();
        until_open_on_the_server(&db, "0").await;
        let there = started.elapsed();
        println!(
            "PostgreSQL {}: cancelled after {} ms, on the server after {} ms at the latest.",
            db.version(),
            here.as_millis(),
            there.as_millis()
        );
        assert!(there < CANCELLED, "{there:?}");
        assert_eq!(
            app.says("id:run-more").as_deref(),
            Some("No rows had arrived.")
        );

        app.run("SELECT 'the next one'");
        app.until_says("id:run-state", "1 row, all loaded");
        assert_eq!(app.cell(0, 0).as_deref(), Some("the next one"));
    })
    .await;
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn run_1_after_a_lost_connection_the_rows_stay_and_a_run_connects_again() {
    on_each_version(async |db| {
        let mut app = a_tab_on(&db);
        // A few rows at once, and then never another one. They are wide, because the server sends only full buffers.
        app.run(
            "SELECT i, repeat('x', 1000), CASE WHEN i > 400 THEN pg_sleep(60)::text END FROM generate_series(1, 450) i",
        );
        app.until_says("id:run-state", "rows so far");
        db.execute(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity
             WHERE application_name = 'Tandem' AND datname = current_database()",
        )
        .await;
        let partial = app.until_says("id:run-state", "Failed after");
        app.until_says("id:error-plain", "Connection lost after");
        assert_eq!(app.cell(0, 0).as_deref(), Some("1"), "{partial}");
        app.photograph(&format!("run-1-lost-pg{}", db.version()));

        app.run("SELECT 'connected again'");
        app.until_says("id:run-state", "1 row, all loaded");
        assert_eq!(app.cell(0, 0).as_deref(), Some("connected again"));
    })
    .await;
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn run_2_1_250_rows_load_in_three_steps() {
    on_each_version(async |db| {
        let mut app = a_tab_on(&db);
        app.run("SELECT i, 'row ' || i FROM generate_series(1, 1250) i");
        app.until_says("id:run-state", "500 rows, more available");
        app.until_says("id:run-more", "More can be loaded for");
        app.drive("click id:load-more");
        app.until_says("id:run-state", "1,000 rows, more available");
        app.drive("click id:load-more");
        app.until_says("id:run-state", "1,250 rows, all loaded");
        assert!(!app.is_there("id:load-more"));
        assert_eq!(open_on_the_server(&db).await, "0");

        app.drive("key f6 secondary-down");
        assert_eq!(app.cell(1_249, 1).as_deref(), Some("row 1250"));
        app.photograph(&format!("run-2-all-pg{}", db.version()));
    })
    .await;
}

/// One minute for all versions together.
#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn run_2_after_61_idle_seconds_no_transaction_is_open_and_a_rerun_gets_more() {
    // Wide enough that the server has not sent all of it, so that something is open there at all.
    const MANY: &str = "SELECT i, repeat('x', 1000) FROM generate_series(1, 100000) i";
    let mut app = App::start();
    let mut databases = Vec::new();
    for version in versions() {
        let db = Database::on(version).await;
        app.open_source(&label(&db), &address(&db.login()));
        app.run(MANY);
        app.until_says("id:run-state", "500 rows, more available");
        databases.push(db);
    }
    let idle = Instant::now();
    for db in &databases {
        assert_eq!(open_on_the_server(db).await, "1", "{}", db.version());
    }
    while idle.elapsed() < Duration::from_secs(61) {
        thread::sleep(Duration::from_millis(100));
    }
    for db in &databases {
        assert_eq!(open_on_the_server(db).await, "0", "{}", db.version());
    }
    app.until_says("id:run-more", "Rows may differ after a rerun.");
    assert!(!app.is_there("id:load-more"));
    assert_eq!(app.says("id:rerun").as_deref(), Some("Rerun to load more"));
    app.photograph("run-2-after-a-minute");
    app.drive("click id:rerun");
    app.until_says("id:run-state", "1,000 rows, more available");
}

/// The values of a table of many types on their whole way, from the server into the cell. The text beside each type is
/// what a screen reader says where it is not the server's.
#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn grid_1_cells_say_what_the_server_wrote() {
    const COLUMNS: &[(&str, &str, Option<&str>)] = &[
        ("boolean", "true", Some("true")),
        ("integer", "-2147483648", None),
        ("bigint", "9223372036854775807", None),
        ("numeric", "1.50", None),
        ("numeric", "'NaN'", None),
        ("double precision", "0.30000000000000004", None),
        ("date", "'infinity'", None),
        ("date", "'0044-03-15 BC'", None),
        ("timestamp", "'2026-02-01 10:12:07.120'", None),
        ("timestamptz", "'2026-02-01 10:12:07.12+07'", None),
        ("timetz", "'23:59:59.999999+07:30'", None),
        ("interval", "'1 year 2 mons -3 days 04:05:06.70'", None),
        ("uuid", "'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'", None),
        ("jsonb", "'{\"b\": null, \"a\": 1.50}'", None),
        ("bytea", "'\\x00ff41'", None),
        ("inet", "'10.0.0.1/8'", None),
        ("int[]", "'{1,NULL,3}'", None),
        ("tstzrange", "'[2026-02-01 00:00+00,)'", None),
        ("money", "'1234.50'", None),
        ("mood", "'vui'", None),
        ("text", "'Nguyễn Thị Hằng'", None),
        ("text", "'NULL'", None),
        ("text", "NULL", Some("no value, NULL")),
        ("text", "''", Some("empty text")),
        ("text", "E'a\\nb'", Some("a[line break]b")),
    ];
    on_each_version(async |db| {
        let types: Vec<_> = COLUMNS
            .iter()
            .enumerate()
            .map(|(at, (name, ..))| format!("c{at} {name}"))
            .collect();
        let values: Vec<_> = COLUMNS.iter().map(|(_, value, _)| *value).collect();
        db.execute(&format!(
            "CREATE TYPE mood AS ENUM ('vui', 'buồn'); CREATE TABLE everything ({}); INSERT INTO everything VALUES ({})",
            types.join(", "),
            values.join(", ")
        ))
        .await;
        let mut app = a_tab_on(&db);
        for (at, (name, value, said)) in COLUMNS.iter().enumerate() {
            // One at a time, because the grid has only those cells that are on the screen.
            app.run(&format!("SELECT c{at} FROM everything"));
            let expected = match said {
                Some(said) => (*said).to_owned(),
                // The bytes that `psql` prints too.
                None => db.value(&format!("SET timezone = 'UTC'; SELECT c{at} FROM everything")).await,
            };
            app.wait_for_cell(&expected);
            println!("PostgreSQL {}: {name} {value} is {expected}", db.version());
        }
        app.run("SELECT * FROM everything");
        app.until("id:table-cell-5");
        app.photograph(&format!("grid-1-pg{}", db.version()));
    })
    .await;
}

/// For whoever reads the proof: the way through the whole slice, in every look that it has.
#[tokio::test]
#[ignore = "run scripts/prove.sh S1"]
async fn a_person_connects_runs_looks_and_cancels() {
    let db = Database::on(18).await;
    db.execute(
        "CREATE TABLE orders (id bigint, code text, customer text, amount numeric(14,2), paid boolean,
           created_at timestamptz, note text);
         INSERT INTO orders SELECT 1000000 + i, 'DH-' || lpad(i::text, 6, '0'),
           (ARRAY['Nguyễn Thị Hằng', 'Đỗ Quốc Bảo', 'Trần Ngọc Ánh', 'Lê Hữu Phước'])[1 + i % 4],
           (i * 7919 % 100000) / 100.0, i % 3 > 0, '2026-02-01 08:00+07'::timestamptz + i * interval '7 min',
           (ARRAY[NULL, '', 'NULL', 'giao trước  10h', E'gọi lại\\nsau 17h'])[1 + i % 5]
           FROM generate_series(1, 25000) i",
    )
    .await;
    for (width, height) in [(1440, 900), (1240, 680)] {
        for theme in ["light", "dark"] {
            let mut app = App::start();
            app.drive(&format!("resize {width} {height}"));
            app.drive(&format!("appearance {theme}"));
            let photograph = |app: &mut App, step: &str| {
                app.photograph(&format!("way-{width}-{theme}-{step}"));
            };
            app.fill_form("orders-dev", &address(&db.login()));
            app.drive("click id:form-test");
            app.until("id:form-connected");
            photograph(&mut app, "1-tested");
            app.drive("click id:form-save");
            app.until("id:form-added");
            photograph(&mut app, "2-saved");
            app.drive("click id:form-open");
            app.until("id:editor");
            app.write(
                "-- Đơn hàng mới nhất\nSELECT * FROM orders ORDER BY id DESC;\n\nSELECT amont FROM orders;\n\nSELECT pg_sleep(60);",
            );
            app.drive("key secondary-home down secondary-enter");
            app.until_says("id:run-state", "500 rows, more available");
            photograph(&mut app, "3-rows");
            app.drive("key f6 down down right");
            photograph(&mut app, "4-in-the-rows");
            app.drive("key f6 down down secondary-enter");
            app.until("id:error");
            photograph(&mut app, "5-error");
            app.drive("key down down secondary-enter");
            app.until_says("id:run-state", "Running for 1");
            app.photograph_at_work(&format!("way-{width}-{theme}-6-running"));
            app.drive("key secondary-.");
            app.until_says("id:run-state", "Cancelled after");
            photograph(&mut app, "7-cancelled");
        }
    }
}
