//! A value can have a megabyte, and whoever writes it can choose every sign.

use std::time::{Duration, Instant};
use std::{fs, thread};

use crate::open;
use crate::planted::base64;

/// Each is repeated until the value is long enough.
const PATTERNS: &[&str] = &[
    "a",
    " ",
    "1",
    "4",
    "4111 ",
    "4111-",
    "4111111111111111",
    "4111 1111 1111 111",
    "1.",
    "12345678901234567890 ",
    "4a",
    "{",
    "[",
    "}",
    "[[]",
    "{\"a\":",
    "{\"a\":[",
    "[1,",
    "{\"a\":1}",
    "{\"a\"",
    "{\"email\":",
    "\"",
    "\"\"",
    "\"a\":",
    "\\\"",
    "\\\\",
    "\\",
    "[\"[",
    "{\"a\":\"{\\\"a\\\":",
    "['",
    "{'a':1,",
    "{\"\\",
    "@",
    "a@",
    "a@b",
    "a@b.",
    "a@b.cc",
    "a.b@",
    "a@b.cc ",
    "%40",
    "%",
    "%25",
    "%2525",
    "%2",
    "\\u",
    "\\u0040",
    "\\x",
    "\\x4",
    "\\n",
    "://",
    "a://b",
    "a://b:",
    "a://b:c@",
    "://b:c ",
    "://:",
    "://a:b'",
    "=",
    "a=",
    "token=",
    "token='",
    "token=' ",
    "token: \"",
    "\"token\"=",
    "token=a ",
    "token=a&",
    "a_token_",
    "token",
    ":",
    "a:",
    "token:",
    ": ",
    "=>",
    "a=b&",
    "eyJ",
    "eyJ.",
    "eyJa",
    "eyJhbGciOiJIUzI1NiJ9.",
    "eyJhbGci",
    "a.",
    "..",
    "sk-",
    "SG.",
    "ghp_",
    "AKIA",
    "ghp_aaaaaaaa.",
    "-----BEGIN ",
    "-----BEGIN PRIVATE KEY-----",
    "-----END ",
    "-----",
    "-",
    "bearer ",
    "bearer a",
    "bearer aaaaaaaaaaaaaaaaaaaa",
    "basic ",
    "basic YTpi",
    "basic aaaaaaaaaaaaaaaaaaaaaaaa",
    "b",
    "YWFh",
    "YWJj",
    "aGVsbG8gd29ybGQg",
    "aGVsbG8gd29ybGQg\n",
    "aGVsbG8gd29ybGQg\naGVs\n",
    "a\n",
    "/*",
    "/* */",
    "token/* */:",
    "/* /* ",
    "/* /* */ ",
    "/*/",
    "*/",
    "%2F\\/*token%3D\\u003d*/",
    "token=(",
    "token=()",
    "token=f(",
    "token=f('",
    "token=f('a'",
    "token=f('a',",
    "token=f('a')",
    "token=f(\"token=f(\",",
    "token=f((((((((('a')",
    "token=[]",
    "token={}}",
    "token={a}}",
    "phone=(1) ",
    "phone=1 ",
    "phone=( ",
    "[\"token\"] = ",
    "[\"token\"] ",
    "token=[a] ",
    "token=<a",
    "token=token",
    "token=no\"",
    "token='\\'",
    "token='\\''",
    "token=''",
    "token=`\"'",
    "token=$a$",
    "token=$$",
    "token=$$ ",
    "token=[",
    "token=<",
    "token: {",
    "token   ",
    "{\"access_key_",
    "{\"emailaddressnumber\":1,",
    "password '",
    "password '' ",
    "password e'",
    "password $$ ",
    "password $a$ ",
    "password $a",
    "password ",
    "cookie: a=",
    "cookie:",
    "x-api-key: ",
    "authorization: digest ",
    "'authorization': '",
    "'authorization': a1 ",
    "\"cookie: \\\"",
    "cookie: [",
    "'cookie':''",
    "'cookie':\\'\\'",
    "{\"cookie\":[\"a=\"],",
    "$1$",
    "$1$SCRAM-SHA-256$",
    "$",
    "$2b$",
    "$argon2",
    "SCRAM-SHA-256$",
    "ZXlKaGJHY2lPaUpJ",
    "deadbeef",
    "é",
    "ế",
    "\u{301}",
    "\u{200b}",
    "𝐚",
    "ﷺ",
    "🐘",
    "用户@例子.公司",
    "a\u{301}@",
    "\n",
    "\t",
    "\0",
];

