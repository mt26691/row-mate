//! What cargo says nothing about: tests that never run, files that are never compiled, and rules of ours that no lint
//! knows. Each rule is tried on planted faults below.
#![cfg(test)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Tests that a person starts, because no machine can or because they say nothing in a debug build.
/// The file below `crates`, the test, and how to run it.
const BY_HAND: &[(&str, &str, &str)] = &[
    (
        "connector-postgres/src/catalog/tests/many.rs",
        "how_long_5_000_tables_take",
        "cargo test-one tandem-connector-postgres how_long_5 -- --ignored --nocapture",
    ),
    (
        "core/tests/workspace/masks.rs",
        "a_list_with_thousands_of_masked_columns_does_not_stop_the_window",
        "cargo test --release -p tandem-core thousands -- --nocapture",
    ),
    (
        "core/tests/workspace/typing.rs",
        "typing_into_50_000_lines_takes_under_a_millisecond",
        "cargo test --release -p tandem-core typing",
    ),
    (
        "google/tests/google/real.rs",
        "the_real_gcloud_leads_to_the_same_answers",
        "cargo test-one tandem-google --test google -- --ignored --nocapture",
    ),
    (
        "policy/tests/values/time.rs",
        "a_megabyte_takes_no_time_that_anybody_notices",
        "cargo test --release -p tandem-policy megabyte -- --nocapture",
    ),
    (
        "runtime/tests/runtime/speed.rs",
        "speed_of_a_large_catalog",
        "cargo test -p tandem-runtime --test runtime speed_of_a -- --ignored --nocapture",
    ),
    (
        "runtime/tests/runtime/speed.rs",
        "speed_of_reading_while_rows_arrive",
        "cargo test --release -p tandem-runtime --test runtime speed -- --ignored --nocapture",
    ),
    (
        "store/src/tests/speed.rs",
        "speed_of_saving",
        "cargo test --release -p tandem-store speed -- --ignored --nocapture",
    ),
    (
        "store/src/tests/speed.rs",
        "speed_of_the_log_of_agents",
        "cargo test --release -p tandem-store speed -- --ignored --nocapture",
    ),
    (
        "store/src/tests/speed.rs",
        "speed_of_saving_what_agents_may_do",
        "cargo test --release -p tandem-store speed -- --ignored --nocapture",
    ),
    (
        "testkit/tests/google/real.rs",
        "the_real_gcloud_says_the_same",
        "cargo test-one tandem-testkit --test google -- --ignored --nocapture",
    ),
];

/// Only here may `#[ignore]` mean that `scripts/prove.sh` runs the test.
const PROOFS: &str = "desktop/tests/proof/";

/// The only place for colours. Everything else takes them from there.
const THEME: &str = "app/src/theme/";

/// All files below `crates`, by their path from there.
type Files = BTreeMap<PathBuf, String>;

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(folder: &Path, root: &Path, files: &mut Files) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if path.is_dir() {
            read(&path, root, files);
        } else if name == "Cargo.toml" || path.extension().is_some_and(|end| end == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            files.insert(path.strip_prefix(root).unwrap().into(), text);
        }
    }
}

fn rust(files: &Files) -> impl Iterator<Item = (&PathBuf, &String)> {
    files
        .iter()
        .filter(|(path, _)| !path.ends_with("Cargo.toml"))
}

/// `name` in `mod name;`, also behind `pub` or `pub(crate)`.
fn module(line: &str) -> Option<&str> {
    let line = line.trim();
    let line = match line.strip_prefix("pub") {
        Some(rest) if rest.starts_with('(') => rest.split_once(')')?.1.trim_start(),
        Some(rest) => rest.trim_start(),
        None => line,
    };
    line.strip_prefix("mod ")?
        .split_once(';')
        .map(|(name, _)| name.trim())
}

