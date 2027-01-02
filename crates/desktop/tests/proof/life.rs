//! How the app starts and ends, with every slice: nothing that was added is lost, and nothing goes wrong in silence.

use crate::{
    app::{App, data, in_front, new_home, run},
    s1::{address, until_open_on_the_server},
};
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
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
            app.drive("find role:treeitem")["count"],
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
        app.find(&format!("role:treeitem label:{end}"));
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

/// Ends without a word, and without a window of its own.
fn assert_handed_over(second: &mut App) {
    let status = second.end();
    assert_eq!(status.code(), Some(0), "{}", second.stderr());
    assert_eq!(second.stderr(), "");
}

fn windows_opened(app: &App) -> usize {
    app.log().matches("window open").count()
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn app_1_a_second_start_brings_the_first_window_forward_and_ends() {
    let home = new_home();
    let mut first = App::start_in(&home, |_| {});
    first.until("id:sidebar");
    let window = first.window();
    // With a folder of its own, so it is another Tandem and nobody asks it for anything.
    let mut other = App::start();
    other.until("id:sidebar");
    for hidden in ["behind another window", "minimised"] {
        if hidden == "minimised" {
            run("xdotool", &["windowminimize", "--sync", &window]);
        }
        let covering = other.window();
        run("xdotool", &["windowactivate", "--sync", &covering]);
        assert_eq!(in_front(), Some(covering), "{hidden}");

        let started = Instant::now();
        assert_handed_over(&mut App::start_again(&home));
        let ended = started.elapsed();
        first.wait("window in front", || {
            (in_front().as_ref() == Some(&window)).then_some(())
        });
        println!(
            "{hidden}: the second start ended after {} ms.",
            ended.as_millis()
        );
        first.photograph(&format!("brought-forward-{}", hidden.replace(' ', "-")));
    }
    assert_eq!(windows_opened(&first), 1, "{}", first.log());
    assert_eq!(windows_opened(&other), 1, "{}", other.log());
    first.add_source("still-there", "postgres://tester@localhost/shop");
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn app_1_of_five_starts_at_the_same_moment_one_is_left() {
    let home = new_home();
    let mut starts: Vec<_> = (0..5).map(|_| App::start_again(&home)).collect();
    let started = Instant::now();
    while starts.len() > 1 {
        starts.retain_mut(|start| match start.ended() {
            None => true,
            Some(status) => {
                assert_eq!(status.code(), Some(0), "{}", start.stderr());
                false
            }
        });
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{}",
            starts.len()
        );
        thread::sleep(Duration::from_millis(5));
    }
    println!("One is left after {} ms.", started.elapsed().as_millis());
    let left = &mut starts[0];
    left.window();
    left.press("ctrl+q");
    assert_eq!(left.end().code(), Some(0), "{}", left.stderr());
    assert_eq!(windows_opened(left), 1, "{}", left.log());
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn app_1_what_a_crash_leaves_is_in_nobodys_way() {
    let home = new_home();
    let mut first = App::start_in(&home, |_| {});
    first.add_source("kept", "postgres://tester@localhost/shop");
    first.signal("KILL");
    first.end();
    for left in ["tandem.lock", "tandem.sock"] {
        assert!(data(&home).join(left).exists(), "{left} is not there");
    }
    let mut next = App::start_in(&home, |_| {});
    next.until("id:sidebar");
    next.find("role:treeitem label:kept");
    assert_handed_over(&mut App::start_again(&home));
}

/// It still waits for its server when the next one starts.
/// A form that is filled in and not saved asks first. By keyboard, because the driver gets no answer from an app that has
/// ended.
fn quit_without_saving(app: &mut App) {
    app.press("ctrl+q");
    app.until("id:quit-all-the-same");
    app.press("shift+Tab");
    app.press("Return");
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn app_1_a_start_right_after_quitting_is_a_new_one() {
    let home = new_home();
    let server = SilentServer::start();
    let mut first = App::start_in(&home, |_| {});
    first.fill_form(
        "silent",
        &format!("postgres://tester@{}/shop", server.address),
    );
    first.drive("click id:form-test");
    let _guest = server.guests.recv_timeout(Duration::from_secs(30)).unwrap();
    quit_without_saving(&mut first);
    let mut next = App::start_in(&home, |_| {});
    next.until("id:sidebar");
    assert!(first.end().success(), "{}", first.stderr());
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn app_1_if_the_first_one_hangs_the_second_says_so() {
    let home = new_home();
    let mut first = App::start_in(&home, |_| {});
    first.until("id:sidebar");
    first.signal("STOP");
    let started = Instant::now();
    let mut second = App::start_in(&home, |_| {});
    second.until("id:trouble-quit");
    println!("It says so after {} ms.", started.elapsed().as_millis());
    assert_refused(&mut second, "Tandem is already open");
    first.signal("CONT");
    first.add_source("still-there", "postgres://tester@localhost/shop");
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn app_1_nonsense_and_asking_without_end_leave_the_app_usable() {
    let home = new_home();
    let mut first = App::start_in(&home, |_| {});
    first.until("id:sidebar");
    let socket = data(&home).join("tandem.sock");
    let (over, asked) = (AtomicBool::new(false), channel());
    thread::scope(|scope| {
        for words in [&b"show\n"[..], b"quit\n", &[0xff; 4096]] {
            let (socket, over, asked) = (&socket, &over, asked.0.clone());
            scope.spawn(move || {
                let mut times = 0;
                while !over.load(Ordering::Relaxed) {
                    let mut guest = UnixStream::connect(socket).unwrap();
                    // Whoever writes nonsense can be sent away before all of it is written.
                    let _ = guest.write_all(words);
                    let mut answer = Vec::new();
                    let _ = guest.read_to_end(&mut answer);
                    let expected: &[u8] = if words == b"show\n" { b"shown\n" } else { b"" };
                    assert_eq!(answer, expected);
                    times += 1;
                }
                asked.send(times).unwrap();
            });
        }
        let typed = "postgres://tester@localhost/a_name_with_many_letters";
        first.fill_form("typed-meanwhile", typed);
        // Through the display as well, where a window that loses the keyboard loses letters.
        first.drive("click id:form-label");
        first.drive("key secondary-a");
        first.take_keyboard();
        run(
            "xdotool",
            &["type", "--delay", "10", "none of these letters is lost"],
        );
        first.drive("click id:form-save");
        first.until("id:form-added");
        over.store(true, Ordering::Relaxed);
    });
    drop(asked.0);
    let times: Vec<u32> = asked.1.iter().collect();
    println!("Meanwhile they asked {times:?} times.");
    assert!(times.iter().all(|times| *times > 3), "{times:?}");
    first.find("role:treeitem label:\"none of these letters is lost\"");
}

/// A program of this name stands in for the one that shows folders, and writes down what it was asked for.
fn folders_are_shown_by(home: &Path) -> (PathBuf, PathBuf) {
    let (programs, asked) = (home.join("programs"), home.join("asked"));
    fs::create_dir(&programs).unwrap();
    let program = programs.join("xdg-open");
    fs::write(
        &program,
        format!("#!/bin/sh\necho \"$1\" >>'{}'\n", asked.display()),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    (programs, asked)
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn app_5_a_damaged_file_is_set_aside_and_the_window_says_where() {
    let home = new_home();
    fs::create_dir(data(&home)).unwrap();
    let damaged = [b'x'; 8192];
    fs::write(data(&home).join("tandem.db"), damaged).unwrap();
    let (programs, asked) = folders_are_shown_by(&home);
    let path = format!("{}:{}", programs.display(), env::var("PATH").unwrap());

    // Whoever does nothing is told again at the next start.
    for start in ["first", "second"] {
        let mut app = App::start_in(&home, |command| {
            command.env("PATH", &path);
        });
        let said = title(&app.until("id:set-aside")).to_owned();
        assert_eq!(said, "Your sources and tabs could not be read", "{start}");
        // As people write it, and the home folder of this app is its own.
        let kept = app.says("id:set-aside-path").unwrap();
        let kept = home.join(kept.strip_prefix("~/").unwrap());
        assert_eq!(fs::read(&kept).unwrap(), damaged, "{start}");
        assert_eq!(
            app.says("id:set-aside-written").as_deref(),
            Some("just now")
        );
        if start == "first" {
            app.photograph("damaged-file");
            app.drive("click id:set-aside-show");
            let shown = app.wait("somebody who shows the folder", || {
                fs::read_to_string(&asked)
                    .ok()
                    .filter(|asked| asked.ends_with('\n'))
            });
            assert_eq!(Path::new(shown.trim()), data(&home));
        } else {
            app.add_source("again", "postgres://tester@localhost/shop");
        }
        app.press("ctrl+q");
        assert!(app.end().success(), "{}", app.stderr());
    }
    let mut app = App::start_in(&home, |_| {});
    app.until("role:treeitem label:again");
    assert!(!app.is_there("id:set-aside"));
}

/// Also for an administrator, who may write everywhere.
#[test]
#[ignore = "run scripts/prove.sh"]
fn a_first_start_that_could_keep_nothing_is_refused() {
    let home = new_home();
    fs::write(data(&home), "a file in the place of the folder").unwrap();
    let mut app = App::start_in(&home, |_| {});
    assert_refused(&mut app, "The folder for your data cannot be written");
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
            false => quit_without_saving(&mut app),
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
            app.until_says("id:run-state", "500 rows, more available");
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
        app.run("SELECT 'tandem' || 'marker' FROM generate_series(1, 1000)");
        app.until_says("id:run-state", "500 rows, more available");
        assert_eq!(app.cell(0, 0).as_deref(), Some(MARKER));
        app.drive("click id:load-more");
        app.until_says("id:run-state", "1,000 rows, all loaded");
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