fn long(pattern: &str, bytes: usize) -> String {
    pattern.repeat(bytes / pattern.len() + 1)
}

fn took(value: &str) -> Duration {
    worked(|| {
        std::hint::black_box(open(value));
    })
}

/// What this thread has computed for it, without what the machine did for others: on a busy one a long text is interrupted
/// more often than a short one. Only Linux counts that, and elsewhere it is the time on the clock.
fn worked(work: impl FnOnce()) -> Duration {
    let counted = || {
        // The number is brought up to date when a thread gives its core away.
        thread::yield_now();
        let counted = fs::read_to_string("/proc/thread-self/schedstat").ok()?;
        let worked = counted.split(' ').next()?.parse().ok()?;
        Some(Duration::from_nanos(worked))
    };
    let (clock, before) = (Instant::now(), counted());
    work();
    match (before, counted()) {
        (Some(before), Some(after)) => after - before,
        _ => clock.elapsed(),
    }
}

/// A value of sixteen times the length takes about sixteen times as long. If some sign made us go over the others again, it
/// would be 256 times.
#[test]
fn time_grows_with_the_length_and_not_faster() {
    const SHORT: usize = if cfg!(debug_assertions) {
        2_000
    } else {
        32_000
    };
    let ways: [fn(String) -> String; 3] = [
        |value| value,
        |value| format!("{{\"a\":{}}}", serde_json::Value::from(value)),
        |value| {
            let digits = value.bytes().map(|byte| format!("{byte:02x}"));
            format!("\\x{}", digits.collect::<String>())
        },
    ];
    for pattern in PATTERNS {
        for (at, way) in ways.iter().enumerate() {
            let (short, long) = (way(long(pattern, SHORT)), way(long(pattern, 16 * SHORT)));
            // The best of each counts, and it is tried again if that looks bad, because this machine has other work too.
            let mut best = (Duration::MAX, Duration::MAX);
            let is_linear = (0..50).any(|_| {
                best = (best.0.min(took(&short)), best.1.min(took(&long)));
                best.1 < 64 * best.0.max(Duration::from_micros(20))
            });
            assert!(is_linear, "{pattern:?} in way {at}");
        }
    }
}

/// Each way to read such a text finds another text in it, and so on. With three ways and seven levels that would be 2,187
/// texts.
#[test]
fn nobody_can_make_the_ways_to_read_multiply() {
    let mut value = "nothing to see here at all, and no end of it".repeat(4);
    for _ in 0..7 {
        let half = base64(value.as_bytes());
        // Ends at a whole number of signs, so that what follows begins another text and also goes on with this one.
        let half = half.trim_end_matches('=');
        let half = &half[..half.len() / 4 * 4];
        value = format!("{half}/*x*/%41%41%41%41\\n{half}");
    }
    let plain = "nothing to see here at all, and no end of it".repeat(value.len() / 44);
    // What nobody has read by then does not leave. The second half comes last.
    assert!(!open(&value).contains(&value[value.len() - 100..]));
    // Measured by what a text takes that is read once. Tried again if that looks bad, because this machine has other work too.
    let is_bounded = (0..5).any(|_| took(&value) < took(&plain) * 130);
    assert!(is_bounded);
}

/// Says how long a megabyte takes, for `knowledge/TASKS.md`.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "only a release build says anything about speed: cargo test --release -p tandem-policy megabyte -- --nocapture"
)]
fn a_megabyte_takes_no_time_that_anybody_notices() {
    let line = r#"{"at":"2027-01-01T10:20:30Z","level":"info","note":"order 20270101 was paid","n":[1,2,3]}"#;
    let text = "2027-01-01 10:20:30 INFO order 20270101 was paid in 12 ms by worker-7\n";
    let pictures = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJ";
    let mut worst = (Duration::ZERO, "");
    for pattern in PATTERNS.iter().chain(&[line, text, pictures]) {
        let value = long(pattern, 1_000_000);
        // The best of three, because this machine has other work too.
        let time = (0..3).map(|_| took(&value)).min().unwrap();
        if [line, text, pictures].contains(pattern) {
            println!("{time:?} for {pattern}");
        }
        worst = worst.max((time, pattern));
    }
    println!("{worst:?} at worst");
    assert!(worst.0 < Duration::from_secs(2), "{worst:?}");
}
