//! The app itself: creates every part and connects them, without behaviour of its own.

mod data;
mod log;

use std::process::ExitCode;

fn main() -> ExitCode {
    let log = log::start(data::folder());
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "start");

    match tandem_app::run(move || log.finish()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
