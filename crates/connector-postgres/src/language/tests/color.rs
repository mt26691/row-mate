//! What has which color.

use std::collections::BTreeSet;
use std::time::Duration;

use pg_query::protobuf::{KeywordKind, ScanToken, Token};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use tandem_connector_api::{Language, LineState, Syntax};
use tandem_testkit::Watch;

use crate::language::PostgresLanguage;
use crate::language::scan::{Open, Scanner};

type Found = Vec<(usize, usize, Syntax)>;

/// As an editor reads it, one line after the other. What goes over a line break is one piece again.
fn colors(text: &str) -> Found {
    let mut state = LineState::default();
    let (mut all, mut found, mut at): (Found, _, _) = (Vec::new(), Vec::new(), 0);
    for line in text.split_inclusive('\n') {
        state = PostgresLanguage.color(line, &state, &mut found);
        for (range, syntax) in found.drain(..) {
            let (start, end) = (at + range.start(), at + range.end());
            assert!(text.get(start..end).is_some_and(|piece| !piece.is_empty()));
            match all.last_mut() {
                Some(last) if last.1 == start && start == at && last.2 == syntax => last.1 = end,
                last => {
                    assert!(last.is_none_or(|last| last.1 <= start), "{text:?}");
                    all.push((start, end, syntax));
                }
            }
        }
        at += line.len();
    }
    all
}

fn pieces(text: &str, wanted: Syntax) -> Vec<&str> {
    colors(text)
        .into_iter()
        .filter(|(.., syntax)| *syntax == wanted)
        .map(|(start, end, _)| &text[start..end])
        .collect()
}

fn keywords(text: &str) -> Vec<&str> {
    pieces(text, Syntax::Keyword)
}

fn strings(text: &str) -> Vec<&str> {
    pieces(text, Syntax::String)
}

fn comments(text: &str) -> Vec<&str> {
    pieces(text, Syntax::Comment)
}

