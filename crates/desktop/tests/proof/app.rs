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

/// The home folder of a person whom nobody else knows, with a data folder in it that the app creates.
pub fn new_home() -> PathBuf {
    let home = from_script("TANDEM_PROOF_WORK").join(format!("home-{}", number()));
    fs::create_dir(&home).unwrap();
    home
}

fn number() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// One running app. Dropping it ends it, like a crash.
pub struct App {
    child: Child,
    pub home: PathBuf,
    /// Different for each app, because several can have one home, one after the other or at once.
    number: usize,
    connection: Option<BufReader<UnixStream>>,
}

impl App {
    /// The first start of a new person.
    pub fn start() -> Self {
        Self::start_in(&new_home(), |_| {})
    }

    /// The build that has the driver, with a connection to it. What an app before has left in this home is there.
    pub fn start_in(home: &Path, change: impl FnOnce(&mut Command)) -> Self {
        let mut app = Self::spawn(
            home,
            Path::new(env!("CARGO_BIN_EXE_tandem-desktop")),
            change,
        );
        let socket = app.driver();
        let stream = app.wait("the driver", || UnixStream::connect(&socket).ok());
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        app.connection = Some(BufReader::new(stream));
        app
    }

    /// Any build. `change` can take away or add to what the app finds in its environment.
    pub fn spawn(home: &Path, binary: &Path, change: impl FnOnce(&mut Command)) -> Self {
        let number = number();
        let output = |name| fs::File::create(home.join(format!("{name}-{number}"))).unwrap();

        let mut command = Command::new(binary);
        command
            .env("HOME", home)
            .env("TANDEM_DATA_DIR", data(home))
            .env(
                "GPUI_KIT_DRIVER",
                format!("socket:{}", home.join(format!("driver-{number}")).display()),
            )
            .env("GPUI_KIT_DRIVER_SIZE", "1440x900")
            // The desktop of the person would answer on it, with its own light or dark setting, and with a keychain.
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("TANDEM_LOG")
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
            home: home.to_owned(),
            number,
            connection: None,
        }
    }

    pub fn driver(&self) -> PathBuf {
        self.home.join(format!("driver-{}", self.number))
    }

    /// Adds a source as a person does: types the address, presses Enter and then the button. There is no keychain here,
    /// so a password in the address is gone with this app.
    pub fn add_source(&mut self, name: &str, address: &str) {
        self.fill_form(name, address);
        self.drive("click id:form-save");
        self.until("id:form-added");
    }

    pub fn fill_form(&mut self, name: &str, address: &str) {
        self.until("id:sidebar-add");
        self.drive("click id:sidebar-add");
        self.until("id:form-address");
        self.drive("click id:form-address");
        self.drive(&format!("type {address}"));
        self.drive("key enter");
        // Reading it can need the disk.
        self.until("id:form-address-note");
        self.drive("click id:form-label");
        self.drive("key secondary-a");
        self.drive(&format!("type {name}"));
        self.drive("click id:form-environment-0");
    }

    /// Waits for something to appear in the window.
    pub fn until(&mut self, selector: &str) -> Value {
        let started = Instant::now();
        loop {
            let found = self.drive(&format!("find {selector}"));
            if found["count"] == 1 {
                return found["elements"][0].clone();
            }
            assert!(started.elapsed() < PATIENCE, "no {selector}: {found}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn is_there(&mut self, selector: &str) -> bool {
        self.drive(&format!("find {selector}"))["count"] != 0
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

    /// As the system does when the person logs out.
    pub fn terminate(&self) {
        run("kill", &["-TERM", &self.child.id().to_string()]);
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
        fs::read_to_string(data(&self.home).join("tandem.log")).unwrap()
    }

    /// For what the window does not show.
    pub fn wait_for_log(&mut self, text: &str) {
        let file = data(&self.home).join("tandem.log");
        self.wait(text, || {
            let log = fs::read_to_string(&file).ok()?;
            log.contains(text).then_some(())
        });
    }

    pub fn stderr(&self) -> String {
        fs::read_to_string(self.home.join(format!("stderr-{}", self.number))).unwrap()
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

pub fn data(home: &Path) -> PathBuf {
    home.join("data")
}

/// A path that the script hands over.
pub fn from_script(variable: &str) -> PathBuf {
    env::var_os(variable)
        .expect("run this through scripts/prove.sh")
        .into()
}
