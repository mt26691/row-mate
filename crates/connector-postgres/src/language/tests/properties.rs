//! What holds for every text, however broken, and how long it takes.

use std::time::{Duration, Instant};

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use tandem_connector_api::{Language, StatementClass};

use super::{split, statements};
use crate::language::{PostgresLanguage, parser};

fn piece() -> impl Strategy<Value = String> {
    let sql = select(vec![
        ";",
        ";",
        "'",
        "E'",
        "\"",
        "$$",
        "$a$",
        "$1",
        "--",
        "/*",
        "*/",
        "/*+",
        "\\",
        "\\;",
        "\\gx",
        "\\.",
        "\n",
        "\n",
        "\n\n",
        " ",
        "\t",
        "(",
        ")",
        ".",
        "1",
        "1e",
        "SELECT 1",
        "SELECT",
        "DELETE FROM t",
        "WHERE",
        "BEGIN",
        "ATOMIC",
        "END",
        "CASE",
        "CREATE",
        "OR",
        "REPLACE",
        "FUNCTION",
        "RULE",
        "AS",
        "COPY t FROM stdin;\n",
        "\n\\.\n",
        "kho\u{e1}ch",
        "kho\u{61}\u{301}ch",
        "🧾👩\u{200d}💻",
        "\u{feff}",
        "\u{a0}",
        "\0",
    ]);
    prop_oneof![9 => sql.prop_map(str::to_owned), 1 => any::<char>().prop_map(String::from)]
}

fn text() -> impl Strategy<Value = String> {
    vec(piece(), 0..40).prop_map(|pieces| pieces.concat())
}

/// A query that PostgreSQL accepts, with everything in it that could hide a semicolon.
fn query() -> impl Strategy<Value = String> {
    let value = select(vec![
        "1",
        "a",
        "'x;'",
        "'it''s;'",
        "E'\\';'",
        "E'a'\n'\\';'",
        "E'a' -- ';\n  '\\';'",
        "'a'\n';\\'",
        "$$;'$$",
        "$é$;$$;$é$",
        "\"a;b\"",
        "U&'\\0061;'",
        "B'1'",
        "(SELECT ';')",
        "1 /* ; /* ' */ ; */",
        "1 -- ;'\n",
        "'khách ờ;'",
        "$1",
        "a$x$",
        "CASE WHEN a THEN ';' END",
        "1.5",
        "a -- x\r",
        "- -1",
    ]);
    vec(value, 1..5).prop_map(|values| format!("SELECT {}", values.join(", ")))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn spans_are_sound(text in text()) {
        let found = split(&text);
        let mut before = 0;
        let mut reached = None;
        for statement in &found {
            let (range, reach) = (statement.range, statement.reach);
            // Panics if one of them cuts a character in two.
            let (skipped, statement) = (&text[before..range.start()], &text[range.start()..range.end()]);
            prop_assert_eq!(statement, statement.trim_ascii_start());
            // A quote that nothing closes takes the space at the end with it.
            prop_assert!(statement == statement.trim_ascii_end() || range.end() == text.len());
            prop_assert!(!statement.is_empty());
            prop_assert!(reach.start() <= range.start() && range.end() <= reach.end());
            prop_assert!(!text[reach.start()..reach.end()].is_empty());
            prop_assert!(reached <= Some(reach.start()), "the one above is {reached:?}, this is {reach:?}");
            // What runs nowhere could not run.
            prop_assert!(!skipped.contains("SELECT") || skipped.contains(['-', '/', '\\']), "lost: {skipped:?}");
            before = range.end();
            reached = Some(reach.end());
        }
        prop_assert!(reached <= Some(text.len()));
    }

    #[test]
    fn line_ends_of_windows_change_nothing(text in text().prop_filter("none yet", |text| !text.contains('\r'))) {
        let windows = text.replace('\n', "\r\n");
        let expected: Vec<_> = statements(&text).iter().map(|one| one.replace('\n', "\r\n")).collect();
        prop_assert_eq!(statements(&windows), expected);
    }

    /// Each statement alone is the same statement. So a run does what the bracket shows.
    #[test]
    fn a_statement_splits_no_further(text in text()) {
        // The mark of a file means something else at the start of a text than inside.
        for statement in statements(&text).into_iter().filter(|one| !one.starts_with('\u{feff}')) {
            prop_assert_eq!(statements(statement), [statement]);
        }
    }

    #[test]
    fn borders_are_those_of_the_parser(
        queries in vec((query(), select(vec![";", ";;", " ;\n", "; -- ';\n", ";/* ; */", "\n;\r\n"])), 1..6),
    ) {
        let text: String = queries.iter().map(|(query, end)| format!("{query}{end}")).collect();
        let tree = parser::parse(&text);
        prop_assert!(tree.is_some(), "does not parse: {text}");
        let theirs: Vec<_> = tree.unwrap().stmts.iter().map(|one| {
            let start = one.stmt_location as usize;
            let end = if one.stmt_len == 0 { text.len() } else { start + one.stmt_len as usize };
            text[start..end].to_owned()
        }).collect();
        let ours = statements(&text);
        prop_assert_eq!(ours.len(), theirs.len());
        for (ours, theirs) in ours.iter().zip(theirs) {
            let (_, behind) = theirs.split_once(ours).expect("ours is part of theirs");
            prop_assert!(statements(behind).is_empty(), "left out: {behind:?}");
        }
    }

    #[test]
    fn several_statements_or_broken_ones_never_pass_for_a_read(text in text()) {
        if PostgresLanguage.quick_look(&text).class == StatementClass::Read {
            let found = statements(&text);
            prop_assert_eq!(found.len(), 1);
            prop_assert!(found[0].contains("SELECT"), "{found:?}");
        }
    }
}

