//! What `knowledge/proof/` holds: its cases, its small schema, and the Python version to compare with.

use std::path::PathBuf;
use std::process::Stdio;

use serde_json::{Value, json};
use tandem_testkit::{Database, Login};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../knowledge/proof")
}

fn cases() -> Value {
    let text = std::fs::read_to_string(folder().join("cases.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Every statement there is, also those for a newer server and those that no server accepts. In the order of the file,
/// because some come twice and mean something else the second time.
pub(crate) fn statements() -> Vec<String> {
    let cases = cases();
    let mut all = Vec::new();
    for group in list(&cases["hostile"]) {
        if group.get("cases").is_some() {
            all.extend(second(&group["cases"]));
        }
        if group.get("names").is_some() {
            for name in list(&group["names"]) {
                let name = format!("\"{}\"", text(name).replace('"', "\"\""));
                let shapes = second(&group["shapes"]).into_iter();
                all.extend(shapes.map(|shape| shape.replace("{n}", &name)));
            }
        }
    }
    for version in cases["newer"].as_object().unwrap().values() {
        all.extend(second(version));
    }
    all.extend(list(&cases["daily"]).iter().map(text));
    for key in ["fills", "human", "params", "names"] {
        all.extend(second(&cases[key]));
    }
    all
}

fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

/// The statements out of `[[expected, statement], …]`.
fn second(value: &Value) -> Vec<String> {
    list(value).iter().map(|case| text(&case[1])).collect()
}

/// The small schema, and the login of an ordinary role that may read its tables.
pub(crate) async fn schema(db: &Database) -> Login {
    let setup: Vec<_> = list(&cases()["setup"]).iter().map(text).collect();
    db.execute(&setup.join("\n")).await;
    let role = db.role("agent").await;
    db.execute(&format!(
        "GRANT SELECT ON ALL TABLES IN SCHEMA public TO {role}"
    ))
    .await;
    db.login_as(&role)
}

/// The Python version at work, in a session of its own.
pub(crate) struct Python {
    child: Child,
    ask: ChildStdin,
    answers: Lines<BufReader<ChildStdout>>,
}

impl Python {
    pub fn start(db: &Database, role: &str) -> Self {
        let home = std::env::home_dir().unwrap();
        let python = home.join(".cache/tandem-dev/python/bin/python");
        let child = Command::new(&python)
            // Otherwise it writes compiled files into the repository.
            .arg("-B")
            .arg(folder().join("statement_tree_compare.py"))
            .args([&(5500 + db.version()).to_string(), db.name(), role])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let mut child = child.unwrap_or_else(|error| {
            panic!(
                "{} does not start, run scripts/dev-env.sh check: {error}",
                python.display()
            )
        });
        let ask = child.stdin.take().unwrap();
        let answers = BufReader::new(child.stdout.take().unwrap()).lines();
        Self {
            child,
            ask,
            answers,
        }
    }

    /// See the script for what it knows.
    pub async fn ask(&mut self, what: &str, value: impl Into<Value>) {
        let line = json!({ what: value.into() }).to_string() + "\n";
        self.ask.write_all(line.as_bytes()).await.unwrap();
    }

    pub async fn answer(&mut self) -> Value {
        match self.answers.next_line().await.unwrap() {
            Some(line) => serde_json::from_str(&line).unwrap(),
            None => panic!("Python has ended: {}", self.child.wait().await.unwrap()),
        }
    }
}
