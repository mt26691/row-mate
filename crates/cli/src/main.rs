//! `tandem mcp`: passes messages between a client's standard streams and the running app.

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!("The connection to the app is not built yet.");
    ExitCode::FAILURE
}
