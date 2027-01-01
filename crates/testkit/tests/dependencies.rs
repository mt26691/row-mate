//! Our crates use each other only the way the picture in `knowledge/ARCHITECTURE.md` shows.
#![cfg(test)]

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use serde_json::{Value, json};

const ARCHITECTURE: &str = include_str!("../../../knowledge/ARCHITECTURE.md");

struct Picture {
    crates: BTreeSet<String>,
    edges: BTreeSet<(String, String)>,
}

impl Picture {
    /// Reads the first diagram: `id["name: text"]` is a crate, `a --> b & c` are two edges.
    fn read(document: &str) -> Self {
        let diagram = document
            .split("```")
            .find_map(|part| part.strip_prefix("mermaid\n"))
            .expect("a diagram");
        let crates: BTreeMap<&str, String> = diagram
            .lines()
            .filter_map(|line| line.trim().split_once("[\""))
            .map(|(id, text)| (id, text.split([':', ' ', '"']).next().unwrap().to_owned()))
            .collect();
        let named = |id: &str| {
            crates
                .get(id.trim())
                .unwrap_or_else(|| panic!("`{id}` has no box"))
                .clone()
        };
        let edges = diagram
            .lines()
            .filter_map(|line| line.split_once("-->"))
            .flat_map(|(from, to)| to.split('&').map(move |to| (from, to)))
            .map(|(from, to)| (named(from), named(to)))
            .collect();
        Self {
            crates: crates.values().cloned().collect(),
            edges,
        }
    }

    /// One line for each crate or edge in `cargo metadata` that the picture does not have.
    fn differences(&self, metadata: &Value) -> Vec<String> {
        let mut found = Vec::new();
        for package in metadata["packages"].as_array().unwrap() {
            let from = short_name(package);
            if !self.crates.contains(from) {
                found.push(format!(
                    "`{from}` is not in the picture in knowledge/ARCHITECTURE.md"
                ));
            }
            for dependency in package["dependencies"].as_array().unwrap() {
                let to = short_name(dependency);
                let in_tests = dependency["kind"] == "dev";
                if dependency["path"].is_null()
                    || self.edges.contains(&(from.to_owned(), to.to_owned()))
                {
                    continue;
                }
                match (to, in_tests) {
                    ("testkit", true) => {}
                    ("testkit", false) => found.push(format!("`{from}` may use `testkit` only as a dev-dependency")),
                    _ => found.push(format!(
                        "`{from}` must not use `{to}`: the picture in knowledge/ARCHITECTURE.md has no such edge"
                    )),
                }
            }
        }
        found
    }
}

fn short_name(package: &Value) -> &str {
    let name = package["name"].as_str().unwrap();
    name.strip_prefix("tandem-").unwrap_or(name)
}

fn cargo(arguments: &str) -> String {
    let output = Command::new(env!("CARGO"))
        .args(arguments.split(' '))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn crates_use_each_other_as_in_the_picture() {
    let metadata = cargo("metadata --no-deps --locked --format-version 1");
    let found = Picture::read(ARCHITECTURE).differences(&serde_json::from_str(&metadata).unwrap());
    assert!(found.is_empty(), "\n{}\n", found.join("\n"));
}

/// The driver lets any program of the same user press the approval buttons.
#[test]
fn the_default_build_has_no_driver() {
    // `cargo metadata` mixes in the features of the tests. `cargo tree` resolves them like `cargo build`.
    let features = cargo(
        "tree --locked -p tandem-desktop -e no-dev --target all -i gpui-kit --depth 0 --prefix none -f {f}",
    );
    assert!(
        !features
            .trim()
            .split(',')
            .any(|feature| feature == "driver"),
        "\n`tandem-desktop` has the kit's `driver` in its default build: {features}"
    );
}

#[test]
fn what_the_picture_does_not_have_is_found() {
    let picture = Picture::read(
        "```mermaid\n  a[\"app: views\"]\n  r[\"runtime\"]\n  m[\"mcp\"]\n  a --> r\n  m --> r\n```",
    );
    let ours =
        |name: &str, kind: Value| json!({ "name": name, "kind": kind, "path": "/somewhere" });
    let app = |dependency: Value| {
        picture.differences(
            &json!({ "packages": [{ "name": "tandem-app", "dependencies": [dependency] }] }),
        )
    };

    assert_eq!(app(ours("tandem-runtime", Value::Null)), [""; 0]);
    assert_eq!(app(ours("tandem-testkit", json!("dev"))), [""; 0]);
    assert_eq!(app(json!({ "name": "serde", "kind": null })), [""; 0]);

    let edge =
        "`app` must not use `mcp`: the picture in knowledge/ARCHITECTURE.md has no such edge";
    for kind in [Value::Null, json!("dev"), json!("build")] {
        assert_eq!(app(ours("tandem-mcp", kind)), [edge]);
    }
    assert_eq!(
        app(ours("tandem-testkit", Value::Null)),
        ["`app` may use `testkit` only as a dev-dependency"]
    );

    let stranger = picture
        .differences(&json!({ "packages": [{ "name": "tandem-extra", "dependencies": [] }] }));
    assert_eq!(
        stranger,
        ["`extra` is not in the picture in knowledge/ARCHITECTURE.md"]
    );
}