/// Follows every `mod` from the files where cargo starts.
fn unreached(files: &Files) -> Vec<String> {
    let starts = rust(files).map(|(path, _)| path).filter(|path| {
        let below: Vec<_> = path
            .iter()
            .skip(1)
            .map(|part| part.to_str().unwrap())
            .collect();
        matches!(
            below[..],
            ["src", "lib.rs" | "main.rs"]
                | ["src", "bin", _]
                | ["tests" | "examples" | "benches", _]
                | ["tests" | "examples" | "benches", _, "main.rs"]
                | ["build.rs"]
                | ["build", "main.rs"]
        )
    });
    let mut waiting: Vec<PathBuf> = starts.cloned().collect();
    let mut reached = BTreeSet::new();
    while let Some(path) = waiting.pop() {
        let Some(text) = files.get(&path) else {
            continue;
        };
        if !reached.insert(path.clone()) {
            continue;
        }
        let here = path.parent().unwrap();
        let stem = path.file_stem().unwrap();
        // A file that is the start of a crate, or `mod.rs`, has its modules beside it. Any other one in its own folder.
        let is_start = stem == "mod" || stem == "lib" || stem == "main" || stem == "build" || {
            let depth = path.iter().count();
            path.iter().nth(1).is_some_and(|part| part == "tests") && depth == 3
        };
        let folder = if is_start {
            here.to_owned()
        } else {
            here.join(stem)
        };
        let mut elsewhere = None;
        for line in text.lines() {
            if let Some(path) = line.trim().strip_prefix("#[path = \"") {
                elsewhere = path.strip_suffix("\"]");
            } else if let Some(name) = module(line) {
                match elsewhere.take() {
                    Some(path) => waiting.push(tidy(&here.join(path))),
                    None => {
                        waiting.push(folder.join(name).with_extension("rs"));
                        waiting.push(folder.join(name).join("mod.rs"));
                    }
                }
            }
        }
    }
    rust(files)
        .filter(|(path, _)| !reached.contains(*path))
        .map(|(path, _)| {
            let path = path.display();
            format!("`crates/{path}` is never compiled, because no `mod` names it")
        })
        .collect()
}

/// Resolves `..`, as the compiler does for `#[path]`.
fn tidy(path: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in path {
        if part == ".." {
            tidy.pop();
        } else {
            tidy.push(part);
        }
    }
    tidy
}

/// The names of the functions whose attributes contain `ignore`, with the whole attribute.
fn ignored(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut attribute = String::new();
    let mut waiting = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("#[") || !attribute.is_empty() {
            attribute.push_str(line);
            if attribute.matches('[').count() > attribute.matches(']').count() {
                continue;
            }
            let attribute = std::mem::take(&mut attribute);
            let words = attribute.split(|c: char| !c.is_alphanumeric() && c != '_');
            if words.take(20).any(|word| word == "ignore") {
                waiting.push(attribute);
            }
        } else if let Some((_, name)) = line.split_once("fn ") {
            let end = name.find(|c: char| !c.is_alphanumeric() && c != '_');
            let name = &name[..end.unwrap_or(name.len())];
            found.extend(
                waiting
                    .drain(..)
                    .map(|attribute| (name.to_owned(), attribute)),
            );
        }
    }
    found
}

