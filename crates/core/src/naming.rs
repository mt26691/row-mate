use ropey::Rope;

use crate::Hidden;

/// Bytes at the beginning of a text. Whatever names it stands there, and this is done again after every key.
const LOOK_AT: usize = 4_096;

/// Characters of a name. A tab shows less, and its tooltip all of them.
const MOST: usize = 100;

/// What a text calls itself: the comment it begins with, else the main table of its first statement that has one.
///
/// This is no parser. It can be wrong about a name, and nothing but the name of a tab depends on it.
pub(crate) fn named_by(text: &Rope) -> Option<Hidden<String>> {
    let name = all_of_the_name(text)?;
    Some(name.chars().take(MOST).collect::<String>().into())
}

/// As [`named_by`], before it is cut.
pub(crate) fn all_of_the_name(text: &Rope) -> Option<String> {
    let end = text.floor_char_boundary(LOOK_AT.min(text.len()));
    let start = text.slice(..end).to_string();
    comment_at_the_top(&start).or_else(|| main_table(&start, end < text.len()))
}

/// The first line that says something in the comments before the first statement.
fn comment_at_the_top(text: &str) -> Option<String> {
    let mut rest = text.trim_start();
    loop {
        let comment;
        if let Some(line) = rest.strip_prefix("--") {
            (comment, rest) = line.split_once('\n').unwrap_or((line, ""));
        } else {
            let block = rest.strip_prefix("/*")?;
            (comment, rest) = block.split_once("*/").unwrap_or((block, ""));
        }
        if let Some(said) = comment.lines().find_map(said) {
            return Some(said);
        }
        rest = rest.trim_start();
    }
}

/// Without what only draws a frame around it. `None` if there is nothing else.
fn said(line: &str) -> Option<String> {
    let line = line.trim_matches(|one: char| one.is_whitespace() || "-*=".contains(one));
    let speaks = line.chars().any(|one| one.is_alphanumeric());
    speaks.then(|| line.to_owned())
}

#[derive(Clone, Copy, PartialEq)]
enum Token<'a> {
    /// A keyword, a name or a number.
    Word(&'a str),
    /// What stands between double quotes.
    Quoted(&'a str),
    Mark(char),
    /// A text, whatever its quotes.
    Text,
}

impl Token<'_> {
    fn is_one_of(self, words: &[&str]) -> bool {
        matches!(self, Self::Word(word) if words.iter().any(|one| word.eq_ignore_ascii_case(one)))
    }

    fn name(self) -> Option<String> {
        match self {
            Self::Word(word) if !word.starts_with(|one: char| one.is_ascii_digit()) => {
                Some(word.to_ascii_lowercase())
            }
            Self::Quoted(name) if !name.is_empty() => Some(name.replace("\"\"", "\"")),
            _ => None,
        }
    }
}

/// `cut` says that the text goes on, and then its last word may be half of one.
fn main_table(text: &str, cut: bool) -> Option<String> {
    let mut tokens = tokens(text);
    if cut {
        tokens.pop();
    }
    let at = |index: usize| tokens.get(index).copied().unwrap_or(Token::Mark(';'));
    let with_names = names_of_with(&tokens);
    // For each open bracket, whether a query stands in it. `extract(day FROM paid_at)` names no table.
    let mut inside: Vec<bool> = Vec::new();
    let mut nested = None;
    for (index, token) in tokens.iter().copied().enumerate() {
        match token {
            Token::Mark('(') => inside.push(at(index + 1).is_one_of(&["select", "with", "table"])),
            Token::Mark(')') => drop(inside.pop()),
            Token::Mark(';') if nested.is_some() => break,
            Token::Mark(';') => inside.clear(),
            Token::Word(_) if inside.iter().all(|query| *query) => {
                let before = match index {
                    0 => Token::Mark(';'),
                    _ => at(index - 1),
                };
                let Some(name) = table_behind(&at, index, before) else {
                    continue;
                };
                if name.qualified || !with_names.contains(&name.table) {
                    if inside.is_empty() {
                        return Some(name.table);
                    }
                    nested.get_or_insert(name.table);
                }
            }
            _ => {}
        }
    }
    nested
}

struct Name {
    table: String,
    /// It was written with its schema.
    qualified: bool,
}

