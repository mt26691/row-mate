//! The app itself: creates every part and connects them, without behaviour of its own.
//!
//! The window comes first, unless there is one already, see `single`. What needs the disk happens beside it, see
//! `opening`, and nothing at all connects to a server or asks the keychain before the human wants something.

mod data;
mod end;
mod log;
mod opening;
mod panics;
mod scratch;
mod single;

use single::Found;
use std::{
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    process::ExitCode,
    rc::Rc,
};
use tandem_runtime::Workers;

fn main() -> ExitCode {
    let folder = data::folder();
    let log = log::start(folder.clone());
    panics::keep_their_text_out(log.clone());
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "start");

    let workers = match Workers::start() {
        Ok(workers) => workers,
        Err(error) => {
            tracing::error!(kind = ?error.kind(), "no threads");
            log.finish();
            return failed("The system gives Tandem no threads to work with.");
        }
    };
    // Before signals wait for a window: until there is one, nothing could be lost by ending at once.
    let (found, asked) = single::look(workers.handle(), folder.clone());
    tracing::info!(?found, "looked for another Tandem");
    if found == Found::Shown {
        log.finish();
        return ExitCode::SUCCESS;
    }
    let quit = end::asked_for(workers.handle(), log.clone());
    let (wiring, closer) = opening::start(workers.handle(), folder, found == Found::Silent);
    let end = Rc::new(end::End::new(workers, closer, log));

    let before_exit = {
        let end = end.clone();
        move || end.reach()
    };
    let ran = catch_unwind(AssertUnwindSafe(|| {
        tandem_app::run_with(wiring, quit, single::show(asked), before_exit)
    }));
    // A window that never opened or that panicked does not come to its own end.
    end.reach();
    match ran {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(error)) => failed(&error.to_string()),
        // The hook has said where.
        Err(_) => ExitCode::FAILURE,
    }
}

/// The last words, for whoever started the app in a terminal.
fn failed(why: &str) -> ExitCode {
    say(why);
    ExitCode::FAILURE
}

/// `eprintln!` would panic if nobody reads it any more.
fn say(line: &str) {
    let line = data::without_home(line.as_bytes());
    let _ = io::stderr().write_all(&[&*line, b"\n"].concat());
}