/// Keywords are written large here, everything else small.
const EVERYDAY: [&str; 48] = [
    "SELECT name, type, status, value, date FROM data",
    "SELECT o.id, o.status, count(*) AS total, max(p.value) FROM orders o LEFT JOIN payments p ON p.order_id = o.id \
     WHERE o.created_at >= now() - INTERVAL '7 days' AND o.status NOT IN ('paid', 'void') \
     GROUP BY o.id, o.status HAVING count(*) > 1 ORDER BY total DESC NULLS LAST LIMIT 50 OFFSET 100",
    "SELECT DISTINCT ON (customer_id) customer_id, key, version FROM orders ORDER BY customer_id, created_at DESC",
    "SELECT language, role, owner, location, label, comment, action, mode, level, name text FROM settings",
    "SELECT CASE WHEN rank = 1 THEN 'first' ELSE 'other' END AS position, left(name, 1), right(name, 2) FROM teams",
    "SELECT * FROM orders WHERE note ILIKE '%gấp%' OR note IS NULL OR id = ANY ($1) OR total BETWEEN 10 AND 20",
    "SELECT row_number() OVER (PARTITION BY province ORDER BY total DESC NULLS LAST) AS rank FROM orders",
    "SELECT sum(total) OVER (ORDER BY day ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) FROM sales",
    "SELECT avg(total) OVER week, count(*) rows FROM sales WINDOW week AS (ORDER BY day RANGE BETWEEN 7 PRECEDING \
     AND 1 FOLLOWING)",
    "SELECT count(*) FILTER (WHERE status = 'paid') AS paid, percentile_cont(0.5) WITHIN GROUP (ORDER BY total) \
     FROM orders",
    "SELECT created_at AT TIME ZONE 'Asia/Ho_Chi_Minh' AS local, date_trunc('day', created_at) AS day FROM orders",
    "SELECT id FROM orders WHERE EXISTS (SELECT 1 FROM refunds r WHERE r.order_id = orders.id) FOR UPDATE OF orders \
     SKIP LOCKED",
    "SELECT id FROM orders UNION ALL SELECT id FROM archive EXCEPT SELECT id FROM drafts INTERSECT SELECT id FROM mine",
    "SELECT province, kind, sum(total) FROM sales GROUP BY GROUPING SETS ((province), (kind), ())",
    "SELECT province, kind, sum(total) FROM sales GROUP BY ROLLUP (province, kind)",
    "SELECT u.name, t.day, n FROM users u CROSS JOIN LATERAL unnest(u.days) WITH ORDINALITY AS t (day, n)",
    "SELECT tags[1], data ->> 'name', data -> 'value', ARRAY[1, 2] FROM events NATURAL JOIN sources",
    "SELECT coalesce(nick, name), nullif(total, 0), CAST(total AS bigint), total::numeric(10, 2) FROM users",
    "SELECT id FROM orders ORDER BY id OFFSET 10 ROWS FETCH FIRST 5 ROWS ONLY",
    "WITH RECURSIVE tree AS (SELECT id, parent, 1 AS level FROM parts WHERE parent IS NULL UNION ALL SELECT p.id, \
     p.parent, level + 1 FROM parts p JOIN tree ON tree.id = p.parent) SELECT * FROM tree",
    "WITH data AS MATERIALIZED (SELECT 1), gone AS (DELETE FROM drafts RETURNING *) INSERT INTO archive \
     SELECT * FROM gone",
    "INSERT INTO users (name, type, role) VALUES ('Lan', 'admin', DEFAULT), ('Huy', 'guest', NULL) RETURNING id",
    "INSERT INTO settings (key, value) VALUES ($1, $2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
    "INSERT INTO visits DEFAULT VALUES",
    "INSERT INTO tags (name) VALUES ('new') ON CONFLICT DO NOTHING",
    "UPDATE users SET role = 'admin', name = upper(name), local = TRUE WHERE id = 1",
    "UPDATE orders o SET status = 'void' FROM customers c WHERE c.id = o.customer_id AND c.status = 'gone'",
    "DELETE FROM orders USING customers WHERE customers.id = orders.customer_id",
    "MERGE INTO stock s USING sales n ON n.id = s.id WHEN MATCHED THEN UPDATE SET total = s.total - n.total \
     WHEN NOT MATCHED THEN INSERT (id, total) VALUES (n.id, 0)",
    "EXPLAIN (ANALYZE, BUFFERS) SELECT * FROM orders",
    "EXPLAIN (ANALYZE, FORMAT json) UPDATE orders SET status = 'paid'",
    "EXPLAIN ANALYZE VERBOSE DELETE FROM orders",
    "CREATE TABLE users (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL, type text DEFAULT \
     'guest', value numeric(10, 2) CHECK (value > 0), owner bigint REFERENCES owners (id) ON DELETE CASCADE, \
     created_at timestamptz DEFAULT now(), UNIQUE (name, type))",
    "CREATE TABLE IF NOT EXISTS events (id uuid, at timestamp) PARTITION BY RANGE (at)",
    "CREATE TEMP TABLE recent AS SELECT * FROM orders",
    "CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS users_name ON users USING btree (lower(name)) INCLUDE (type) \
     WHERE type = 'guest'",
    "CREATE OR REPLACE VIEW totals AS SELECT customer_id, sum(total) AS value FROM orders GROUP BY customer_id",
    "CREATE MATERIALIZED VIEW days AS SELECT 1 WITH NO DATA",
    "CREATE FUNCTION add(a int, b int) RETURNS int LANGUAGE sql IMMUTABLE STRICT AS $$ SELECT a + b $$",
    "CREATE TRIGGER touch BEFORE INSERT OR UPDATE OF status ON orders FOR EACH ROW EXECUTE FUNCTION touch()",
    "CREATE TYPE parcel_size AS ENUM ('small', 'large')",
    "ALTER TABLE users ADD COLUMN type text, DROP COLUMN IF EXISTS value, ALTER COLUMN name SET NOT NULL, \
     ALTER COLUMN id TYPE bigint",
    "ALTER TABLE users RENAME COLUMN name TO value",
    "DROP TABLE IF EXISTS users, data CASCADE",
    "TRUNCATE orders, refunds RESTART IDENTITY CASCADE",
    "GRANT SELECT, INSERT, UPDATE ON ALL TABLES IN SCHEMA public TO app",
    "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY; SAVEPOINT a; ROLLBACK TO SAVEPOINT a; COMMIT",
    "SET LOCAL statement_timeout = '5s'; SET ROLE app; SHOW search_path; VACUUM (FULL, ANALYZE) orders; \
     REFRESH MATERIALIZED VIEW CONCURRENTLY days",
];

