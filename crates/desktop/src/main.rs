//! The app itself: creates every part and connects them, without behaviour of its own.

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!("The app has no window yet.");
    ExitCode::FAILURE
}
