//! The fake gcloud says what the real one says, and everything that arrives is on record.
#![cfg(test)]

mod fake;
mod real;

use std::process::{Command, Output, Stdio};

use serde_json::Value;
use tandem_testkit::FakeGoogle;

const LINH: &str = "linh@example.com";
/// Each of them alone is enough, `--quiet` and an empty input are two more.
const LOCKS: [(&str, &str); 2] = [
    ("CLOUDSDK_CORE_DISABLE_PROMPTS", "1"),
    ("CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API", "0"),
];

#[derive(Debug, PartialEq)]
struct Said {
    code: Option<i32>,
    output: String,
    error: String,
}

impl Said {
    fn rows(&self) -> Vec<Value> {
        let rows = serde_json::from_str(&self.output);
        rows.unwrap_or_else(|error| panic!("{error} in {self:?}"))
    }
}

impl From<Output> for Said {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            output: String::from_utf8(output.stdout).unwrap(),
            error: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

/// With every lock, and with the account if the words have none.
fn gcloud(google: &FakeGoogle, words: &str) -> Command {
    let mut command = bare(google, words);
    command.arg("--quiet").envs(LOCKS);
    command
}

/// Without any lock but the empty input.
fn bare(google: &FakeGoogle, words: &str) -> Command {
    let mut command = Command::new(google.program());
    command.args(words.split(' ')).arg("--format=json");
    let about_itself = ["auth", "config", "version"];
    let is_about_itself = about_itself.iter().any(|word| words.starts_with(word));
    if !words.contains("--account") && !is_about_itself {
        command.arg(format!("--account={LINH}"));
    }
    // Whoever runs this may have set gcloud up in their own way.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("CLOUDSDK_") {
            command.env_remove(name);
        }
    }
    command
        // The real one waits for a silent server five times.
        .env("CLOUDSDK_CORE_HTTP_TIMEOUT", "5")
        .env("CLOUDSDK_CORE_DISABLE_FILE_LOGGING", "1")
        .env("CLOUDSDK_CORE_DISABLE_USAGE_REPORTING", "1")
        .env("CLOUDSDK_COMPONENT_MANAGER_DISABLE_UPDATE_CHECK", "1")
        .stdin(Stdio::null());
    command
}

fn ask(google: &FakeGoogle, words: &str) -> Said {
    gcloud(google, words).output().unwrap().into()
}

/// Whoever answers a question with this.
fn with_input(mut command: Command, input: &str) -> Said {
    use std::io::Write;
    let pipes = command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = pipes.stderr(Stdio::piped()).spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap().into()
}
