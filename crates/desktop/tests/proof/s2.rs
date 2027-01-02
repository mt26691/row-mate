//! S2: sources and tabs stay, in a window that is where it was.
//!
//! Every test is named after the feature in `knowledge/FEATURES.md` whose check it is. What a display cannot show better
//! is proved elsewhere:
//!
//! | Check | Proved by |
//! | --- | --- |
//! | APP-1: a monitor that macOS or Wayland tells from the others | the tests in `shell/place.rs` of `app` |
//! | APP-1: what hides at which width, every key and the mouse | `panels.rs` and `tabs/split.rs` in the tests of `app` |
//! | APP-5: a damaged file | `app_5_a_damaged_file_is_set_aside_and_the_window_says_where` in `life.rs` |
//! | SRC-2: a removed source takes its entry out of the keychain, which this display does not have | `a_source_goes_with_its_password_its_runs_and_its_connections` in `runtime` |
//! | SRC-2: a stored source that this version does not understand | `unreadable.rs` in the tests of `app` |
//! | SRC-8: every way to change groups, by keyboard and mouse, each with Undo | `groups.rs` in the tests of `app` |
//! | SCH-1: every state of the tree, every key and the mouse | `schema.rs` in the tests of `app`, and its pictures in the example `look` |
//! | SCH-1: 5,000 tables in frames of 16 ms, and a letter in the filter within 100 ms | the example `measure` of `app`, with `tree` |
//! | TAB-2: a power cut in the middle of saving | `going_on.rs` in `store` |

use crate::{
    app::{App, new_home, run},
    s0::tokens,
    s1::{address, open_on_the_server},
    typing::{Unikey, press_letters},
};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tandem_testkit::{Database, DifficultServer, Login, on_each_version};

/// TAB-2 promises what was typed this long before the app dies.
const TYPED_BEFORE: Duration = Duration::from_secs(1);

const REFUNDS: &str = "-- Hoàn tiền hôm nay 🧾
SELECT id, 'Nguyễn Thị Hằng' AS customer
FROM refunds
WHERE note = E'it''s\\tfine';";

/// What a person sees of the window and of its tabs.
#[derive(Debug, PartialEq)]
struct Seen {
    window: (usize, usize),
    sources: Vec<String>,
    /// From left to right, with the one on top.
    left: Vec<(String, bool)>,
    right: Vec<(String, bool)>,
    /// How wide the sidebar and the two sides are.
    widths: [u64; 3],
    /// Of the two texts, the one with the keyboard.
    on_the_right: bool,
}

fn elements(app: &mut App, selector: &str) -> Vec<Value> {
    let found = app.drive(&format!("find {selector}"));
    found["elements"].as_array().unwrap().clone()
}

fn label(element: &Value) -> String {
    element["label"].as_str().unwrap().to_owned()
}

fn seen(app: &mut App) -> Seen {
    let window = app.look();
    let mut bar = |side: &str| {
        let tabs = elements(app, &format!("role:tab within={side}"));
        let on_top = |tab: &Value| tab["selected"].as_bool().unwrap();
        tabs.iter().map(|tab| (label(tab), on_top(tab))).collect()
    };
    let (left, right) = (bar("side-left"), bar("side-right"));
    let sources = elements(app, "role:treeitem within=sidebar");
    Seen {
        window: (window.width, window.height),
        sources: sources.iter().map(label).collect(),
        left,
        right,
        widths: ["sidebar", "side-left", "side-right"].map(|part| width(app, part)),
        on_the_right: app.find("id:editor within=side-right")["focused"] == true,
    }
}

fn width(app: &mut App, part: &str) -> u64 {
    let width = app.find(&format!("id:{part}"))["bounds"]["width"].as_f64();
    width.unwrap().round() as u64
}

/// The whole text of the tab that has the keyboard, as a person copies it.
fn text(app: &mut App) -> String {
    app.drive("key secondary-a secondary-c");
    let copied = run("xclip", &["-selection", "clipboard", "-o"]).stdout;
    String::from_utf8(copied).unwrap()
}

