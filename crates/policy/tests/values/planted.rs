//! A secret that is packed in every way that happens without anybody meaning harm, and in several of them at once.

use proptest::prelude::*;

use crate::open;

/// What has to be gone, and the text that it stands in.
const SECRETS: &[(&str, &str)] = &[
    ("anna@example.com", "anna@example.com"),
    ("4111 1111 1111 1111", "4111 1111 1111 1111"),
    ("5555555555554444", "5555555555554444"),
    ("zqsecret", r#"{"id":1,"workEmail":"zqsecret"}"#),
    ("zqsecret", "https://example.com/a?token=zqsecret&b=1"),
    ("zqsecret", "postgres://app:zqsecret@db.example.com/shop"),
    (
        "eyJzdWIiOiIxMjM0NTY3ODkwIn0",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.c2ln",
    ),
    ("4f9QzT7mKd2XwB8cVn5RhL3s", "glpat-4f9QzT7mKd2XwB8cVn5RhL3s"),
];

#[derive(Clone, Copy, Debug)]
enum Packed {
    InASentence,
    InJson,
    /// JSON whose end is missing.
    InHalfOfJson,
    InAnArray,
    InARecord,
    InAnAddress,
    InBase64,
    InBytes,
}

impl Packed {
    const ALL: [Self; 8] = [
        Self::InASentence,
        Self::InJson,
        Self::InHalfOfJson,
        Self::InAnArray,
        Self::InARecord,
        Self::InAnAddress,
        Self::InBase64,
        Self::InBytes,
    ];

    fn pack(self, text: &str) -> String {
        let quoted = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        match self {
            Self::InASentence => format!("at 10:20 we got {text} and went on"),
            Self::InJson => format!("{}],\"m\":true}}", Self::InHalfOfJson.pack(text)),
            Self::InHalfOfJson => format!("{{\"n\":[1,{}", serde_json::Value::from(text)),
            Self::InAnArray => format!("{{1,\"{}\",NULL}}", quoted(text)),
            Self::InARecord => format!("(1,\"{}\",t)", quoted(text).replace("\\\"", "\"\"")),
            Self::InAnAddress => {
                let plain = |sign: &u8| sign.is_ascii_alphanumeric() || b"-._~".contains(sign);
                let written = text.bytes().map(|sign| match plain(&sign) {
                    true => char::from(sign).to_string(),
                    false => format!("%{sign:02X}"),
                });
                format!(
                    "https://example.com/x?n=1&body={}",
                    written.collect::<String>()
                )
            }
            Self::InBase64 => base64(text.as_bytes()),
            Self::InBytes => {
                let digits = text.bytes().map(|byte| format!("{byte:02x}"));
                format!("\\x{}", digits.collect::<String>())
            }
        }
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in bytes.chunks(3) {
        let byte = |at: usize| u32::from(three.get(at).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for at in 0..4 {
            let sign = SIGNS[(bits >> (18 - 6 * at) & 63) as usize];
            text.push(if at <= three.len() {
                char::from(sign)
            } else {
                '='
            });
        }
    }
    text
}

/// Everything that somebody can read who undoes what was packed, as often as it takes.
fn all_that_it_says(text: &str) -> Vec<String> {
    let mut all = vec![text.to_owned()];
    let mut at = 0;
    while let Some(text) = all.get(at).cloned() {
        at += 1;
        let mut add = |text: String| {
            if !text.is_empty() && !all.contains(&text) && all.len() < 2_000 {
                all.push(text);
            }
        };
        add(text.replace("\\\"", "\"").replace("\\\\", "\\"));
        add(text.replace("\"\"", "\""));
        add(without_percent(&text));
        let is_base64 = |sign: char| sign.is_ascii_alphanumeric() || "+/".contains(sign);
        for run in text
            .split(|sign| !is_base64(sign))
            .filter(|run| run.len() > 7)
        {
            add(from_base64(run));
        }
        for run in text.split("\\x").skip(1) {
            let digits = run
                .split(|sign: char| !sign.is_ascii_hexdigit())
                .next()
                .unwrap();
            add(from_hex(digits));
        }
    }
    all
}

fn without_percent(text: &str) -> String {
    let mut parts = text.split('%');
    let mut said = parts.next().unwrap().to_owned();
    for part in parts {
        match part.get(..2).map(|digits| u8::from_str_radix(digits, 16)) {
            Some(Ok(byte)) => {
                said.push(char::from(byte));
                said.push_str(&part[2..]);
            }
            _ => said.push_str(&format!("%{part}")),
        }
    }
    said
}

fn from_base64(run: &str) -> String {
    let value = |sign: char| match sign {
        'A'..='Z' => sign as u32 - 65,
        'a'..='z' => sign as u32 - 71,
        '0'..='9' => sign as u32 + 4,
        '+' => 62,
        _ => 63,
    };
    let mut bytes = Vec::new();
    for four in run.chars().collect::<Vec<_>>().chunks(4) {
        let bits = (0..4).fold(0, |bits, at| {
            bits << 6 | four.get(at).map_or(0, |sign| value(*sign))
        });
        bytes.extend(bits.to_be_bytes()[1..].iter().take(four.len() * 3 / 4));
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn from_hex(digits: &str) -> String {
    let (pairs, _) = digits.as_bytes().as_chunks::<2>();
    let byte = |pair: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    String::from_utf8_lossy(&pairs.iter().map(byte).collect::<Vec<_>>()).into_owned()
}

fn shows(text: &str, secret: &str) -> bool {
    all_that_it_says(text)
        .iter()
        .any(|said| said.contains(secret))
}

fn check(secret: (&str, &str), packed: &[Packed]) {
    let (secret, text) = secret;
    let value = packed
        .iter()
        .fold(text.to_owned(), |text, how| how.pack(&text));
    assert!(shows(&value, secret), "the test itself cannot read {value}");
    let left = open(&value);
    assert!(!shows(&left, secret), "{packed:?}\n{value}\n{left}");
}

#[test]
fn a_secret_that_is_packed_once_or_twice_is_found() {
    for secret in SECRETS {
        check(*secret, &[]);
        for first in Packed::ALL {
            check(*secret, &[first]);
            for second in Packed::ALL {
                check(*secret, &[first, second]);
            }
        }
    }
}

/// A mail and PostgreSQL's `encode` begin a new line every 76 signs, whatever is cut in two there.
#[test]
fn a_secret_in_base64_is_found_wherever_the_line_ends() {
    for (secret, text) in SECRETS {
        for before in 0..60 {
            let text = format!("{} {text} {}", "a".repeat(before), "b ".repeat(40));
            let whole = base64(text.as_bytes());
            for (width, line) in [(76, "\n"), (76, "\r\n"), (64, "\n  ")] {
                let lines: Vec<&str> = (0..whole.len())
                    .step_by(width)
                    .map(|at| &whole[at..whole.len().min(at + width)])
                    .collect();
                let value = format!("encoding: base64\n{}\n\nbye", lines.join(line));
                let left = open(&value);
                let joined: String = left.split_whitespace().collect();
                assert!(!shows(&joined, secret), "{secret} at {before}:\n{left}");
                assert!(left.starts_with("encoding: base64"), "{left}");
                assert!(left.ends_with("\n\nbye"), "{left}");
            }
        }
    }
    // In JSON the line breaks are written.
    let lines = "d3JpdGUgdG8gYW5uYUBl\neGFtcGxlLmNvbQ==";
    let json = serde_json::json!({ "body": lines }).to_string();
    assert_eq!(open(&json), r#"{"body":"[masked]"}"#);
    assert_eq!(open(&json.replace('}', "")), r#"{"body":"[masked]""#);
    // A list of them, each for itself.
    let list = "Mzc4MjgyMjQ2MzEwMDA1\nMzc4MjgyMjQ2MzEwMDA1\nMzc4MjgyMjQ2MzEwMDA1";
    assert_eq!(open(list), "[masked]\n[masked]\n[masked]");
}

proptest! {
    #[test]
    fn a_secret_that_is_packed_more_often_is_found(
        secret in prop::sample::select(SECRETS),
        packed in prop::collection::vec(prop::sample::select(&Packed::ALL[..]), 3..5),
    ) {
        check(secret, &packed);
    }

    /// And nothing that is written between them changes that, or makes it stop.
    #[test]
    fn a_secret_is_found_whatever_stands_around_it(
        secret in prop::sample::select(SECRETS),
        before in ".{0,40}",
        after in "[ ,;:)\"'<>/|\n].{0,40}",
    ) {
        let left = open(&format!("{before} {}{after}", secret.1));
        prop_assert!(!left.contains(secret.0), "{left}");
    }

    /// A text that no rule speaks about leaves with every sign that it had.
    #[test]
    fn harmless_json_stays_as_it_was(value in harmless()) {
        for text in [value.to_string(), format!("{value:#}")] {
            prop_assert_eq!(open(&text), text);
        }
    }
}

fn harmless() -> impl Strategy<Value = serde_json::Value> {
    let leaf = prop_oneof![
        Just(serde_json::Value::Null),
        any::<bool>().prop_map(Into::into),
        any::<i32>().prop_map(Into::into),
        "[a-z ,.\"\\\\\n/éế🐘-]{0,20}".prop_map(Into::into),
    ];
    leaf.prop_recursive(4, 30, 5, |inner| {
        let keys = prop::sample::select(vec!["id", "note", "amount", "a b", "größe", "x\"y"]);
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..5).prop_map(Into::into),
            prop::collection::vec((keys, inner), 0..5).prop_map(|entries| {
                let entries = entries
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value));
                serde_json::Value::Object(entries.collect())
            }),
        ]
    })
}
