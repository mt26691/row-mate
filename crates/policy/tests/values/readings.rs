//! Texts that nobody would write, put together by chance. They hold names and values, and everything that can make a reader
//! believe that something begins or ends here.

use proptest::prelude::*;
use proptest::sample::select;

use crate::open;

const NAMES: &[&str] = &[
    "password",
    "token",
    "mobile",
    "secret",
    "email",
    "--password",
    "data-token",
    "params[count][token]",
    "config[\"password\"]",
    "config['token']",
    "phone",
    "Cookie",
    "Authorization",
    "X-Api-Key",
    "max_tokens",
    "phone_type",
    "msg",
    "id",
];
const BETWEEN: &[&str] = &[
    "=",
    "=",
    "=",
    " = ",
    ": ",
    ":",
    "=>",
    "%3D",
    "\\u003d",
    "/**/=",
    "\":\"",
    "\\\": \\\"",
    "': '",
];
const BEGINS: &[&str] = &[
    "",
    "",
    "",
    "\"",
    "'",
    "\\\"",
    "E'",
    "`",
    "[",
    "(",
    "{",
    "<",
    "$$",
    "no\"",
    "%22",
    "[\"",
    "Token ",
    "Some(\"",
    "a::f(\\\"",
    "[]s{'",
    "f(g('b',",
];
const ENDS: &[&str] = &[
    "", "", "", "\"", "'", "\\\"", "`", "]", ")", "}", ">", "$$", "''", "\\'", "%22", "\"]", "\")",
    "\\\")", "'}", "}}",
];
const NOISE: &[&str] = &[
    "",
    " ",
    "\n",
    ", ",
    ";",
    "&",
    "?",
    "/*",
    "*/",
    "\"",
    "'",
    "{",
    "}",
    "[",
    "]",
    "\\n",
    "%20",
    "|",
    " PASSWORD ",
    "://",
    "@",
    "{\"a\":\"",
    "\"}",
    "$",
    "Accept: */*",
];

/// What people write, in two words or in one. The number tells each value from the others.
const VALUES: &[fn(usize) -> String] = &[
    |number| format!("w{number}z"),
    |number| format!("w{number}z"),
    |number| format!("w{number}z v{number}y"),
    |number| format!("w{number}z@example.com"),
    |number| format!("w{number}z%40example.com"),
    |number| format!("a:w{number}z@h"),
    |_| "no".to_owned(),
];

/// A name with its value, and what stands behind them.
type Part = (String, String);

fn parts() -> impl Strategy<Value = Vec<Part>> {
    let begins = (select(NAMES), select(BETWEEN), select(BEGINS));
    let behind = prop::collection::vec(select(NOISE), 0..3);
    let part = (begins, select(VALUES), select(ENDS), behind);
    prop::collection::vec(part, 1..6).prop_map(|parts| {
        let parts = parts.into_iter().enumerate();
        let parts = parts.map(|(number, ((name, between, begin), value, end, behind))| {
            let value = value(number);
            let named = format!("{name}{between}{begin}{value}{end}");
            (named, behind.concat())
        });
        parts.collect()
    })
}

fn joined(parts: &[Part], between: &str) -> String {
    let parts: Vec<String> = parts
        .iter()
        .map(|(named, behind)| format!("{named}{behind}"))
        .collect();
    parts.join(between)
}

/// As it is, as a text in JSON, as such a text whose end is missing, and as a comment.
fn wrapped() -> impl Strategy<Value = fn(String) -> String> {
    let ways: [fn(String) -> String; 5] = [
        |text| text,
        |text| text,
        |text| serde_json::json!({ "a": text, "b": 2 }).to_string(),
        |text| format!("{{\"a\":{}", serde_json::Value::from(text)),
        |text| format!("/*{text}*/"),
    ];
    select(ways.to_vec())
}

/// The values that are in there, without what stands around them.
fn values(text: &str) -> Vec<&str> {
    let words = text.split(|sign: char| !sign.is_ascii_alphanumeric());
    let is_value = |word: &&str| {
        let number = word
            .strip_prefix('w')
            .and_then(|word| word.strip_suffix('z'));
        number.is_some_and(|number| number.parse::<usize>().is_ok())
    };
    words.filter(is_value).collect()
}

/// The ways to read a text that are plain enough to be right. Each can be wrong about what was meant.
const READINGS: &[fn(&str) -> String] = &[
    |text| {
        text.replace("%22", "\"")
            .replace("%3D", "=")
            .replace("%20", " ")
    },
    |text| {
        text.replace("\\u003d", "=")
            .replace("\\n", "\n")
            .replace('\\', "")
    },
    |text| {
        let mut read = String::new();
        let mut rest = text;
        while let Some((before, behind)) = rest.split_once("/*") {
            let Some((_, behind)) = behind.split_once("*/") else {
                break;
            };
            read.push_str(before);
            rest = behind;
        }
        read + rest
    },
];

/// Everything that directly follows `password=` and its like.
fn behind_a_name(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices('=') {
        let is_in_name = |sign: char| sign.is_ascii_alphanumeric() || sign == '-' || sign == '_';
        let name = text[..at].rsplit(|sign| !is_in_name(sign)).next().unwrap();
        if !["password", "token", "mobile", "secret", "email"].contains(&name) {
            continue;
        }
        let value = text[at + 1..].trim_start_matches(['"', '\'', '`', '[', '(', '{', '<', '$']);
        let value = value
            .split(|sign: char| !sign.is_ascii_alphanumeric())
            .next();
        found.extend(value.into_iter().flat_map(values));
    }
    found
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// Whatever somebody reads behind a name is masked, if they read it as it is or in one of the usual ways.
    #[test]
    fn all_that_one_reading_finds_is_masked(parts in parts(), wrapped in wrapped()) {
        let text = wrapped(joined(&parts, ""));
        let left = open(&text);
        let mut readings = vec![text.clone()];
        for read in READINGS {
            for at in 0..readings.len() {
                readings.push(read(&readings[at]));
            }
        }
        for reading in readings {
            for value in behind_a_name(&reading) {
                prop_assert!(!left.contains(value), "{value} behind a name in {reading:?}\n{text:?}\n{left:?}");
            }
        }
    }

    /// What is masked in a part of a text is masked in the whole. Nothing that stands before it or behind it can open it.
    #[test]
    fn what_is_masked_in_a_part_is_masked_in_the_whole(parts in parts(), wrapped in wrapped()) {
        let text = wrapped(joined(&parts, " "));
        let left = open(&text);
        for (named, _) in &parts {
            let alone = open(named);
            for value in values(named).into_iter().filter(|value| !alone.contains(value)) {
                prop_assert!(!left.contains(value), "{value} in {named:?}\n{text:?}\n{left:?}");
            }
        }
    }
}