/// A test that is ignored has to be started by something else, or nobody notices that it never runs.
fn never_run(files: &Files, by_hand: &[(&str, &str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (path, text) in rust(files) {
        for (name, attribute) in ignored(text) {
            let by_proof = path.starts_with(PROOFS) && attribute.contains("run scripts/prove.sh");
            // The other test has to name it to start it.
            let by_test = attribute.contains("started by") && {
                let named = format!("{name}\"");
                let in_crate = |other: &Path| other.iter().next() == path.iter().next();
                rust(files).any(|(other, text)| in_crate(other) && text.contains(&named))
            };
            let by_hand = by_hand
                .iter()
                .any(|(file, test, _)| Path::new(file) == path && *test == name);
            if !(by_proof || by_test || by_hand) {
                problems.push(format!(
                    "`{name}` in crates/{} is ignored, and nothing else starts it",
                    path.display()
                ));
            }
        }
    }
    for (file, test, _) in by_hand {
        let text = files.get(Path::new(file)).map_or("", |text| text);
        if !ignored(text).iter().any(|(name, _)| name == test) {
            problems.push(format!(
                "`{test}` in BY_HAND is no ignored test in crates/{file}"
            ));
        }
    }
    problems
}

/// Rules from `CLAUDE.md` and `CRATES.md` that can be read from a line.
fn against_the_rules(files: &Files) -> Vec<String> {
    let mut problems = Vec::new();
    for (path, text) in files {
        let folder = path.iter().next().unwrap().to_str().unwrap();
        let mut dependencies = false;
        for (number, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            let problem = if path.ends_with("Cargo.toml") {
                let leaves_out = ["test = false", "doctest = false", "harness = false"];
                let leaves_out = leaves_out.contains(&line.trim())
                    || line.starts_with("autotests")
                    || line.starts_with("required-features");
                if leaves_out {
                    Some("then `cargo test --workspace` leaves tests out without a word")
                } else if line.starts_with('[') {
                    dependencies = line.trim_end_matches(']').ends_with("dependencies");
                    // `[dependencies.itoa]` would hide the version in a section of its own.
                    line.contains("dependencies.")
                        .then_some("one line for each outside crate, with `workspace = true`")
                } else if let Some(name) = line.strip_prefix("name = ")
                    && number < 3
                {
                    (name.trim_matches('"') != format!("tandem-{folder}"))
                        .then_some("a package is called `tandem-` and its folder")
                } else {
                    let stands_there = dependencies && line.contains('=') && !line.starts_with('#');
                    (stands_there && !line.contains("workspace = true"))
                        .then_some("versions stand in the Cargo.toml of the workspace only")
                }
            } else if ["rgb(", "rgba(", "hsla(", "hsl("]
                .iter()
                .any(|word| calls(code, word))
                && path.starts_with("app/src")
                && !path.starts_with(THEME)
            {
                Some("colours come from the theme")
            } else if code.contains("log_err(") {
                Some("write to the log with `tracing`: our log drops what the kit writes for us")
            } else {
                None
            };
            problems.extend(
                problem.map(|problem| {
                    format!("`crates/{}:{}`: {problem}", path.display(), number + 1)
                }),
            );
        }
    }
    problems
}

/// Whether `word` starts there, and not in the middle of a longer name.
fn calls(code: &str, word: &str) -> bool {
    code.match_indices(word).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        before.is_none_or(|c| !c.is_alphanumeric() && c != '_')
    })
}

#[test]
fn nothing_is_left_out_and_no_rule_is_broken() {
    let (crates, mut files) = (crates(), Files::new());
    read(&crates, &crates, &mut files);
    assert!(files.len() > 30, "these are not our crates");
    let mut problems = unreached(&files);
    // This file is full of planted faults.
    files.remove(Path::new("testkit/tests/sources.rs")).unwrap();
    problems.extend(never_run(&files, BY_HAND));
    problems.extend(against_the_rules(&files));
    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}

fn files(files: &[(&str, &str)]) -> Files {
    let files = files.iter();
    files
        .map(|(path, text)| (path.into(), (*text).to_owned()))
        .collect()
}

#[test]
fn a_file_that_no_mod_names_is_found() {
    let found = unreached(&files(&[
        (
            "app/src/lib.rs",
            "pub mod shell;\npub(crate) mod theme;\nmod inside {\n}",
        ),
        ("app/src/shell/mod.rs", "mod start;\n// mod forgotten;"),
        ("app/src/shell/start.rs", ""),
        ("app/src/shell/forgotten.rs", ""),
        (
            "app/src/theme.rs",
            "#[cfg(test)]\nmod tests;\n#[path = \"../build/tokens.rs\"]\nmod shared;",
        ),
        ("app/src/theme/tests.rs", ""),
        ("app/src/tests.rs", ""),
        ("app/build/main.rs", ""),
        ("app/build/tokens.rs", ""),
        ("app/tests/ui/main.rs", "mod start;"),
        ("app/tests/ui/start.rs", ""),
        ("app/tests/ui/tabs.rs", ""),
        ("app/tests/alone.rs", "mod beside;"),
        ("app/tests/beside.rs", ""),
        ("core/src/main.rs", ""),
        ("core/src/ids.rs", "not rust at all"),
    ]));
    let named =
        |path: &str| format!("`crates/{path}` is never compiled, because no `mod` names it");
    assert_eq!(
        found,
        [
            "app/src/shell/forgotten.rs",
            "app/src/tests.rs",
            "app/tests/ui/tabs.rs",
            "core/src/ids.rs"
        ]
        .map(named)
    );
}

