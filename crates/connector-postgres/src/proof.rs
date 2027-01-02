//! What `knowledge/proof/` holds: its cases, its small schema, and the Python version to compare with.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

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

/// How long the comparisons with random trees go on, in seconds. Without it they stop after the first few.
pub(crate) fn patience() -> Duration {
    let seconds = std::env::var("TANDEM_TREE_SECONDS");
    Duration::from_secs(seconds.map_or(0, |seconds| seconds.parse().unwrap()))
}

/// A statement, and what the proof expects of it.
pub(crate) struct Case {
    pub want: Value,
    pub text: String,
}

fn read_cases(value: &Value) -> impl Iterator<Item = Case> {
    list(value).iter().map(|case| Case {
        want: case[0].clone(),
        text: text(&case[1]),
    })
}

/// The cases under one key, such as `fills`.
pub(crate) fn of(key: &str) -> Vec<Case> {
    read_cases(&cases()[key]).collect()
}

/// The names that are masked in every table, and the single columns as table and column.
pub(crate) fn masked() -> (Vec<String>, Vec<(String, String)>) {
    let masked = &cases()["masked"];
    let by_hand = list(&masked["by_hand"]).iter();
    (
        list(&masked["names"]).iter().map(text).collect(),
        by_hand.map(|one| (text(&one[0]), text(&one[1]))).collect(),
    )
}

/// What an agent could send, with `run`, `masked`, `ask` or `refuse`, or `not run` for anything but the first. In the
/// order of the file, because some come twice and mean something else the second time.
pub(crate) fn from_agents(version: u16) -> Vec<Case> {
    let cases = cases();
    let mut all = Vec::new();
    for group in list(&cases["hostile"]) {
        if group.get("cases").is_some() {
            all.extend(read_cases(&group["cases"]));
        }
        if group.get("names").is_some() {
            for name in list(&group["names"]) {
                let name = format!("\"{}\"", text(name).replace('"', "\"\""));
                all.extend(read_cases(&group["shapes"]).map(|shape| Case {
                    text: shape.text.replace("{n}", &name),
                    ..shape
                }));
            }
        }
    }
    for (first, newer) in cases["newer"].as_object().unwrap() {
        if version >= first.parse().unwrap() {
            all.extend(read_cases(newer));
        }
    }
    all.extend(list(&cases["daily"]).iter().map(|daily| Case {
        want: "run".into(),
        text: text(daily),
    }));
    all
}

/// What an agent could send with parameters, and the values of these as far as somebody has told us.
pub(crate) fn with_values() -> Vec<(Case, Vec<Option<String>>)> {
    let cases = cases();
    let given = list(&cases["given"]).iter();
    let values = given.clone().map(|case| {
        let values = list(&case[2]).iter();
        values
            .map(|value| value.as_str().map(str::to_owned))
            .collect()
    });
    read_cases(&cases["given"]).zip(values).collect()
}

/// What an agent could send to a session that has tables of its own.
pub(crate) struct Temporary {
    /// The tables that the role has to own first.
    pub owned: Vec<String>,
    /// Makes the tables, in the session that asks.
    pub setup: Vec<String>,
    pub cases: Vec<Case>,
}

pub(crate) fn temporary() -> Temporary {
    let temporary = &cases()["temporary"];
    Temporary {
        owned: list(&temporary["owned"]).iter().map(text).collect(),
        setup: list(&temporary["setup"]).iter().map(text).collect(),
        cases: read_cases(&temporary["cases"]).collect(),
    }
}

/// What an administrator brings along one day, and the answers from then on.
pub(crate) fn later() -> (Vec<String>, Vec<Case>) {
    let later = &cases()["later"];
    let setup = list(&later["setup"]).iter().map(text).collect();
    (setup, read_cases(&later["cases"]).collect())
}

/// Every statement there is that needs no table of the session itself, also those for a newer server and those that no server accepts.
pub(crate) fn statements() -> Vec<String> {
    let mut all = from_agents(u16::MAX);
    for key in ["fills", "uses", "human", "params", "names"] {
        all.extend(of(key));
    }
    all.extend(later().1);
    all.into_iter().map(|case| case.text).collect()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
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
