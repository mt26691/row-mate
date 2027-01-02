//! Google's programs, as the fake of `testkit` plays them.
#![cfg(test)]

mod lists;
mod programs;
mod real;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tandem_google::Machine;
use tandem_testkit::FakeGoogle;

/// Long enough for a busy machine.
const SOON: Duration = Duration::from_secs(20);

/// A folder that is gone at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("tandem-programs-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    /// A script that can be started at once. Another process writes it: if this one had it open while a test beside it
    /// starts a program, the script would be a "text file busy" for a moment.
    fn script(&self, name: &str, text: &str) -> PathBuf {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let write = r#"printf '%s' "$1" > "$0" && chmod 755 "$0""#;
        let mut shell = Command::new("/bin/sh");
        let written = shell.args(["-c", write]).arg(&file).arg(text).status();
        assert!(written.unwrap().success());
        file
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap_or_default()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A `PATH` with what the scripts here need, and with nothing else. This computer may have a real gcloud, which no test
/// may start by accident: it has an account, and a folder that it writes into.
fn path(google: &FakeGoogle) -> String {
    let tools = bin(google).with_file_name("tools");
    if fs::create_dir(&tools).is_ok() {
        let folders = std::env::var_os("PATH").unwrap();
        for tool in ["python3", "nohup", "sleep"] {
            let mut files = std::env::split_paths(&folders).map(|folder| folder.join(tool));
            let file = files.find(|file| file.is_file()).expect(tool);
            symlink(file, tools.join(tool)).unwrap();
        }
    }
    tools.display().to_string()
}

fn bin(google: &FakeGoogle) -> PathBuf {
    google.program().parent().unwrap().into()
}

/// As an app that was started from the Dock, with a shell that says nothing and the fake in a usual folder.
fn machine(google: &FakeGoogle) -> Machine {
    Machine {
        environment: [("PATH".into(), path(google).into())].into(),
        in_terminal: false,
        shell: "/bin/false".into(),
        folders: vec![bin(google)],
        shell_takes: Duration::from_secs(3),
        version_takes: SOON,
        list_takes: SOON,
    }
}

/// A login shell that has read its files, which did `before`, and now runs what it was given.
fn shell(folder: &Folder, before: &str) -> PathBuf {
    let text = format!("#!/bin/sh\n{before}\nexec /bin/sh -c \"$4\"\n");
    folder.script("shell", &text)
}

/// A gcloud that knows its version, and otherwise does what it is told. The fake is better wherever it can play that.
fn gcloud_that(folder: &Folder, does: &str) -> Machine {
    let version = r#"{"Google Cloud SDK": "1.2.3"}"#;
    let text =
        format!("#!/bin/sh\nif [ \"$1\" = version ]; then echo '{version}'; exit; fi\n{does}\n");
    folder.script("gcloud", &text);
    Machine {
        environment: [("PATH".into(), "/nonexistent".into())].into(),
        in_terminal: false,
        shell: "/bin/false".into(),
        folders: vec![folder.0.clone()],
        shell_takes: SOON,
        version_takes: SOON,
        list_takes: SOON,
    }
}

/// One that has ended and that nobody has waited for yet is still listed, as `Z`. That does not count.
fn runs(id: &str) -> bool {
    let asked = Command::new("ps").args(["-o", "stat=", "-p", id]).output();
    let state = String::from_utf8(asked.unwrap().stdout).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !is_so() {
        assert!(start.elapsed() < SOON, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
