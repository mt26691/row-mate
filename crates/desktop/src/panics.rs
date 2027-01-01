//! A panic says where it happened and not what about: its text can hold a piece of a statement, a value or a path.

use crate::{log::Log, say};
use std::{panic, thread};

/// For the whole program, and before `Runtime::start`. The runtime stops the panics of connectors by itself, except in
/// tasks that a connector started on its own, and passes all others on to this hook.
pub fn keep_their_text_out(log: Log) {
    panic::set_hook(Box::new(move |panic| {
        let thread = thread::current();
        let thread = thread.name().unwrap_or("unnamed");
        match panic.location() {
            Some(at) => {
                let (file, line) = (at.file(), at.line());
                tracing::error!(file, line, thread, "a panic");
                say(&format!("Tandem has a fault at {file}:{line}."));
            }
            None => tracing::error!(thread, "a panic"),
        }
        // It may be the last thing that this process does.
        log.finish();
    }));
}

#[cfg(test)]
mod tests {
    use crate::{data, log};
    use std::{env, fs, process::Command, thread};

    const MARKER: &str = "tandem_marker";

    #[test]
    fn a_panic_leaves_its_place_and_not_its_text() {
        let home = env::temp_dir().join(format!("tandem-panic-{}", std::process::id()));
        let child = Command::new(env::current_exe().unwrap())
            .args(["--ignored", "--exact", "--nocapture"])
            .arg("panics::tests::panic_somewhere")
            .env("HOME", &home)
            .env("TANDEM_DATA_DIR", home.join("data"))
            .output()
            .unwrap();
        let log = fs::read_to_string(home.join("data/tandem.log")).unwrap();
        fs::remove_dir_all(&home).unwrap();

        let said = [child.stdout, child.stderr].concat();
        let said = String::from_utf8(said).unwrap();
        assert!(child.status.success(), "{said}");
        for text in [&said, &log] {
            assert!(text.contains(file!()), "where it was: {text}");
            assert!(!text.contains(MARKER), "what it said: {text}");
        }
        // Whatever comes after a panic may be the end of the process, so it is not left to the end to write it down.
        assert!(log.contains("a panic"), "{log}");
    }

    #[test]
    #[ignore = "started by a_panic_leaves_its_place_and_not_its_text"]
    fn panic_somewhere() {
        super::keep_their_text_out(log::start(data::folder()));
        let panicked = thread::spawn(|| panic!("{MARKER}")).join();
        // No panic of this test itself: nobody would see its text.
        if panicked.is_ok() {
            std::process::exit(1);
        }
    }
}