/// The best of five, so that other work on the machine does not count.
fn time_to_split(text: &str) -> Duration {
    (0..5)
        .map(|_| {
            let started = Instant::now();
            split(text);
            started.elapsed()
        })
        .min()
        .unwrap()
}

/// The editor asks after every change. In a release build the whole answer has to stay far below 100 ms.
#[test]
fn fifty_thousand_lines_are_fast() {
    let block = "\
-- Đơn hàng của khách: it's a note; nothing runs
SELECT o.id, o.total, 'a;b' AS note, $$c;d$$ -- why
FROM app.orders o
JOIN app.customers c ON c.id = o.customer_id
WHERE o.created_at > now() - interval '7 days'
  AND (o.status = 'paid' OR o.status IN ('a', 'b')); /* done; */

UPDATE app.orders SET total = total * 1.1 WHERE id = 1;

";
    let text = block.repeat(50_000 / 9 + 1);
    assert!(text.lines().count() >= 50_000);
    assert_eq!(split(&text).len(), 2 * (50_000 / 9 + 1));
    let time = time_to_split(&text);
    println!(
        "{} lines, {} kB: {time:?}",
        text.lines().count(),
        text.len() / 1000
    );
    let limit = if cfg!(debug_assertions) { 1000 } else { 50 };
    assert!(time < Duration::from_millis(limit), "{time:?}");
}

/// Anything that reads the rest of the text again for each statement takes minutes here.
#[test]
fn no_text_takes_more_than_its_length() {
    let many = |piece: &str| piece.repeat(1_000_000 / piece.len());
    for text in [
        many("SELECT 1;"),
        many("SELECT 1; "),
        many("SELECT 1;\n"),
        many("; "),
        many("COPY t FROM stdin;\n"),
        many("COPY t FROM stdin;\n\\.x\n"),
        many("COPY t FROM stdin;\n\\.\n"),
        many("/* a */"),
        many("-- a\n"),
        many("/*+ a */"),
        many("SELECT 1; /* a */"),
        many("SELECT 1 /* a */"),
        many("/*"),
        many("/* "),
        many("*/"),
        many("E'a' "),
        many("E'a'\n"),
        many("E'a'\n'"),
        many("'"),
        many("$a"),
        many("$a "),
        many("$a$b"),
        many("$$"),
        many("("),
        many("(SELECT "),
        many("\\"),
        many("\\g "),
        many("\\d\n"),
        many("a\\d "),
        many("SELECT 1 \\g\n"),
        many("CREATE FUNCTION f() BEGIN ATOMIC "),
        many("CASE "),
        many("ờ"),
        many(" "),
        many("\n"),
        format!("SELECT 1;{}SELECT 2", many("\n")),
        format!("SELECT 1;{}SELECT 2", many("-- a\n")),
    ] {
        let time = time_to_split(&text);
        let start: String = text.chars().take(30).collect();
        assert!(time < Duration::from_secs(1), "{start:?} takes {time:?}");
    }
}
