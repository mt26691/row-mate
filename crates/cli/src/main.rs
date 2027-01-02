//! `tandem mcp`: passes messages between a client's standard streams and the running app.
//!
//! For clients that cannot call an address. They start this program and talk to it as if it were the server, one message
//! a line. Everything about tools, tokens and limits is decided at the app's port, and nothing here knows a tool.
//!
//! - `place` is where the app is found, and `port` calls it.
//! - `line` and `message` read what the client says, and `stream` what the app says.
//! - `bridge` keeps track of who waits for what.
//!
//! On standard output there are only messages. Nothing is logged: whoever started this program would keep the log, and
//! there are names and rows in the messages.

mod bridge;
mod line;
mod message;
mod place;
mod port;
mod refusal;
mod stream;

use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};
use tokio::runtime::Builder;

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    if arguments != ["mcp"] {
        // What was there is not repeated. Somebody may have put the token behind it.
        let _ = writeln!(
            io::stderr(),
            "Usage: tandem mcp\n\n\
            Connects an agent to Tandem. The agent starts this by itself, with the configuration that Tandem shows\n\
            under Connect an agent. The token is read from TANDEM_TOKEN, and never from an argument."
        );
        return ExitCode::from(2);
    }
    let tokio = match Builder::new_current_thread().enable_all().build() {
        Ok(tokio) => tokio,
        Err(error) => {
            let _ = writeln!(io::stderr(), "The system says no: {}", error.kind());
            return ExitCode::FAILURE;
        }
    };
    tokio.block_on(bridge::run(port::Port::new()));
    // The thread that reads the input cannot be stopped, and the client may never say anything again.
    tokio.shutdown_background();
    ExitCode::SUCCESS
}