/// The table that the word at `index` announces, if it does that.
fn table_behind<'a>(
    at: &impl Fn(usize) -> Token<'a>,
    index: usize,
    before: Token<'a>,
) -> Option<Name> {
    let word = at(index);
    let reads = word.is_one_of(&["from", "join"]);
    // `FOR UPDATE` and `DO UPDATE` stand behind a word, and mean something else.
    let begins = matches!(before, Token::Mark(_)) || before.is_one_of(&["explain", "analyze"]);
    let announces = (reads && !before.is_one_of(&["distinct"]))
        || word.is_one_of(&["into", "table"])
        || (begins && word.is_one_of(&["update", "truncate", "copy"]));
    if !announces {
        return None;
    }
    let mut next = index + 1;
    while at(next).is_one_of(&["only", "lateral", "table", "if", "not", "exists"]) {
        next += 1;
    }
    let mut table = at(next).name()?;
    let mut qualified = false;
    while at(next + 1) == Token::Mark('.') {
        next += 2;
        table = at(next).name()?;
        qualified = true;
    }
    // A function.
    if reads && at(next + 1) == Token::Mark('(') {
        return None;
    }
    Some(Name { table, qualified })
}

/// The names that `WITH` gives to its queries, which are no tables.
fn names_of_with(tokens: &[Token<'_>]) -> Vec<String> {
    if !tokens.iter().any(|token| token.is_one_of(&["with"])) {
        return Vec::new();
    }
    let before_as = tokens.iter().enumerate().filter_map(|(index, token)| {
        let mut next = index + 1;
        while tokens.get(next)?.is_one_of(&["not", "materialized"]) {
            next += 1;
        }
        let gives_a_name = token.is_one_of(&["as"]) && tokens[next] == Token::Mark('(');
        gives_a_name.then(|| &tokens[..index])
    });
    let names = before_as.filter_map(|before| {
        let last = before.last()?;
        if *last != Token::Mark(')') {
            return last.name();
        }
        let columns = before.iter().rposition(|one| *one == Token::Mark('('))?;
        before[..columns].last()?.name()
    });
    names.collect()
}

/// Without spaces and comments. What is still open at the end goes up to the end.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let (token, length) = match first {
            _ if first.is_whitespace() => (None, first.len_utf8()),
            _ if rest.starts_with("--") => (None, rest.find('\n').unwrap_or(rest.len())),
            _ if rest.starts_with("/*") => (None, until(rest, 2, "*/")),
            '\'' => (Some(Token::Text), until(rest, 1, "'")),
            '"' => {
                let length = quoted(rest);
                let inner = &rest[1..length];
                let name = inner.strip_suffix('"').unwrap_or(inner);
                (Some(Token::Quoted(name)), length)
            }
            '$' if dollar_tag(rest).is_some() => {
                let tag = dollar_tag(rest).unwrap_or_default();
                (Some(Token::Text), until(rest, tag.len(), tag))
            }
            _ if is_in_a_word(first) => {
                let length = rest.find(|one| !is_in_a_word(one)).unwrap_or(rest.len());
                (Some(Token::Word(&rest[..length])), length)
            }
            _ => (Some(Token::Mark(first)), first.len_utf8()),
        };
        tokens.extend(token);
        rest = &rest[length..];
    }
    tokens
}

fn is_in_a_word(one: char) -> bool {
    one.is_alphanumeric() || one == '_'
}

/// The length up to and with `end`, which is looked for only after `from` bytes.
fn until(text: &str, from: usize, end: &str) -> usize {
    text[from..]
        .find(end)
        .map_or(text.len(), |at| from + at + end.len())
}

/// The length of a name in double quotes. Two of them in it mean one.
fn quoted(text: &str) -> usize {
    let mut length = until(text, 1, "\"");
    while text[length..].starts_with('"') {
        length = until(text, length + 1, "\"");
    }
    length
}