/// With the size that the app gives itself, and not the one of the driver.
fn start_as_it_was(home: &Path) -> (App, Duration) {
    let started = Instant::now();
    let mut app = App::start_in(home, |command| {
        command.env_remove("GPUI_KIT_DRIVER_SIZE");
    });
    app.until("id:side-right");
    (app, started.elapsed())
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn app_1_tab_1_and_tab_2_all_is_where_it_was_after_a_crash_and_after_quitting() {
    let db = Database::on(18).await;
    db.execute("CREATE TABLE refunds (id int, note text)").await;
    let home = new_home();
    let mut app = App::start_in(&home, |command| {
        command.env_remove("GPUI_KIT_DRIVER_SIZE");
    });
    app.add_source("billing-dev", "postgres://tester@localhost/billing");
    app.open_source("orders-dev", &address(&db.login()));

    app.run("SELECT 1 AS one");
    app.wait_for_cell("1");
    app.write(REFUNDS);
    for statement in ["SELECT 2 FROM payouts", "SELECT 3", "SELECT 4 FROM locks"] {
        app.drive("key secondary-t");
        app.write(statement);
    }
    // Closes "locks", names the one without a name, and puts it before "payouts".
    app.drive("key secondary-w shift-f6 secondary-a");
    app.drive("type three");
    app.drive("key enter ctrl-shift-pageup");

    let window = app.window();
    run("xdotool", &["windowsize", "--sync", &window, "1420", "860"]);
    app.drive("drag id:sidebar-edge 241 400");
    app.drive("key secondary-\\");
    app.until("id:side-right");
    app.drive("drag id:divider 840 400");
    // To the left, to its other tab, and back.
    app.drive("key ctrl-alt-\\ ctrl-tab ctrl-alt-\\");
    app.drive("type 3");
    thread::sleep(TYPED_BEFORE);

    app.photograph("app-1-before");
    let before = seen(&mut app);
    let [(comment, true), (payouts, false)] = &before.left[..] else {
        panic!("{:?}", before.left);
    };
    assert!(comment.starts_with("Hoàn tiền hôm nay 🧾"), "{comment}");
    assert!(payouts.starts_with("payouts"), "{payouts}");
    assert!(before.right[0].0.starts_with("three"), "{before:?}");
    assert_eq!(before.window, (1420, 860));
    let [sidebar, left, right] = before.widths;
    assert!(sidebar < 250 && left > right + 10, "{before:?}");
    assert!(before.on_the_right);
    app.photograph("app-1-before");
    app.signal("KILL");
    app.end();

    for end in ["a crash", "quitting"] {
        let (mut app, took) = start_as_it_was(&home);
        println!("After {end} all tabs are there in {} ms.", took.as_millis());
        assert_eq!(seen(&mut app), before, "after {end}");
        app.photograph(&format!("app-1-after-{}", end.replace(' ', "-")));
        app.until_says(
            "id:run-state within=side-left",
            "Results are not kept after a restart",
        );
        app.until_says("id:run-state within=side-right", "Nothing has run here yet");
        assert_eq!(text(&mut app), "SELECT 33", "after {end}");
        app.drive("key ctrl-alt-\\");
        assert_eq!(text(&mut app), REFUNDS, "after {end}");

        // The closed one too. It goes again, and the first one comes back to the top.
        app.drive("key secondary-shift-t");
        app.until("role:tab label:\"locks, orders-dev, Local\"");
        assert_eq!(text(&mut app), "SELECT 4 FROM locks", "after {end}");
        app.drive("key secondary-w ctrl-tab ctrl-alt-\\");
        let open = open_on_the_server(&db).await;
        let sessions = db
            .value("SELECT count(*) FROM pg_stat_activity WHERE application_name = 'Tandem' AND datname = current_database()")
            .await;
        assert_eq!((&*open, &*sessions), ("0", "0"), "nobody has used a source");
        app.press("ctrl+q");
        assert!(app.end().success(), "{}", app.stderr());
    }
}

/// A display without a window manager, which would place the windows itself.
struct Display {
    server: Child,
    name: String,
}

impl Display {
    /// Of X11, for which all monitors are one display.
    fn of(width: u32, height: u32) -> Self {
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-nolisten", "tcp", "-screen", "0"])
            .arg(format!("{width}x{height}x24"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut number = String::new();
        // The server writes it when it is ready.
        BufReader::new(server.stdout.take().unwrap())
            .read_line(&mut number)
            .unwrap();
        Self {
            server,
            name: format!(":{}", number.trim()),
        }
    }

    fn start(&self, home: &Path) -> App {
        let mut app = App::start_in(home, |command| {
            command
                .env_remove("GPUI_KIT_DRIVER_SIZE")
                .env("DISPLAY", &self.name);
        });
        app.until("id:sidebar");
        app
    }

    fn xdotool(&self, arguments: &[&str]) -> String {
        let done = Command::new("xdotool")
            .env("DISPLAY", &self.name)
            .args(arguments)
            .output()
            .unwrap();
        assert!(done.status.success(), "{arguments:?}");
        String::from_utf8(done.stdout).unwrap()
    }

    fn window(&self) -> String {
        let found = self.xdotool(&["search", "--sync", "--onlyvisible", "--name", "^Tandem$"]);
        found.lines().next().unwrap().to_owned()
    }

    /// Left, top, width and height.
    fn place(&self) -> [i32; 4] {
        let window = self.window();
        let said = self.xdotool(&["getwindowgeometry", "--shell", &window]);
        ["X=", "Y=", "WIDTH=", "HEIGHT="].map(|name| {
            let line = said.lines().find_map(|line| line.strip_prefix(name));
            line.unwrap().parse().unwrap()
        })
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

#[test]
#[ignore = "run scripts/prove.sh S2"]
fn app_1_a_window_from_a_monitor_that_is_gone_can_be_seen() {
    let home = new_home();
    let layout =
        |app: &mut App| ["sidebar", "side-left", "side-right"].map(|part| width(app, part));
    let (place, widths) = {
        let both = Display::of(2880, 900);
        let mut app = both.start(&home);
        app.add_source("orders-dev", "postgres://tester@localhost/orders");
        app.drive("key escape secondary-t");
        app.until("id:editor");
        let window = both.window();
        both.xdotool(&["windowsize", "--sync", &window, "1420", "800"]);
        both.xdotool(&["windowmove", "--sync", &window, "1450", "60"]);
        app.drive("drag id:sidebar-edge 241 400");
        app.drive("key secondary-\\");
        app.until("id:side-right");
        let before = (both.place(), layout(&mut app));
        thread::sleep(TYPED_BEFORE);
        app.terminate();
        assert!(app.end().success(), "{}", app.stderr());

        let mut app = both.start(&home);
        assert_eq!((both.place(), layout(&mut app)), before);
        app.terminate();
        app.end();
        before
    };
    assert_eq!(place, [1450, 60, 1420, 800]);

    let one = Display::of(1440, 900);
    let mut app = one.start(&home);
    let [left, top, width, height] = one.place();
    assert_eq!([width, height], [1420, 800]);
    assert!(
        left >= 0 && top >= 0 && left + width <= 1440 && top + height <= 900,
        "{left}, {top}"
    );
    assert_eq!(layout(&mut app), widths);
}

/// Names with all that a name can have, in a schema that is not in the path.
const DIFFICULT: [(&str, &str); 3] = [
    ("Đơn.hàng \"x\" ", "don hang"),
    ("two\nlines", "two"),
    (
        "N23456789012345678901234567890123456789012345678901234567890123",
        "n234",
    ),
];

#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn sch_1_and_sch_3_a_table_is_found_by_typing_and_opened_whatever_its_name() {
    on_each_version(async |db| {
        let quoted = |name: &str| format!("\"Kho hàng\".\"{}\"", name.replace('"', "\"\""));
        db.execute("CREATE SCHEMA \"Kho hàng\"; CREATE EXTENSION hstore")
            .await;
        for (at, (name, _)) in DIFFICULT.iter().enumerate() {
            let name = quoted(name);
            db.execute(&format!("CREATE TABLE {name} AS SELECT {at} AS a"))
                .await;
        }
        let home = new_home();
        let mut app = App::start_in(&home, |_| {});
        app.add_source("orders-dev", &address(&db.login()));
        app.drive("key escape secondary-1 right");
        app.until("label:\"Kho hàng, schema, 3 tables\"");
        // The first schema is that of the path.
        app.drive("key down down right");
        app.until("label:\"twoU+000Alines, table\"");

        for (at, (name, typed)) in DIFFICULT.iter().enumerate() {
            app.drive(&format!("type {typed}"));
            app.until_says("id:schema-told", "1 found");
            app.photograph(&format!("sch-1-found-{at}-pg{}", db.version()));
            app.drive("key enter");
            app.wait_for_cell(&at.to_string());
            assert_eq!(text(&mut app), format!("SELECT * FROM {};", quoted(name)));
            // Back to the tree, which still shows what was found.
            app.drive("key secondary-1");
            app.drive("key escape");
        }
    })
    .await;
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn sch_1_and_sch_3_a_table_is_found_among_5_000_in_a_moment() {
    on_each_version(async |db| {
        // In steps, because one transaction can lock only so many tables.
        db.execute(
            "CREATE SCHEMA \"Sales\";
             CREATE TABLE \"Sales\".\"Order Items\" AS SELECT 7 AS a;
             CREATE PROCEDURE make() LANGUAGE plpgsql AS $$ BEGIN
                 CREATE TABLE payments (id int) PARTITION BY RANGE (id);
                 FOR n IN 1..400 LOOP
                     EXECUTE format('CREATE TABLE payments_%1$s PARTITION OF payments FOR VALUES FROM (%1$s) TO (%2$s)', n, n + 1);
                     IF n % 100 = 0 THEN COMMIT; END IF;
                 END LOOP;
                 FOR n IN 1001..5999 LOOP
                     EXECUTE format('CREATE TABLE archive_%s (id int, note text)', n);
                     IF n % 100 = 0 THEN COMMIT; END IF;
                 END LOOP;
             END $$",
        )
        .await;
        db.execute("CALL make()").await;
        db.execute("DROP PROCEDURE make").await;
        let mut app = App::start_in(&new_home(), |_| {});
        app.add_source("orders-dev", &address(&db.login()));
        app.drive("key escape");
        app.drive("key secondary-1 right");
        app.until("label:\"public, schema, 5,000 tables\"");
        app.drive("key down right");
        app.until_says("id:schema-told", "public, 5,000 tables");
        // Behind it are the other schema and what PostgreSQL itself has.
        app.drive("key end up up");
        app.until("label:\"payments, table\"");
        app.drive("key right");
        // Below it, and so below the window.
        app.drive("key end up up");
        app.until("label:\"Partitions, 400\"");
        app.photograph(&format!("sch-1-partitions-pg{}", db.version()));

        // The filter looks only into what was read.
        app.drive("key end up right");
        app.until_says("id:schema-told", "Sales, 1 table");

        let mut took = Vec::new();
        for (typed, found) in [
            ("e", "5,000 found"),
            ("_", "4,999 found"),
            ("4", "1,000 found"),
            ("7", "100 found"),
            ("1", "10 found"),
            ("1", "1 found"),
        ] {
            let from = Instant::now();
            app.drive(&format!("type {typed}"));
            app.until(&format!("label:\"public, schema, {found}\""));
            took.push(from.elapsed());
        }
        println!("PostgreSQL {}: each letter took {took:?}.", db.version());
        // Several frames of a build that is not optimised, and the ways of the driver. The 100 ms of the check are for
        // a release, where `measure` needs 11 ms. This only notices if the time grows with the tables.
        assert!(
            took.iter().min() < Some(&Duration::from_secs(1)),
            "{took:?}"
        );

        app.drive("key escape");
        app.drive("type order items");
        app.until_says("id:schema-told", "1 found");
        app.drive("key enter");
        app.wait_for_cell("7");
        assert_eq!(text(&mut app), "SELECT * FROM \"Sales\".\"Order Items\";");
    })
    .await;
}

/// Every version has other views, and all of them stand behind one folded row.
#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn sch_1_and_sch_3_a_view_of_postgresql_opens_from_the_tree() {
    on_each_version(async |db| {
        let pg = db.version();
        let mut app = App::start_in(&new_home(), |_| {});
        app.add_source("orders-dev", &address(&db.login()));
        app.drive("key escape secondary-1 right");
        app.until("label:\"public, schema, 0 tables\"");
        app.drive("key down right");
        app.until_says("id:schema-told", "public, 0 tables");
        app.drive("key end");
        app.photograph(&format!("sch-1-system-folded-pg{pg}"));

        app.drive("type pg_stat_activity");
        app.until_says("id:nothing-found", "The system schemas are not read yet");
        app.photograph(&format!("sch-1-system-not-read-pg{pg}"));
        app.drive("click id:nothing-found/1");
        app.until("label:\"pg_stat_activity, view\"");
        app.photograph(&format!("sch-1-system-found-pg{pg}"));
        // The button has gone with its message, and one more Enter for it does nothing. An arrow key chooses a row first.
        app.drive("key enter");
        assert_eq!(app.says("id:run-state"), None);
        app.drive("key down enter");
        // The server itself has some sessions, and so have we.
        app.until_says("id:run-state", " rows, all loaded");
        let expected = "SELECT * FROM pg_catalog.pg_stat_activity;";
        assert_eq!(text(&mut app), expected);

        // And without a filter. The view stays chosen, so its schema is open, far below the first row.
        app.drive("key secondary-1");
        app.drive("key escape");
        app.drive("key home");
        app.photograph(&format!("sch-1-system-open-pg{pg}"));
        let rows = elements(&mut app, "role:treeitem");
        let has = |row: &str| rows.iter().any(|one| label(one).starts_with(row));
        assert!(has("information_schema, schema, 4 tables"), "{rows:?}");
        assert!(has("pg_aggregate, table, ") && !has("pg_toast"), "{rows:?}");
    })
    .await;
}

/// The first letter is typed where there is no field yet, and the next ones change it.
#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn sch_1_and_edit_6_unikey_finds_a_name_from_its_first_letter_on() {
    let db = Database::on(18).await;
    for (at, name) in ["don", "đơn hàng", "nợ"].iter().enumerate() {
        db.execute(&format!("CREATE TABLE \"{name}\" AS SELECT {at} AS a"))
            .await;
    }
    for (way, order, debt) in [("telex", "ddown", "nowj"), ("vni", "d9o7n", "no75")] {
        let unikey = Unikey::start(way);
        let mut app = unikey.start_app();
        app.add_source("orders-dev", &address(&db.login()));
        app.drive("key escape");
        app.drive("key secondary-1 right");
        app.until("label:\"public, schema, 3 tables\"");
        app.drive("key down right");
        app.until("label:\"don, table\"");

        app.take_keyboard();
        press_letters(order);
        app.until_says("id:schema-told", "1 found");
        app.photograph(&format!("edit-6-{way}-in-the-tree"));
        app.press("Return");
        app.wait_for_cell("1");
        assert_eq!(
            text(&mut app),
            "SELECT * FROM public.\"đơn hàng\";",
            "{way}"
        );

        app.drive("key secondary-1");
        app.drive("key escape");
        app.take_keyboard();
        // Enter comes right behind the last letter, as from somebody who knows the name.
        press_letters(debt);
        app.press("Return");
        app.wait_for_cell("2");
    }
}

/// Unikey sends a word together with the sign that ends it, and the editor has closed the quote already.
#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn edit_3_and_edit_6_quotes_and_brackets_close_once_with_unikey() {
    let db = Database::on(18).await;
    for (way, keys) in [
        ("telex", "SELECT 'Hawngf', length('ddaya')"),
        ("vni", "SELECT 'Ha8ng2', length('d9a6y')"),
    ] {
        let unikey = Unikey::start(way);
        let mut app = unikey.start_app();
        app.open_source("orders-dev", &address(&db.login()));
        app.take_keyboard();
        press_letters(keys);
        app.press("ctrl+Return");
        app.wait_for_cell("Hằng");
        assert_eq!(app.cell(0, 1).as_deref(), Some("3"));
        assert_eq!(text(&mut app), "SELECT 'Hằng', length('đây')", "{way}");
        app.photograph(&format!("edit-3-{way}-quotes"));
    }
}

/// The server stays away after the first run, and what it had sent is still worth reading.
#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn run_1_rows_stay_when_the_next_run_cannot_connect() {
    on_each_version(async |db| {
        let role = db.role("reader").await;
        let mut app = App::start();
        app.open_source("orders-dev", &address(&db.login_as(&role)));
        app.run("SELECT id FROM generate_series(1, 2000) AS id");
        app.until_says("id:run-state", "500 rows, more available");
        db.execute(&format!("ALTER ROLE {role} CONNECTION LIMIT 0")).await;
        let cut = format!(
            "SELECT count(pg_terminate_backend(pid))::text FROM pg_stat_activity WHERE usename = '{role}'"
        );
        db.value(&cut).await;
        // The first one finds out that its connection is gone, and the second one gets no other.
        for (part, says) in [
            ("id:error-plain", "was lost before the first row"),
            ("id:error-said", "53300"),
        ] {
            app.drive("key secondary-enter");
            app.until_says(part, says);
            app.until_says("id:rows-before", "These 500 rows are from an earlier run, ");
            app.wait_for_cell("1");
        }
        app.photograph(&format!("run-1-rows-stay-pg{}", db.version()));

        db.execute(&format!("ALTER ROLE {role} CONNECTION LIMIT -1"))
            .await;
        app.drive("key secondary-enter");
        app.until_says("id:run-state", "500 rows, more available");
        assert!(!app.is_there("id:rows-before") && !app.is_there("id:error-again"));
    })
    .await;
}

#[test]
#[ignore = "run scripts/prove.sh S2"]
fn app_5_what_is_not_saved_is_said_until_it_is_saved_again() {
    const LINE: &str = "id:storage-says";
    let home = new_home();
    let mut app = App::start_on_a_weak_disk(&home);
    app.open_source("orders-dev", "postgres://tester@localhost/orders");
    app.write("SELECT 'before'");
    thread::sleep(TYPED_BEFORE);
    assert!(!app.is_there(LINE));

    app.break_disk(true);
    app.write("SELECT 'typed while nothing could be saved'");
    app.until(LINE);
    let said = app.until_says(LINE, "Your tabs are not being saved.");
    println!("{said}");
    app.photograph("app-5-not-saved");
    app.drive("click id:storage-again");
    app.until_says(LINE, "Your tabs are still not being saved.");

    app.break_disk(false);
    app.drive("click id:storage-again");
    let started = Instant::now();
    while app.is_there(LINE) {
        assert!(started.elapsed() < Duration::from_secs(10), "it stays");
        thread::sleep(Duration::from_millis(5));
    }
    app.signal("KILL");
    app.end();
    let mut app = App::start_in(&home, |_| {});
    app.until("id:editor");
    assert_eq!(
        text(&mut app),
        "SELECT 'typed while nothing could be saved'"
    );
    assert!(!app.is_there(LINE));
}

#[test]
#[ignore = "run scripts/prove.sh S2"]
fn tab_2_quitting_asks_while_the_disk_does_not_have_the_text() {
    const QUESTION: &str = "id:quit-question";
    const LOST: &str = "SELECT 'typed while nothing could be saved'";
    let home = new_home();
    let mut app = App::start_on_a_weak_disk(&home);
    app.open_source("orders-dev", "postgres://tester@localhost/orders");
    app.write("SELECT 'before'");
    thread::sleep(TYPED_BEFORE);
    app.break_disk(true);
    // At once, before anybody knows that the disk refuses it.
    app.write(LOST);
    app.press("ctrl+q");
    app.until_says(QUESTION, "“orders-dev” is not saved");
    app.photograph("tab-2-quitting");
    app.drive("key escape");
    assert!(!app.is_there(QUESTION));
    assert_eq!(text(&mut app), LOST);

    // Nobody presses anything any more.
    app.press("ctrl+q");
    app.until(QUESTION);
    app.break_disk(false);
    assert!(app.end().success(), "{}", app.stderr());
    let mut app = App::start_on_a_weak_disk(&home);
    app.until("id:editor");
    assert_eq!(text(&mut app), LOST);

    // A signal cannot wait for an answer.
    app.break_disk(true);
    app.write("SELECT 'lost'");
    app.press("ctrl+q");
    app.until(QUESTION);
    app.signal("TERM");
    assert!(app.end().success(), "{}", app.stderr());
    let mut app = App::start_in(&home, |_| {});
    app.until("id:editor");
    assert_eq!(text(&mut app), LOST);
}

/// Presses this entry in the menu of the only source.
fn choose(app: &mut App, entry: &str) {
    app.drive("key secondary-1 shift-f10");
    let entry = format!("role:menuitem label:{entry}");
    app.until(&entry);
    app.drive(&format!("click {entry}"));
}

fn secret(login: &Login) -> String {
    login.password.as_ref().unwrap().expose().to_owned()
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn src_2_and_3_a_source_is_changed_asked_for_its_password_and_removed() {
    /// The role sees its own sessions.
    const SESSIONS: &str =
        "SELECT count(*) AS sessions FROM pg_stat_activity WHERE application_name = 'Tandem'";
    const OTHER: &str = "role:menuitem label:\"orders-dev, Local\"";
    let server = DifficultServer::take().await;
    let (right, wrong) = (server.login(), server.wrong_password());
    let home = new_home();
    let mut app = App::start_in(&home, |_| {});
    app.open_source("shop-dev", &address(&right));
    app.run("SELECT 11 AS before");
    app.wait_for_cell("11");

    choose(&mut app, "Edit…");
    app.until("id:form-unchanged");
    app.photograph("src-2-form");
    app.drive("click id:form-password");
    app.drive(&format!("type {}", secret(&wrong)));
    app.drive("click id:form-save");
    let line = app.until_says("id:line-says", "Saved.");
    assert!(
        line.contains("still has a connection from before"),
        "{line}"
    );
    app.photograph("src-2-changed");

    // The next run opens a new session, and that one needs the new password.
    app.drive("key ctrl-tab");
    app.run("SELECT 22 AS still");
    app.until("id:password-question");
    app.until_says("id:password-note", "PostgreSQL refused");
    app.photograph("src-3-refused");
    app.drive(&format!("type {}", secret(&right)));
    app.drive("key enter");
    app.wait_for_cell("22");
    app.run(SESSIONS);
    app.wait_for_cell("1");

    // Nobody has a keychain here, so the next start knows of no password.
    app.signal("KILL");
    app.end();
    let mut app = App::start_in(&home, |_| {});
    app.until("id:editor");
    app.run("SELECT 33 AS later");
    app.until("id:password-question");
    app.photograph("src-3-asked");
    app.drive(&format!("type {}", secret(&right)));
    app.drive("key enter");
    app.wait_for_cell("33");
    app.drive("key secondary-t");
    app.write("SELECT 44 AS other");

    choose(&mut app, "Remove…");
    app.until_says("id:remove-question", "Remove shop-dev?");
    app.until_says("id:remove-fact-0", "2 open tabs: Keep their text");
    app.photograph("src-2-remove");
    app.drive("key escape");
    assert!(!app.is_there("id:remove-question"));
    app.drive("key delete");
    app.until("id:remove-do-it");
    app.drive("click id:remove-do-it");
    app.until_says("id:remove-question", "shop-dev was not removed");
    app.photograph("src-2-keychain-refused");
    app.drive("click id:remove-all-the-same");
    app.until("id:sources-none");
    app.until_says("id:editor-source", "Choose a source");
    app.photograph("src-2-removed");

    for kept in [secret(&right), secret(&wrong)] {
        assert!(!app.log().contains(&kept));
    }
    thread::sleep(TYPED_BEFORE);
    app.signal("KILL");
    app.end();
    let mut app = App::start_in(&home, |_| {});
    app.until("id:sources-none");

    // Both of its tabs go on with another one.
    let db = Database::on(18).await;
    for (statement, cell) in [("SELECT 44 AS other", "44"), ("SELECT 33 AS later", "33")] {
        app.until_says("id:run-state", "Source removed. Choose another.");
        assert_eq!(text(&mut app), statement);
        if app.is_there("id:sources-none") {
            app.add_source("orders-dev", &address(&db.login()));
            app.drive("click id:form-close");
            app.until("id:editor");
        }
        app.drive("click id:editor-source");
        app.until(OTHER);
        app.drive(&format!("click {OTHER}"));
        app.until_says("id:editor-source", "orders-dev");
        app.drive("key secondary-enter");
        app.wait_for_cell(cell);
        app.photograph(&format!("src-2-goes-on-{cell}"));
        app.drive("key ctrl-shift-tab");
    }
}

#[test]
#[ignore = "run scripts/prove.sh S2"]
fn edit_1_sql_has_its_colors_in_both_themes() {
    const PARTS: [(&str, &str); 4] = [
        ("SELECT FROM WHERE", "syn-keyword"),
        ("'HÒA LÊ THẮNG'", "syn-string"),
        ("1234567890", "syn-number"),
        ("-- đã hoàn tiền ███", "text-3"),
    ];
    /// So much room have the numbers of the lines, which look like a comment.
    const NUMBERS: f64 = 50.;
    let tokens = tokens();
    let mut app = App::start();
    app.open_source("orders-dev", "postgres://tester@localhost/orders");
    for (text, own) in PARTS {
        app.write(text);
        for theme in ["light", "dark"] {
            app.drive(&format!("appearance {theme}"));
            let picture = app.look();
            let mut code = app.find("id:editor")["bounds"].take();
            code["x"] = (code["x"].as_f64().unwrap() + NUMBERS).into();
            code["width"] = (code["width"].as_f64().unwrap() - NUMBERS).into();
            for (_, name) in PARTS {
                let color = tokens["color"][name][theme].as_str().unwrap();
                assert_eq!(
                    picture.has(color, &code),
                    name == own,
                    "{name} in {text}, {theme}"
                );
            }
        }
    }
    app.write(REFUNDS);
    for theme in ["light", "dark"] {
        app.drive(&format!("appearance {theme}"));
        app.photograph(&format!("edit-1-{theme}"));
    }
}

/// The tree as a screen reader says it, folded groups with `>`.
fn tree(app: &mut App) -> Vec<String> {
    let line = |row: Value| match (label(&row), row["expanded"].as_bool()) {
        (says, Some(false)) if says.contains(", group, ") => format!("> {says}"),
        (says, _) => says,
    };
    let rows = elements(app, "role:treeitem");
    rows.into_iter().map(line).collect()
}

#[tokio::test]
#[ignore = "run scripts/prove.sh S2"]
async fn src_8_sources_stand_in_groups_and_none_is_lost() {
    /// This one is a rehearsal on production, and it is among the harmless ones.
    const REHEARSAL: &str = "role:treeitem label:\"refund-rehearsal, Production\"";
    /// It is in no group, and then neither is what `+` adds.
    const ALONE: &str = "click role:treeitem label:checkout_dev";
    const APART: [&str; 5] = [
        "checkout_dev",
        "> prod, group, 1 source",
        "test, group, 2 sources",
        "staging-primary",
        "refund-rehearsal, Production",
    ];
    let db = Database::on(18).await;
    let address = address(&db.login());
    let home = new_home();
    let mut app = App::start_in(&home, |_| {});

    // In the form, with the keyboard, and then with the mouse.
    app.add_source("checkout_dev", &address);
    app.fill_form("prod-primary", &address);
    app.drive("click id:form-environment-3");
    app.drive("click id:group");
    app.drive("type prod");
    app.photograph("src-8-form");
    app.drive("key enter");
    app.drive("click id:form-save");
    app.until("id:form-added");
    app.drive(ALONE);
    app.add_source("staging-primary", &address);
    app.drive("key secondary-1 home down secondary-g");
    app.until("id:group-choose");
    app.drive("type test");
    app.photograph("src-8-choose");
    app.drive("key enter");
    app.until("id:group/test");
    app.drive(ALONE);
    app.fill_form("refund-rehearsal", &address);
    app.drive("click id:form-environment-3");
    app.drive("click id:form-save");
    app.until("id:form-added");
    app.drive(&format!("drag {REHEARSAL} to id:group/test"));
    app.until_says("id:schema-foot", "refund-rehearsal is in test now");
    app.drive("click id:group/prod");
    assert_eq!(tree(&mut app), APART);
    app.photograph("src-8-groups");

    thread::sleep(TYPED_BEFORE);
    app.signal("KILL");
    app.end();
    let mut app = App::start_in(&home, |_| {});
    app.until("id:group/prod");
    assert_eq!(tree(&mut app), APART, "the same groups, folded as before");
    app.until_says("id:schema-foot", "Nothing connects until you open a source");

    for again in [true, false] {
        app.drive("click id:group/test");
        app.drive("key shift-f6");
        app.until("id:group-name");
        app.drive("type prod");
        app.until_says("id:group-name-note", "prod exists already.");
        app.photograph("src-8-exists");
        app.drive("key enter");
        app.until_says("id:schema-foot", "“test” is part of “prod” now.");
        assert_eq!(tree(&mut app), ["checkout_dev", "> prod, group, 3 sources"]);
        app.photograph("src-8-together");
        if again {
            app.drive("key secondary-z");
            app.until("id:group/test");
            // The click before the new name has folded it.
            app.drive("click id:group/test");
            assert_eq!(tree(&mut app), APART);
        }
    }

    thread::sleep(TYPED_BEFORE);
    app.signal("KILL");
    app.end();
    let mut app = App::start_in(&home, |_| {});
    app.until("id:group/prod");
    app.drive("click id:group/prod");
    assert_eq!(
        tree(&mut app),
        [
            "checkout_dev",
            "prod, group, 3 sources",
            "prod-primary, Production",
            "staging-primary",
            "refund-rehearsal, Production",
        ]
    );
    app.photograph("src-8-one-group");
}
