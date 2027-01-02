//! Starts the app, drives it and takes its picture.

use crate::picture::Picture;
use serde_json::Value;
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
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
    /// Which theme the driver has asked for last. Nobody else does, and without a desktop it is light at first.
    is_dark: bool,
}

impl App {
    /// The first start of a new person.
    pub fn start() -> Self {
        Self::start_in(&new_home(), |_| {})
    }

    /// The build that has the driver, with a connection to it. What an app before has left in this home is there.
    pub fn start_in(home: &Path, change: impl FnOnce(&mut Command)) -> Self {
        Self::start_binary(
            home,
            Path::new(env!("CARGO_BIN_EXE_tandem-desktop")),
            change,
        )
    }

    /// On a disk that [`Self::break_disk`] can break.
    pub fn start_on_a_weak_disk(home: &Path) -> Self {
        // The system ends a program whose file may not grow. What is ignored before it starts stays ignored.
        let start = home.join("start");
        let binary = env!("CARGO_BIN_EXE_tandem-desktop");
        let script = format!("#!/bin/sh\ntrap '' XFSZ\nexec '{binary}'\n");
        fs::write(&start, script).unwrap();
        fs::set_permissions(&start, fs::Permissions::from_mode(0o700)).unwrap();
        Self::start_binary(home, &start, |_| {})
    }

    /// No file of this app can grow from now on, or all can again. Every write fails then, as on a disk that broke.
    pub fn break_disk(&self, broken: bool) {
        let limit = match broken {
            true => "--fsize=0:unlimited",
            false => "--fsize=unlimited:unlimited",
        };
        run("prlimit", &["--pid", &self.child.id().to_string(), limit]);
    }

    /// A start that is not expected to open a window, because there is one already.
    pub fn start_again(home: &Path) -> Self {
        Self::spawn(
            home,
            Path::new(env!("CARGO_BIN_EXE_tandem-desktop")),
            |_| {},
        )
    }

