//! Starts the app, drives it and takes its picture.

use crate::picture::Picture;
use serde_json::Value;
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

/// Long enough for a busy machine that draws without a graphics card.
const PATIENCE: Duration = Duration::from_secs(30);

/// One running app with a home and a data folder that nobody else has. Dropping it ends it.
pub struct App {
    child: Child,
    pub home: PathBuf,
    connection: Option<BufReader<UnixStream>>,
}

impl App {
    /// The build that has the driver, with a connection to it.
    pub fn start() -> Self {
        let mut app = Self::spawn(Path::new(env!("CARGO_BIN_EXE_tandem-desktop")), |_| {});
        let socket = app.home.join("driver");
        let stream = app.wait("the driver", || UnixStream::connect(&socket).ok());
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        app.connection = Some(BufReader::new(stream));
        app
    }

    /// Any build. `change` can take away or add to what the app finds in its environment.
    pub fn spawn(binary: &Path, change: impl FnOnce(&mut Command)) -> Self {
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        let number = STARTED.fetch_add(1, Ordering::Relaxed);
        let home = from_script("TANDEM_PROOF_WORK").join(format!("app-{number}"));
        fs::create_dir(&home).unwrap();
        let output = |name| fs::File::create(home.join(name)).unwrap();

        let mut command = Command::new(binary);
        command
            .env("HOME", &home)
            .env("TANDEM_DATA_DIR", home.join("data"))
            .env(
                "GPUI_KIT_DRIVER",
                format!("socket:{}", home.join("driver").display()),
            )
            .env("GPUI_KIT_DRIVER_SIZE", "1440x900")
            // The desktop of the person would answer on it, with its own light or dark setting.
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdin(Stdio::null())
            .stdout(output("stdout"))
            .stderr(output("stderr"));
        for name in [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ] {
            command.env_remove(name);
        }
        // Without this the app would prefer a Wayland session of the person over our display.
        command.env_remove("WAYLAND_DISPLAY");
        change(&mut command);
        let child = command.spawn().unwrap();
        Self {
            child,
            home,
            connection: None,
        }
    }

    /// Sends one line to the driver and returns its answer. What it understands: `driver` in the facts about GPUI Kit.
    pub fn drive(&mut self, line: &str) -> Value {
        let connection = self.connection.as_mut().expect("this app has no driver");
        writeln!(connection.get_mut(), "{line}").unwrap();
        let mut answer = String::new();
        connection.read_line(&mut answer).unwrap();
        let answer: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(answer["ok"], true, "{line}: {answer}");
        answer
    }

    /// The one element that matches, for example `id:start-title`.
    pub fn find(&mut self, selector: &str) -> Value {
        let found = self.drive(&format!("find {selector}"));
        assert_eq!(found["count"], 1, "{selector}: {found}");
        found["elements"][0].clone()
    }

    /// The window as the display shows it, once it has stopped changing.
    pub fn look(&mut self) -> Picture {
        let window = self.window();
        let mut before = Picture::of_window(&window);
        self.wait("a picture that stays the same", || {
            thread::sleep(Duration::from_millis(50));
            let now = Picture::of_window(&window);
            let same = now == before;
            before = now;
            same.then(|| before.clone())
        })
    }

    /// Looks and keeps the picture under this name, for the person who reads the proof.
    pub fn photograph(&mut self, name: &str) -> Picture {
        let picture = self.look();
        picture.save(&from_script("TANDEM_PROOF_PICTURES").join(format!("{name}.png")));
        picture
    }

    /// Presses a key through the display, the way a keyboard does, and not through the driver.
    pub fn press(&mut self, key: &str) {
        let window = self.window();
        run("xdotool", &["windowfocus", "--sync", &window]);
        run("xdotool", &["key", "--clearmodifiers", key]);
    }

    /// The id of the window on the display, which has to be called "Tandem" there.
    pub fn window(&mut self) -> String {
        let pid = self.child.id().to_string();
        self.wait("the window", || {
            let found = Command::new("xdotool")
                .args([
                    "search",
                    "--onlyvisible",
                    "--all",
                    "--pid",
                    &pid,
                    "--name",
                    "^Tandem$",
                ])
                .output()
                .unwrap();
            let found = String::from_utf8(found.stdout).unwrap();
            found.lines().next().map(String::from)
        })
    }

    /// Waits until the app has ended by itself.
    pub fn end(&mut self) -> ExitStatus {
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(started.elapsed() < PATIENCE, "the app does not end");
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.home.join("data/tandem.log")).unwrap()
    }

    pub fn stderr(&self) -> String {
        fs::read_to_string(self.home.join("stderr")).unwrap()
    }

    pub fn wait<T>(&mut self, what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            if let Some(ready) = ready() {
                return ready;
            }
            if let Some(status) = self.child.try_wait().unwrap() {
                panic!(
                    "the app ended with {status} before {what}: {}",
                    self.stderr()
                );
            }
            assert!(started.elapsed() < PATIENCE, "no {what}: {}", self.stderr());
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // Both fail only for an app that has already ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn run(program: &str, arguments: &[&str]) -> Output {
    let output = Command::new(program).args(arguments).output().unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{program} {arguments:?}: {problem}"
    );
    output
}

/// A path that the script hands over.
pub fn from_script(variable: &str) -> PathBuf {
    env::var_os(variable)
        .expect("run this through scripts/prove.sh")
        .into()
}
