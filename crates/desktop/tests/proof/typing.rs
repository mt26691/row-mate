//! Types as people write Vietnamese: through Unikey, which composes, and like a tool that takes letters back.

use crate::app::{App, from_script, new_home, run};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Where a display names the programs that compose letters.
const XIM: &str = "XIM_SERVERS";

/// Unikey on our display, through IBus, with settings and a session bus of its own.
pub struct Unikey {
    bus: Child,
    ibus: Child,
}

impl Unikey {
    /// `way` is `telex` or `vni`.
    pub fn start(way: &str) -> Self {
        let home = new_home();
        let settings = home.join("glib-2.0/settings");
        fs::create_dir_all(&settings).unwrap();
        fs::write(
            settings.join("keyfile"),
            format!("[org/freedesktop/ibus/engine/unikey]\ninput-method='{way}'\n"),
        )
        .unwrap();
        let program = |name: &str, address: Option<&str>| {
            let mut command = Command::new(name);
            command
                .env("HOME", &home)
                .envs(
                    ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"]
                        .map(|name| (name, &home)),
                )
                .env("GSETTINGS_BACKEND", "keyfile")
                // Without it IBus loses the end of a word that ends in a letter such as `ả` or `ợ`.
                .env("LC_ALL", "C.UTF-8")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            match address {
                Some(address) => command.env("DBUS_SESSION_BUS_ADDRESS", address),
                None => command.env_remove("DBUS_SESSION_BUS_ADDRESS"),
            };
            command
        };

        let mut bus = program("dbus-daemon", None)
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim();
        // The one before leaves its name there. It fails if there was none.
        let _ = Command::new("xprop")
            .args(["-root", "-remove", XIM])
            .output();
        let ibus = program("ibus-daemon", Some(address))
            .args(["--xim", "--panel=disable", "--emoji-extension=disable"])
            .spawn()
            .unwrap();
        let started = Self { bus, ibus };
        let since = Instant::now();
        loop {
            // It complains about the keyboard of a display without one, and so its exit code says nothing.
            let chosen = program("ibus", Some(address))
                .args(["engine", "Unikey"])
                .status();
            chosen.unwrap();
            let now = program("ibus", Some(address))
                .arg("engine")
                .stdout(Stdio::piped())
                .output()
                .unwrap();
            // Up to 0.14 s after the engine. An app asks for it once, when it starts, and without it all letters come
            // as they are typed.
            let server = run("xprop", &["-root", XIM]).stdout;
            let has_server = String::from_utf8_lossy(&server).contains("@server=ibus");
            if now.stdout == b"Unikey\n" && has_server {
                return started;
            }
            assert!(since.elapsed() < Duration::from_secs(30), "no Unikey");
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// An app that asks IBus for its letters. On X11 the one that people get loses some of them, see "Input methods" in
    /// `knowledge/facts/gpui-kit.md`. So this is a build with the corrected library.
    pub fn start_app(&self) -> App {
        let binary: PathBuf = from_script("TANDEM_PROOF_TYPING");
        App::start_binary(&new_home(), &binary, |command| {
            command.env("XMODIFIERS", "@im=ibus");
        })
    }
}

impl Drop for Unikey {
    fn drop(&mut self) {
        for child in [&mut self.ibus, &mut self.bus] {
            // Only so that it can take its helpers along. Both fail only if it has already ended.
            let _ = Command::new("kill").arg(child.id().to_string()).status();
            let _ = child.wait();
        }
    }
}

/// Presses these keys on the display, where an input method gets them first. The app has to have the keyboard.
pub fn press_letters(keys: &str) {
    // In another locale it knows no letters but those of English.
    run(
        "env",
        &["LC_ALL=C.UTF-8", "xdotool", "type", "--delay", "15", keys],
    );
}

/// Gives the display a key for each letter of `text` that it has none for. `xdotool` would else change a key for each
/// letter and back again, and an app that is slower than that reads the key when it is empty again.
pub fn learn_letters(text: &str) {
    let letters: BTreeSet<_> = text.chars().filter(|letter| !letter.is_ascii()).collect();
    // No keyboard of a person has these keys.
    let keys: Vec<_> = (13..=24).collect();
    assert!(letters.len() <= keys.len());
    let learned: String = letters
        .iter()
        .zip(keys)
        .map(|(letter, key)| format!("key <FK{key}> {{ [ U{:04X} ] }};\n", u32::from(*letter)))
        .collect();
    let file = new_home().join("letters.xkb");
    let keyboard = format!(
        "xkb_keymap {{
           xkb_keycodes {{ include \"evdev+aliases(qwerty)\" }};
           xkb_types {{ include \"complete\" }};
           xkb_compat {{ include \"complete\" }};
           xkb_symbols {{ include \"pc+us+inet(evdev)\" {learned} }};
         }};"
    );
    fs::write(&file, keyboard).unwrap();
    let display = env::var("DISPLAY").unwrap();
    run("xkbcomp", &["-w", "0", file.to_str().unwrap(), &display]);
}

/// Writes a word as tools do that do not compose: the letters arrive as they are typed, and are then taken back and
/// replaced.
pub fn press_and_replace(typed: &str, word: &str) {
    press_letters(typed);
    for _ in typed.chars() {
        run("xdotool", &["key", "BackSpace"]);
    }
    press_letters(word);
}