/// The words outside of strings and comments.
fn words(text: &str) -> Vec<(usize, usize)> {
    let hidden = colors(text);
    let mut found = Vec::new();
    let mut start = None;
    for (at, letter) in text.char_indices().chain([(text.len(), ' ')]) {
        match (letter.is_alphanumeric() || letter == '_', start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                start = None;
                let inside = hidden.iter().any(|(begin, end, syntax)| {
                    *syntax != Syntax::Keyword && *begin <= from && from < *end
                });
                if !inside && !text[from..].starts_with(|first: char| first.is_ascii_digit()) {
                    found.push((from, at));
                }
            }
            _ => {}
        }
    }
    found
}

#[test]
fn everyday_statements_have_their_keywords_and_no_names_in_color() {
    let mut wrong = Vec::new();
    for text in EVERYDAY {
        let wanted: Vec<&str> = words(text)
            .into_iter()
            .map(|(start, end)| &text[start..end])
            .filter(|word| word.chars().all(|letter| letter.is_ascii_uppercase()))
            .collect();
        // Nobody has to write them large.
        let small = keywords(&text.to_lowercase()).len();
        if keywords(text) != wanted || small != wanted.len() {
            wrong.push(format!("{text}\n  {:?}\n  {wanted:?}", keywords(text)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What PostgreSQL makes of a text, without the places.
fn tree(text: &str) -> Option<String> {
    let parsed = pg_query::parse(text, pg_query::ParserOptions::DEFAULT).ok()?;
    let mut tree = format!("{:?}", parsed.protobuf);
    for place in ["location: ", "stmt_len: ", "list_start: ", "list_end: "] {
        let mut parts = tree.split(place);
        let first = parts.next().unwrap_or_default().to_owned();
        tree = parts.fold(first, |tree, part| {
            tree + part.trim_start_matches(|sign: char| sign == '-' || sign.is_ascii_digit())
        });
    }
    Some(tree)
}

/// A word is a name if it means the same in quotes.
#[test]
fn the_parser_agrees_about_everyday_statements() {
    // Options and privileges are only text to the grammar, and the color says more about them.
    let ours = ["ANALYZE", "BUFFERS", "FORMAT", "FULL", "RANGE"];
    let mut plain = BTreeSet::new();
    for text in EVERYDAY {
        let whole = tree(text).unwrap_or_else(|| panic!("no SQL: {text}"));
        for (start, end) in words(text) {
            let word = &text[start..end];
            let quoted = format!(
                "{}\"{}\"{}",
                &text[..start],
                word.to_lowercase(),
                &text[end..]
            );
            let is_name = tree(&quoted).is_some_and(|tree| tree == whole);
            let colored = word.chars().all(|letter| letter.is_ascii_uppercase());
            if is_name && colored {
                assert!(
                    ours.contains(&word) || text.starts_with("GRANT"),
                    "{word} is a name: {text}"
                );
            } else if !is_name && !colored {
                plain.insert(word);
            }
        }
    }
    // Types and functions with a grammar of their own.
    assert_eq!(
        plain.into_iter().collect::<Vec<_>>(),
        [
            "bigint",
            "coalesce",
            "int",
            "nullif",
            "numeric",
            "timestamp"
        ]
    );
}

#[test]
fn a_word_is_a_name_behind_a_dot_and_behind_as() {
    assert_eq!(
        keywords("SELECT t.order, t . select FROM t"),
        ["SELECT", "FROM"]
    );
    assert_eq!(
        keywords("SELECT a AS end, b AS left, c AS values FROM t"),
        ["SELECT", "AS", "AS", "AS", "FROM"]
    );
    assert_eq!(keywords("SELECT values.id FROM values"), ["SELECT", "FROM"]);
}

#[test]
fn a_keyword_is_one_over_lines_and_comments() {
    let text = "ALTER -- the one\nTABLE a\n  ADD -- new\n\n  /* x */ COLUMN b int,\n  DROP c";
    assert_eq!(keywords(text), ["ALTER", "TABLE", "ADD", "COLUMN", "DROP"]);
    let text =
        "SELECT sum(a) OVER (\n  PARTITION\n  BY b\n  ORDER BY c\n  ROWS\n  UNBOUNDED PRECEDING)";
    assert_eq!(
        keywords(text),
        [
            "SELECT",
            "OVER",
            "PARTITION",
            "BY",
            "ORDER",
            "BY",
            "ROWS",
            "UNBOUNDED",
            "PRECEDING"
        ]
    );
}

#[test]
fn comments_contain_each_other() {
    assert_eq!(
        comments("/* a /* b */ 'c' \n */ 1 -- /* d\n2 */"),
        ["/* a /* b */ 'c' \n */", "-- /* d"]
    );
    assert_eq!(
        comments("/* a\n/* b */\nSELECT 1"),
        ["/* a\n/* b */\nSELECT 1"]
    );
}

#[test]
fn strings_end_where_postgresql_ends_them() {
    assert_eq!(
        strings(r"SELECT E'\'', 'a\', E'\\'"),
        [r"E'\''", r"'a\'", r"E'\\'"]
    );
    assert_eq!(
        strings(r#"SELECT U&'\0061''b', x'1F', "it's""#),
        [r"U&'\0061''b'", "x'1F'"]
    );
    assert_eq!(
        strings("SELECT $a$ 'b' $$ c\n-- $b$ d\n$a$, $1, 'x'"),
        ["$a$ 'b' $$ c\n-- $b$ d\n$a$", "'x'"]
    );
    // The second part keeps the backslashes of the first.
    assert_eq!(strings("E'a' -- b\n\n'\\'' 1"), ["E'a'", "'\\''"]);
    assert_eq!(strings("'a'\n'\\' 1"), ["'a'", "'\\'"]);
}

#[test]
fn a_name_in_quotes_has_no_color() {
    assert_eq!(colors("\"Order Items\"\n\"select\nfrom 1 -- 'a'\""), []);
    assert_eq!(colors("U&\"d\\0061t 'a'\""), []);
}

#[test]
fn what_is_still_open_reaches_to_the_end() {
    assert_eq!(strings("SELECT 'a, b\nFROM c;\n"), ["'a, b\nFROM c;\n"]);
    assert_eq!(strings("SELECT $x$ a\nFROM c"), ["$x$ a\nFROM c"]);
    assert_eq!(comments("SELECT 1 /* a\n\nFROM c"), ["/* a\n\nFROM c"]);
    assert_eq!(keywords("SELECT \"a\nFROM c"), ["SELECT"]);
}

#[test]
fn numbers_and_parameters() {
    let text = "1 1.5 .5 1e5 1.5e-3 1_000 0x1F $1 a1 1..5 -7";
    assert_eq!(
        pieces(text, Syntax::Number),
        [
            "1", "1.5", ".5", "1e5", "1.5e-3", "1_000", "0x1F", "$1", "1", "5", "7"
        ]
    );
}

#[test]
fn the_mark_at_the_start_of_a_file_is_no_part_of_the_first_word() {
    assert_eq!(keywords("\u{feff}SELECT 1"), ["SELECT"]);
    assert!(keywords("1;\n\u{feff}SELECT 1").is_empty());
}

#[test]
fn no_text_is_in_the_state() {
    let state = PostgresLanguage.color("SELECT $secret$ a", &LineState::default(), &mut Vec::new());
    assert!(state.until.is_some());
    assert!(!format!("{state:?}").contains("secret"));
}

fn piece() -> impl Strategy<Value = &'static str> {
    select(vec![
        "'", "'", "''", "E'", "e'", "\\", "\\'", "\\\\", "U&'", "u&\"", "N'", "b'", "X'", "\"",
        "\"\"", "$$", "$$", "$a$", "$A$", "$ab$", "$a", "$", "$1", "--", "-", "/*", "/*", "*/",
        "*/", "/", "*", "\n", "\n", "\n", "\r\n", "\r", " ", " ", "\t", "\u{b}", "(", ")", ",",
        ".", "..", ";", ":", "::", "1", "0x1F", "1_000", "1.", "1e", "e+5", "_", "a", "x", "n",
        "E", "U&", "ế", "e\u{301}", "\u{a0}", "🧾", "select", "from", "values", "order", "by",
        "name",
    ])
}

/// Closes what the text leaves open, in the way the scanner read it.
fn closed(text: &str) -> String {
    let mut scanner = Scanner::new(text);
    scanner.by_ref().for_each(drop);
    let end = match scanner.open() {
        Open::Nothing | Open::Before(_) => String::new(),
        Open::Text(_) => "x'".into(),
        Open::Quoted => "x\"".into(),
        Open::Comment(depth) => " */".repeat(depth),
        Open::Dollar(tag) => format!("\n{tag}"),
    };
    format!("{text}{end}")
}

/// The same pieces as PostgreSQL's own scanner finds.
fn compare(text: &str, tokens: &[ScanToken]) {
    let mut ours = colors(text).into_iter().peekable();
    let mut tokens = tokens.iter().peekable();
    while let Some(token) = tokens.next() {
        let (start, mut end) = (token.start as usize, token.end as usize);
        let syntax = match token.token() {
            Token::SqlComment | Token::CComment => Syntax::Comment,
            Token::Iconst | Token::Fconst | Token::Param => Syntax::Number,
            Token::Sconst | Token::Usconst | Token::Bconst | Token::Xconst => Syntax::String,
            // `N'…'` is two tokens to it.
            Token::Nchar if end - start == 1 && text[end..].starts_with('\'') => {
                end = tokens.next().unwrap().end as usize;
                Syntax::String
            }
            _ => {
                if let Some(word) = ours.next_if(|piece| piece.0 == start) {
                    assert_eq!(word, (start, end, Syntax::Keyword), "{text:?}");
                    assert_ne!(token.keyword_kind(), KeywordKind::NoKeyword, "{text:?}");
                }
                continue;
            }
        };
        let (from, mut to, found) = ours.next().unwrap();
        assert_eq!((from, found), (start, syntax), "{text:?}");
        // To PostgreSQL, strings that go on in a later line are one, with the comments between them.
        while to < end && syntax == Syntax::String {
            let (from, next, found) = ours.next().unwrap();
            assert!(text[to..from].trim().is_empty(), "{text:?}");
            assert!(
                matches!(found, Syntax::String | Syntax::Comment),
                "{text:?}"
            );
            to = next;
        }
        assert_eq!(to, end, "{text:?}");
    }
    assert_eq!(ours.next(), None, "{text:?}");
}

#[test]
fn a_hundred_thousand_texts_are_read_as_postgresql_reads_them() {
    let texts = vec(piece(), 1..24).prop_map(|pieces| pieces.concat());
    let mut runner = TestRunner::default();
    let (mut compared, mut open, mut tried) = (0, 0, 0);
    while compared < 100_000 {
        let text = texts.new_tree(&mut runner).unwrap().current();
        let whole = closed(&text);
        tried += 1;
        // `pg_query` takes `$1a` for two tokens. Every server since 15 refuses it.
        let refused = pieces(&whole, Syntax::Number).into_iter().any(|number| {
            number
                .strip_prefix('$')
                .is_some_and(|rest| !rest.bytes().all(|byte| byte.is_ascii_digit()))
        });
        if refused {
            continue;
        }
        // It reports nothing for a text with an error, such as a wrong escape.
        let Ok(scanned) = pg_query::scan(&whole) else {
            continue;
        };
        compare(&whole, &scanned.tokens);
        // What is open is colored as if it ended at the end of the text.
        let found = colors(&text);
        let cut = colors(&whole)
            .into_iter()
            .filter(|piece| piece.0 < text.len());
        let cut: Found = cut
            .map(|(start, end, syntax)| (start, end.min(text.len()), syntax))
            .collect();
        if whole.len() > text.len() {
            open += 1;
            assert_eq!(found, cut, "{text:?}");
        }
        compared += 1;
    }
    eprintln!("{compared} of {tried} texts compared, {open} of them open at the end");
}

#[test]
fn fifty_thousand_lines_take_no_time_to_speak_of() {
    let text = EVERYDAY.join(";\n").replace(", ", ",\n  ");
    let text = text.repeat(50_000 / text.lines().count() + 1);
    let lines: Vec<&str> = text.split_inclusive('\n').take(50_000).collect();
    let (mut state, mut found) = (LineState::default(), Vec::new());
    let watch = Watch::start();
    for line in &lines {
        state = PostgresLanguage.color(line, &state, &mut found);
    }
    let took = watch.worked();
    eprintln!("{} lines, {} colors: {took:?}", lines.len(), found.len());
    assert!(took < Duration::from_secs(3), "{took:?}");
}