/// `$$` or `$tag$`, which also ends what it begins. `$1` is a parameter.
fn dollar_tag(text: &str) -> Option<&str> {
    let end = text[1..].find(|one| !is_in_a_word(one))? + 1;
    let is_tag =
        text[end..].starts_with('$') && !text[1..].starts_with(|one: char| one.is_ascii_digit());
    is_tag.then(|| &text[..=end])
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn name(text: &str) -> Option<String> {
        named_by(&Rope::from(text)).map(Hidden::into_inner)
    }

    #[test]
    fn a_comment_at_the_top_names_the_text() {
        for (text, expected) in [
            (
                "-- Hoàn tiền hôm nay\nSELECT * FROM refunds",
                "Hoàn tiền hôm nay",
            ),
            ("--refunds", "refunds"),
            ("\n\n  -- refunds\nSELECT 1", "refunds"),
            ("/* stuck payments */ SELECT 1", "stuck payments"),
            (
                "/*\n * Stuck payments\n * of a day\n */\nSELECT 1",
                "Stuck payments",
            ),
            (
                "-----------\n-- Refunds --\n-----------\nSELECT 1",
                "Refunds",
            ),
            ("-- #1234: why twice?\r\nSELECT 1", "#1234: why twice?"),
            ("/* never closed", "never closed"),
        ] {
            assert_eq!(name(text).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn without_a_comment_it_is_the_main_table() {
        for (text, expected) in [
            ("SELECT * FROM payments", "payments"),
            ("select count(*) from Public.Payments p", "payments"),
            (r#"SELECT * FROM "sales"."Order Items";"#, "Order Items"),
            (r#"SELECT * FROM "a ""b""""#, r#"a "b""#),
            ("SELECT * FROM đơn_hàng", "đơn_hàng"),
            ("--\nSELECT 1 FROM orders -- not this", "orders"),
            ("SELECT 'from nowhere' FROM orders", "orders"),
            ("SELECT extract(day FROM paid_at) FROM payments", "payments"),
            ("SELECT a IS DISTINCT FROM b FROM pairs", "pairs"),
            (
                "SELECT (SELECT max(id) FROM refunds) FROM payments",
                "payments",
            ),
            ("SELECT * FROM (SELECT * FROM refunds) r", "refunds"),
            (
                "SELECT * FROM generate_series(1, 9) d JOIN orders ON true",
                "orders",
            ),
            (
                "WITH late AS (SELECT * FROM payments) SELECT * FROM late",
                "payments",
            ),
            (
                "WITH late AS (SELECT 1) SELECT * FROM late JOIN orders USING (id)",
                "orders",
            ),
            (
                "WITH RECURSIVE t (a) AS NOT MATERIALIZED (SELECT 1 FROM x) TABLE t",
                "x",
            ),
            ("WITH t AS (SELECT 1) SELECT * FROM public.t", "t"),
            ("SELECT * FROM ONLY orders", "orders"),
            ("UPDATE orders SET state = 1", "orders"),
            (
                "INSERT INTO orders (id) VALUES (1) ON CONFLICT (id) DO UPDATE SET id = 2",
                "orders",
            ),
            ("DELETE FROM orders", "orders"),
            ("MERGE INTO orders USING refunds ON true", "orders"),
            ("CREATE TABLE IF NOT EXISTS orders (id int)", "orders"),
            ("TRUNCATE TABLE orders", "orders"),
            ("EXPLAIN UPDATE orders SET a = 1", "orders"),
            ("SET search_path = shop; SELECT * FROM orders", "orders"),
            (
                "DO $$ BEGIN DELETE FROM secrets; END $$; TABLE orders",
                "orders",
            ),
        ] {
            assert_eq!(name(text).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn a_text_that_names_nothing_has_no_name() {
        for text in [
            "",
            " \n\t",
            "--",
            "-- ---- ==",
            "SELECT 1",
            "SELECT now()",
            "SELECT substring('a' FROM 1)",
            "SELECT * FROM ",
            "SELECT * FROM \"",
            "SELECT * FROM public.",
            "SELECT * FROM generate_series(1, 9)",
            "SELECT $1 FROM",
            "COPY (SELECT 1) TO STDOUT",
        ] {
            assert_eq!(name(text), None, "{text}");
        }
    }

    /// A name that is cut off at the end of what is looked at would be a wrong one.
    #[test]
    fn only_the_beginning_counts() {
        let filled = |length: usize| format!("SELECT {}", " ".repeat(length));
        let far = filled(LOOK_AT) + "1 FROM orders";
        assert_eq!(name(&far), None);
        let half = filled(LOOK_AT - 7 - 9) + "FROM orders";
        assert_eq!(name(&half), None, "it ends in the middle of the name");
        let long = format!("-- {}", "ế".repeat(5_000));
        assert_eq!(name(&long), Some("ế".repeat(MOST)));
    }

    proptest! {
        #[test]
        fn no_text_is_too_odd(
            odd in any::<String>(),
            sql in prop::collection::vec(
                prop::sample::select(vec![
                    "FROM", "with", "AS", "(", ")", ";", ".", "\"", "'", "$$", "$a$", "--", "/*", "*/", "\n", "ế", "1", ",",
                ]),
                0..30,
            ),
        ) {
            name(&odd);
            for space in ["", " "] {
                name(&sql.join(space));
            }
        }
    }
}