#[test]
fn a_test_that_nothing_starts_is_found() {
    let found = never_run(
        &files(&[
            (
                "core/src/lib.rs",
                "#[test]\n#[ignore]\nfn planted() {\n}\n#[test]\nfn fine() {}",
            ),
            (
                "core/src/speed.rs",
                "#[cfg_attr(\n    debug_assertions,\n    ignore = \"slow\"\n)]\nfn in_debug() {}\n\
                 #[test]\n#[ignore = \"needs a small disk\"]\nfn known() {}",
            ),
            (
                "core/src/run.rs",
                "#[ignore = \"run scripts/prove.sh S0\"]\nfn no_proof() {}",
            ),
            (
                "store/src/tests.rs",
                "#[ignore = \"started by another test\"]\nfn child() {}\n\
                 #[ignore = \"started by another test\"]\npub async fn orphan() {}\n\
                 start(\"tests::child\");",
            ),
            (
                "desktop/tests/proof/s0.rs",
                "#[ignore = \"run scripts/prove.sh S0\"]\nfn proof() {}\n#[ignore = \"later\"]\nfn later() {}",
            ),
        ]),
        &[
            ("core/src/speed.rs", "known", "a tmpfs"),
            ("core/src/speed.rs", "gone", "nobody"),
        ],
    );
    let nothing = |name: &str, path: &str| {
        format!("`{name}` in crates/{path} is ignored, and nothing else starts it")
    };
    assert_eq!(
        found,
        [
            nothing("planted", "core/src/lib.rs"),
            nothing("no_proof", "core/src/run.rs"),
            nothing("in_debug", "core/src/speed.rs"),
            nothing("later", "desktop/tests/proof/s0.rs"),
            nothing("orphan", "store/src/tests.rs"),
            "`gone` in BY_HAND is no ignored test in crates/core/src/speed.rs".to_owned(),
        ]
    );
}

#[test]
fn a_broken_rule_is_found() {
    let found = against_the_rules(&files(&[
        (
            "core/Cargo.toml",
            "[package]\nname = \"core\"\n\n[dependencies]\n# itoa = \"1\"\nitoa = \"1\"\nserde.workspace = true\n\
             gpui-kit = { workspace = true, features = [] }\n[dev-dependencies.rand]\nversion = \"1\"",
        ),
        (
            "store/Cargo.toml",
            "[package]\nname = \"tandem-store\"\n\n[[bin]]\nname = \"other\"\ntest = false",
        ),
        (
            "app/src/shell/mod.rs",
            "let a = rgb(0xFF0000);\nlet b = to_rgb(1);\n// rgb(1)\nwork.log_err();\nwork.detach_and_log_err(cx);",
        ),
        ("app/src/theme/tokens.rs", "rgb(color.0)"),
    ]));
    let places: Vec<_> = found
        .iter()
        .map(|line| line.split('`').nth(1).unwrap())
        .collect();
    assert_eq!(
        places,
        [
            "crates/app/src/shell/mod.rs:1",
            "crates/app/src/shell/mod.rs:4",
            "crates/app/src/shell/mod.rs:5",
            "crates/core/Cargo.toml:2",
            "crates/core/Cargo.toml:6",
            "crates/core/Cargo.toml:9",
            "crates/store/Cargo.toml:6",
        ],
        "{found:#?}"
    );
}