    /// Another build that has the driver.
    pub fn start_binary(home: &Path, binary: &Path, change: impl FnOnce(&mut Command)) -> Self {
        let mut app = Self::spawn(home, binary, change);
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
            is_dark: false,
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

    /// Adds a source and opens a tab on it.
    pub fn open_source(&mut self, name: &str, address: &str) {
        self.add_source(name, address);
        self.drive("click id:form-open");
        self.until("id:editor");
    }

    pub fn fill_form(&mut self, name: &str, address: &str) {
        self.until("id:sidebar-add");
        self.drive("click id:sidebar-add");
        self.until("id:form-address");
        self.fill_address(address);
        self.drive("click id:form-label");
        self.drive("key secondary-a");
        self.drive(&format!("type {name}"));
        self.drive("click id:form-environment-0");
    }

    /// Into the form that is open, over the address that is in it.
    pub fn fill_address(&mut self, address: &str) {
        self.drive("click id:form-address");
        self.drive("key secondary-a");
        self.drive(&format!("type {address}"));
        self.drive("key enter");
        // Reading it can need the disk.
        self.until("id:form-address-note");
    }

    /// Replaces the text of the tab. The cursor is at its end.
    pub fn write(&mut self, text: &str) {
        self.drive("click id:editor");
        self.drive("key secondary-a");
        self.paste(text);
    }

    /// Runs this alone, as a person does who writes it and presses the keys.
    pub fn run(&mut self, text: &str) {
        self.write(text);
        self.drive("key secondary-enter");
    }

    /// Through the clipboard of the display, because the driver types one line at most, and the editor closes quotes and
    /// indents what is typed.
    pub fn paste(&mut self, text: &str) {
        // It stays until somebody has read the text twice. With its output in our hands we would wait for that here. At
        // the lowest priority, so that whoever takes away the wait below notices that in every proof, and not once in a
        // hundred.
        let mut clipboard = Command::new("nice")
            .args(["-n", "19", "xclip", "-selection", "clipboard"])
            .args(["-loops", "2"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut input = clipboard.stdin.take().unwrap();
        input.write_all(text.as_bytes()).unwrap();
        drop(input);
        assert!(clipboard.wait().unwrap().success());
        // What has ended was only its parent, and nobody knows when the child takes the clipboard. An app that is asked
        // to paste before that pastes nothing, and the old text stays. So the first who reads it is this.
        self.wait("the text in the clipboard", || {
            let found = Command::new("timeout")
                .args(["5", "xclip", "-selection", "clipboard", "-o"])
                .output()
                .unwrap();
            (found.stdout == text.as_bytes()).then_some(())
        });
        self.drive("key secondary-v");
    }

    /// What a screen reader says for it, if it is there.
    pub fn says(&mut self, selector: &str) -> Option<String> {
        let found = self.drive(&format!("find {selector}"));
        found["elements"][0]["label"].as_str().map(String::from)
    }

    /// Waits until it says something with this in it, and returns all that it says.
    pub fn until_says(&mut self, selector: &str, part: &str) -> String {
        let started = Instant::now();
        loop {
            let said = self.says(selector);
            match &said {
                Some(said) if said.contains(part) => return said.clone(),
                _ if started.elapsed() < PATIENCE => thread::sleep(Duration::from_millis(5)),
                _ => panic!("{selector} says {said:?} and not {part:?}"),
            }
        }
    }

    /// What the grid says for a value. Both count from 0.
    pub fn cell(&mut self, row: u64, column: u64) -> Option<String> {
        // The numbers of the rows are its first column.
        self.says(&format!("id:table-cell-{}", row << 32 | (column + 1)))
    }

    /// Waits until the first value of the newest run is this one.
    pub fn wait_for_cell(&mut self, value: &str) {
        let started = Instant::now();
        loop {
            let said = self.cell(0, 0);
            if said.as_deref() == Some(value) {
                return;
            }
            assert!(started.elapsed() < PATIENCE, "{said:?} and not {value:?}");
            thread::sleep(Duration::from_millis(5));
        }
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
        if connection.read_line(&mut answer).unwrap() == 0 {
            let status = self.end();
            let (stderr, log) = (self.stderr(), self.log());
            panic!("the app ended with {status} instead of answering {line:?}: {stderr}\n{log}");
        }
        let answer: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(answer["ok"], true, "{line}: {answer}");
        if let Some(theme) = line.strip_prefix("appearance ") {
            self.is_dark = theme == "dark";
        }
        answer
    }

    /// The one element that matches, for example `id:start-title`.
    pub fn find(&mut self, selector: &str) -> Value {
        let found = self.drive(&format!("find {selector}"));
        assert_eq!(found["count"], 1, "{selector}: {found}");
        found["elements"][0].clone()
    }

    /// Waits until the display shows all that the driver could find before this.
    ///
    /// The app cannot tell. It hands over what it has drawn, and on a busy machine the driver finds things in there long
    /// before the display has them. So the app draws one picture more in the other theme and one in its own. The display
    /// shows them in this order, and nobody takes them for an old one.
    fn until_shown(&mut self) {
        let window = self.window();
        let its_own = self.is_dark;
        self.until_theme(&window, its_own);
        for is_dark in [!its_own, its_own] {
            let theme = if is_dark { "dark" } else { "light" };
            self.drive(&format!("appearance {theme}"));
            self.until_theme(&window, is_dark);
        }
    }

    fn until_theme(&mut self, window: &str, is_dark: bool) {
        self.wait("the theme on the display", || {
            (Picture::of_window(window).is_dark() == is_dark).then_some(())
        });
    }

    /// The window as the display shows it, once it has stopped changing. With a driver, everything that it could find
    /// before this is in the picture.
    pub fn look(&mut self) -> Picture {
        if self.connection.is_some() {
            self.until_shown();
        }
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

    /// The same while a statement works. Its time changes ten times a second, and on a busy machine two pictures take
    /// longer than that, so none would be like the one before.
    pub fn photograph_at_work(&mut self, name: &str) {
        self.until_shown();
        let picture = Picture::of_window(&self.window());
        picture.save(&from_script("TANDEM_PROOF_PICTURES").join(format!("{name}.png")));
    }

    /// Presses a key through the display, the way a keyboard does, and not through the driver.
    pub fn press(&mut self, key: &str) {
        self.take_keyboard();
        run("xdotool", &["key", "--clearmodifiers", key]);
    }

    /// What is pressed on the display from now on goes to this app.
    pub fn take_keyboard(&mut self) {
        let window = self.window();
        run("xdotool", &["windowfocus", "--sync", &window]);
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
        self.signal("TERM");
    }

    pub fn signal(&self, name: &str) {
        run("kill", &["-s", name, &self.child.id().to_string()]);
    }

    /// How it ended, if it did.
    pub fn ended(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().unwrap()
    }

    /// Waits until the app has ended by itself.
    pub fn end(&mut self) -> ExitStatus {
        let started = Instant::now();
        loop {
            if let Some(status) = self.ended() {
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
            if let Some(status) = self.ended() {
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

/// The id of the window that has the keyboard. Without one there is nothing in front.
pub fn in_front() -> Option<String> {
    let found = Command::new("xdotool")
        .arg("getactivewindow")
        .output()
        .unwrap();
    let found = String::from_utf8(found.stdout).unwrap();
    found.lines().next().map(String::from)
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
