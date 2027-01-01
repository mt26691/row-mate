//! How the app starts and ends, with every slice: nothing that was added is lost, and nothing goes wrong in silence.

use crate::{
    app::{App, data, new_home, run},
    s1::{address, until_open_on_the_server},
};
use serde_json::Value;
use std::{
    fs,
    io::Read,
    net::{TcpListener, TcpStream},
    sync::mpsc::{Receiver, channel},
    thread,
    time::{Duration, Instant},
};
use tandem_testkit::on_each_version;

/// What an end may take if a server does not answer: two seconds for it, half a one for the log, and the rest is for a
/// busy machine.
const END: Duration = Duration::from_secs(4);

/// A server that takes every connection and never says a word.
struct SilentServer {
    address: String,
    guests: Receiver<TcpStream>,
}

impl SilentServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let (arrives, guests) = channel();
        thread::spawn(move || {
            for guest in listener.incoming() {
                if arrives.send(guest.unwrap()).is_err() {
                    break;
                }
            }
        });
        Self { address, guests }
    }
}

fn title(element: &Value) -> &str {
    element["label"].as_str().unwrap()
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn what_was_added_is_there_again_however_it_ended_and_starting_connects_to_nothing() {
    let home = new_home();
    let server = SilentServer::start();
    let ends = ["key", "window", "signal"];
    for (before, end) in ends.into_iter().enumerate() {
        let mut app = App::start_in(&home, |_| {});
        app.until("id:sidebar");
        assert_eq!(
            app.drive("find role:ListBoxOption")["count"],
            before,
            "before {end}"
        );
        app.add_source(end, &format!("postgres://tester@{}/shop", server.address));
        let started = Instant::now();
        match end {
            "key" => app.press("ctrl+q"),
            "window" => app.press("alt+F4"),
            _ => app.terminate(),
        }
        assert!(app.end().success(), "{end}: {}", app.stderr());
        println!("Ended by {end} after {} ms.", started.elapsed().as_millis());
    }
    let mut app = App::start_in(&home, |_| {});
    app.until("id:sidebar");
    for end in ends {
        app.find(&format!("role:ListBoxOption label:{end}"));
    }
    app.photograph("sources-after-a-start");
    assert!(
        server.guests.try_recv().is_err(),
        "nobody has asked for a connection"
    );
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn a_slow_disk_holds_up_neither_the_window_nor_its_end() {
    for answers in [true, false] {
        let home = new_home();
        fs::create_dir(data(&home)).unwrap();
        // Whoever reads this waits until somebody writes into it, as with a disk that has to wake up.
        let slow = data(&home).join("starts");
        run("mkfifo", &[slow.to_str().unwrap()]);

        let mut app = App::start_in(&home, |_| {});
        let waiting = app.until("id:start-title");
        assert_eq!(title(&waiting), "Opening your sources");
        assert!(
            !app.is_there("id:sidebar"),
            "an empty list looks like lost sources"
        );
        if answers {
            app.photograph("slow-disk");
            fs::write(&slow, "7\n").unwrap();
            app.until("id:sidebar");
            assert_eq!(title(&app.find("id:start-title")), "Add a source to start");
        }
        let started = Instant::now();
        app.press("ctrl+q");
        assert!(app.end().success(), "{}", app.stderr());
        assert!(started.elapsed() < END, "{:?}", started.elapsed());
    }
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn a_second_one_says_so_and_ends_and_the_first_goes_on() {
    let home = new_home();
    let mut first = App::start_in(&home, |_| {});
    first.until("id:sidebar");
    let mut second = App::start_in(&home, |_| {});
    assert_refused(&mut second, "Tandem is already open");
    first.add_source("still-there", "postgres://tester@localhost/shop");
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn a_damaged_file_is_named_in_the_window_and_left_alone() {
    let home = new_home();
    fs::create_dir(data(&home)).unwrap();
    let file = data(&home).join("tandem.db");
    let damaged = [b'x'; 8192];
    fs::write(&file, damaged).unwrap();
    let mut app = App::start_in(&home, |_| {});
    assert_refused(&mut app, "Your sources could not be read");
    assert_eq!(fs::read(&file).unwrap(), damaged);
}

/// The window says it, offers no work, and Enter closes it. Whoever started the app in a terminal reads it there too.
fn assert_refused(app: &mut App, why: &str) {
    assert_eq!(title(&app.until("id:trouble-quit")), "Quit Tandem");
    assert_eq!(title(&app.find("id:start-title")), why);
    assert!(
        !app.is_there("id:sidebar"),
        "an empty list looks like lost sources"
    );
    app.photograph(&why.to_lowercase().replace(' ', "-"));
    app.press("Return");
    assert_eq!(app.end().code(), Some(1));
    assert!(app.stderr().contains(why), "{}", app.stderr());
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn a_server_that_does_not_answer_holds_up_no_end_and_is_let_go() {
    for signal in [true, false] {
        let server = SilentServer::start();
        let mut app = App::start();
        app.fill_form(
            "silent",
            &format!("postgres://tester@{}/shop", server.address),
        );
        app.drive("click id:form-test");
        let mut guest = server.guests.recv_timeout(Duration::from_secs(30)).unwrap();
        let started = Instant::now();
        match signal {
            true => app.terminate(),
            false => app.press("ctrl+q"),
        }
        assert!(app.end().success(), "{}", app.stderr());
        assert!(started.elapsed() < END, "{:?}", started.elapsed());
        guest.set_read_timeout(Some(END)).unwrap();
        guest
            .read_to_end(&mut Vec::new())
            .expect("the connection is closed");
    }
}

#[tokio::test]
#[ignore = "run scripts/prove.sh"]
async fn quitting_ends_what_runs_and_what_waits_on_the_server() {
    on_each_version(async |db| {
        for signal in [true, false] {
            let mut app = App::start();
            app.open_source("orders", &address(&db.login()));
            app.run("SELECT i, repeat('x', 1000) FROM generate_series(1, 100000) i");
            app.until_says("id:run-state", "10,000 rows, more available");
            app.drive("key secondary-t");
            app.run("SELECT pg_sleep(60)");
            app.until_says("id:run-state", "Running for");
            // The one that waits at its limit holds its statement open too.
            until_open_on_the_server(&db, "2").await;

            let started = Instant::now();
            match signal {
                true => app.terminate(),
                false => app.press("ctrl+q"),
            }
            assert!(app.end().success(), "{}", app.stderr());
            let here = started.elapsed();
            assert!(here < END, "{here:?}");
            loop {
                let sessions = db
                    .value(
                        "SELECT count(*) FROM pg_stat_activity
                         WHERE application_name = 'Tandem' AND datname = current_database()",
                    )
                    .await;
                if sessions == "0" {
                    break;
                }
                assert!(started.elapsed() < END, "{sessions} are left");
            }
            println!(
                "PostgreSQL {}: ended after {} ms, on the server after {} ms at the latest.",
                db.version(),
                here.as_millis(),
                started.elapsed().as_millis()
            );
        }
    })
    .await;
}

/// The statements hold the marker in two parts. So whoever finds it whole has it from the server.
#[tokio::test]
#[ignore = "run scripts/prove.sh"]
async fn nothing_that_a_server_said_is_in_the_log_or_the_terminal() {
    const MARKER: &str = "tandemmarker";
    on_each_version(async |db| {
        let mut app = App::start_in(&new_home(), |command| {
            command.env("TANDEM_LOG", "trace");
        });
        app.open_source("orders", &address(&db.login()));
        app.run("SELECT 'tandem' || 'marker' FROM generate_series(1, 20000)");
        app.until_says("id:run-state", "10,000 rows, more available");
        assert_eq!(app.cell(0, 0).as_deref(), Some(MARKER));
        app.drive("click id:load-more");
        app.until_says("id:run-state", "20,000 rows, all loaded");
        app.run(
            "DO $$ DECLARE marker text := 'tandem' || 'marker'; BEGIN
               RAISE NOTICE '%', marker; RAISE WARNING '%', marker; RAISE LOG '%', marker;
               RAISE EXCEPTION '%', marker USING DETAIL = marker, HINT = marker, TABLE = marker, COLUMN = marker,
                 CONSTRAINT = marker, DATATYPE = marker, SCHEMA = marker;
             END $$",
        );
        app.until_says("id:error-said", MARKER);
        for more in ["id:error-more-0", "id:error-more-1"] {
            app.until_says(more, MARKER);
        }
        app.press("ctrl+q");
        assert!(app.end().success(), "{}", app.stderr());

        let log = app.log();
        assert_eq!(log.matches("a run ended").count(), 2, "{log}");
        for (place, text) in [("log", &log), ("terminal", &app.stderr())] {
            assert!(!text.contains(MARKER), "in the {place}: {text}");
        }
    })
    .await;
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn nothing_that_a_person_typed_is_in_the_log_or_the_terminal() {
    const MARKER: &str = "tandemmarker";
    let server = SilentServer::start();
    let home = new_home().join(MARKER);
    fs::create_dir(&home).unwrap();
    let mut app = App::start_in(&home, |command| {
        command.env("TANDEM_LOG", "trace");
    });
    let port = server.address.rsplit(':').next().unwrap();
    for (name, host) in [("unknown", MARKER), ("silent", "localhost")] {
        let address = format!("postgres://{MARKER}:{MARKER}@{host}:{port}/{MARKER}");
        app.fill_form(&format!("{MARKER}-{name}"), &address);
        app.drive("click id:form-test");
        match host {
            MARKER => drop(app.until("id:form-failed")),
            _ => drop(server.guests.recv_timeout(Duration::from_secs(30)).unwrap()),
        }
        app.drive("click id:form-save");
        app.until("id:form-added");
        app.drive("click id:form-open");
        app.until("id:editor");
        app.drive(&format!("type SELECT '{MARKER}'"));
        app.drive("key secondary-enter");
        // The other one still waits for its server when the person quits.
        if host == MARKER {
            app.wait_for_log("a run ended");
        }
    }
    app.press("ctrl+q");
    assert!(app.end().success(), "{}", app.stderr());

    let log = app.log();
    // Otherwise it holds nothing because nothing was done.
    for written in ["the keychain refused", "a run ended", "end took="] {
        assert!(log.contains(written), "no `{written}`: {log}");
    }
    for (place, text) in [("log", &log), ("terminal", &app.stderr())] {
        assert!(!text.contains(MARKER), "in the {place}: {text}");
    }
}
