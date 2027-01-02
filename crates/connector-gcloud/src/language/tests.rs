use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use tandem_connector_api::{
    Answer, Language, LineState, RelationRef, StatementClass, StatementWish, Syntax, TextRange,
    statement_at,
};

use super::{LogLanguage, Unpaired, is_empty, sets_range, unpaired};

/// As an editor reads it, one line after the other. What goes over a line break comes in one piece for each line.
fn colors(text: &str) -> Vec<(usize, &str, Syntax)> {
    let (mut state, mut all, mut at) = (LineState::default(), Vec::new(), 0);
    for line in text.split_inclusive('\n') {
        let mut found = Vec::new();
        let above = state;
        state = LogLanguage.color(line, &above, &mut found);
        let mut again = Vec::new();
        assert!(LogLanguage.color(line, &above, &mut again) == state && again == found);
        let mut before = 0;
        for (range, syntax) in found {
            assert!(before <= range.start() && !range.is_empty());
            before = range.end();
            let piece = line.get(range.start()..range.end());
            all.push((at + range.start(), piece.expect("outside"), syntax));
        }
        at += line.len();
    }
    all
}

fn pieces(text: &str, wanted: Syntax) -> Vec<&str> {
    colors(text)
        .into_iter()
        .filter(|(.., syntax)| *syntax == wanted)
        .map(|(_, piece, _)| piece)
        .collect()
}

fn keywords(text: &str) -> Vec<&str> {
    pieces(text, Syntax::Keyword)
}

fn strings(text: &str) -> Vec<&str> {
    pieces(text, Syntax::String)
}

fn numbers(text: &str) -> Vec<&str> {
    pieces(text, Syntax::Number)
}

fn comments(text: &str) -> Vec<&str> {
    pieces(text, Syntax::Comment)
}

#[test]
fn a_text_is_one_filter_whatever_is_in_it() {
    for text in [
        "severity>=ERROR",
        "severity>=ERROR\n\n\nresource.type=\"gae_app\"",
        "a=1;\n\nb=2;",
        "SELECT 1; SELECT 2;",
        ";",
        "((( '",
        "\"never closed\n\nand on",
        "-- first\n\nseverity>=ERROR\n\n-- last",
        "-severity=DEBUG",
        "đơn hàng",
    ] {
        let found = LogLanguage.split(text);
        assert_eq!(found.len(), 1, "{text:?}");
        assert_eq!(found[0].range, TextRange::new(0, text.len()), "{text:?}");
    }
}

/// There is nothing else that the cursor could mean.
#[test]
fn the_filter_is_meant_wherever_the_cursor_stands() {
    let text = "\n\n  severity>=ERROR \n\ntextPayload:x\t\n\n\n";
    let found = LogLanguage.split(text);
    for at in 0..=text.len() {
        let meant = statement_at(&found, at).expect("a cursor without a filter");
        let filter = &text[meant.range.start()..meant.range.end()];
        assert_eq!(filter, "severity>=ERROR \n\ntextPayload:x");
    }
}

#[test]
fn space_and_comments_are_an_empty_filter() {
    for text in [
        "",
        " ",
        "\t\r\n",
        "\u{a0}\n",
        "\u{feff}",
        "--",
        "-- severity>=ERROR",
        "\n  -- \"a\n\n\t-- (b\r\n",
        "\u{feff}-- a",
        "-- a\n\u{a0}",
    ] {
        assert!(is_empty(text), "{text:?}");
        assert_eq!(LogLanguage.split(text), [], "{text:?}");
    }
    for text in [
        "\"\"", "\"-- a\"", ";", "-", "- -", "()", "-- a\nb", "a -- b",
    ] {
        assert!(!is_empty(text), "{text:?}");
        assert_eq!(LogLanguage.split(text).len(), 1, "{text:?}");
    }
}

/// An editor does not show it, and for Google it would be a letter of the first name.
#[test]
fn the_mark_at_the_start_of_a_file_is_not_sent() {
    let text = "\u{feff}NOT a=1";
    let found = LogLanguage.split(text);
    assert_eq!(
        &text[found[0].range.start()..found[0].range.end()],
        "NOT a=1"
    );
    assert_eq!(keywords(text), ["NOT"]);
}

/// `gcloud logging read` can do nothing else.
#[test]
fn a_filter_only_reads() {
    for text in [
        "severity>=ERROR",
        "DELETE FROM orders",
        "log_id(\"a\")",
        "((( '",
    ] {
        let look = LogLanguage.quick_look(text);
        assert_eq!(look.class, StatementClass::Read, "{text}");
        assert_eq!(look.missing_where, Answer::No, "{text}");
    }
}

/// Nobody asks. If somebody does one day, the tab says what is wrong and holds no condition that reads like an answer.
#[test]
fn a_table_is_an_empty_filter() {
    let wish = StatementWish::OpenTable(RelationRef {
        number: None,
        schema: None,
        name: "x\nseverity=ERROR".into(),
    });
    let text = LogLanguage.build(&wish);
    assert!(is_empty(&text) && !text.trim().is_empty(), "{text:?}");
}

#[test]
fn words_strings_numbers_and_comments_have_their_colors() {
    let text = "-- only ours\nresource.type=\"k8s\" AND NOT (httpRequest.status>=500 OR textPayload:\"504\") -- x\n";
    let found: Vec<_> = colors(text)
        .into_iter()
        .map(|(_, piece, syntax)| (piece, syntax))
        .collect();
    assert_eq!(
        found,
        [
            ("-- only ours\n", Syntax::Comment),
            ("\"k8s\"", Syntax::String),
            ("AND", Syntax::Keyword),
            ("NOT", Syntax::Keyword),
            ("500", Syntax::Number),
            ("OR", Syntax::Keyword),
            ("\"504\"", Syntax::String),
            ("-- x\n", Syntax::Comment),
        ]
    );
}

#[test]
fn two_dashes_in_a_string_are_no_comment() {
    assert_eq!(comments("a=\"b -- c\" d"), [""; 0]);
    assert_eq!(strings("a=\"b -- c\" d"), ["\"b -- c\""]);
    assert_eq!(strings("a=\"b \\\" -- c\" d"), ["\"b \\\" -- c\""]);
    // Here the string is over, because the first backslash stands for itself.
    assert_eq!(strings("a=\"b \\\\\" -- c\" d"), ["\"b \\\\\""]);
    assert_eq!(comments("a=\"b \\\\\" -- c\" d"), ["-- c\" d"]);
    assert_eq!(comments("a=\"b\"--c"), ["--c"]);
    assert_eq!(comments("(a)--c"), ["--c"]);
    assert_eq!(strings("-- \"a\" AND 5"), [""; 0]);
}

#[test]
fn a_string_goes_on_in_the_next_line_and_a_comment_does_not() {
    assert_eq!(
        strings("a=\"one\n  -- two AND 5\r\n \nthree\" AND b"),
        ["\"one\n", "  -- two AND 5\r\n", " \n", "three\""]
    );
    assert_eq!(keywords("a=\"one\n-- two AND 5\nthree\" AND b"), ["AND"]);
    // The backslash belongs to the line break, and the next line begins with the end of the string.
    assert_eq!(strings("a=\"one\\\n\" AND b"), ["\"one\\\n", "\""]);
    assert_eq!(keywords("-- one\nNOT a"), ["NOT"]);
}

#[test]
fn a_number_is_colored_as_a_whole_or_not_at_all() {
    for number in [
        "0",
        "404",
        "-5",
        "3.14",
        "-0.5",
        "2.9e9",
        "1E-7",
        "9007199254740993",
    ] {
        assert_eq!(numbers(&format!("a={number}")), [number]);
        assert_eq!(numbers(&format!("a >= {number}\n")), [number]);
        assert_eq!(numbers(&format!("a>\n{number})")), [number]);
    }
    assert_eq!(numbers("a=(404 OR 500) sample(insertId, 0.01)").len(), 3);
    assert_eq!(numbers("a>= -- not more\n  -5"), ["-5"]);
    assert_eq!(numbers("a=- 5"), ["5"]);
    // Here the dash stands for NOT.
    assert_eq!(numbers("-404"), ["404"]);
    for none in [
        "a=1.5s",
        "a=0x1F",
        "a=1_000",
        "a=5.",
        "a=.5",
        "a=1e",
        "a=404b",
        "a=b-404",
        "a=10.0.0.1",
        "a=2027-01-01",
        "a=2027-01-01T03:00:00Z",
        "labels.404=b",
        "404=b",
        "404 :b",
        "a=\"404\"",
        "a=đ404",
    ] {
        assert_eq!(numbers(none), [""; 0], "{none}");
    }
}

#[test]
fn what_is_not_certain_has_no_color() {
    for text in [
        // To Google these are words to search for.
        "a and b or not c",
        "a And b",
        // Parts of something else.
        "jsonPayload.AND=x labels.NOT=x ANDROID foo-OR",
        // The name of a field, or a value.
        "AND=x NOT >b",
        "a=AND b:NOT",
        "a=-AND",
        "a>=\nOR",
        // Nobody says what an apostrophe means here.
        "'a AND 5'",
        "'a\nAND 5\n -- \"b\"'",
        // Google says that comments stand between words, and not what this is.
        "a=b--c AND \"d\" 5 -- e",
        "log_id SEARCH sample true NULL_VALUE ERROR",
        "AND\u{a0}x",
    ] {
        assert_eq!(colors(text), [], "{text:?}");
    }
    // An apostrophe in a word opens nothing.
    assert_eq!(keywords("textPayload:don't AND b"), ["AND"]);
    assert_eq!(keywords("a=b--c\nAND d"), ["AND"]);
}

#[test]
fn a_filter_that_compares_timestamp_sets_the_range() {
    for filter in [
        "timestamp>=\"2027-01-01T00:00:00Z\"",
        "timestamp<\"2027-01-01T00:00:00Z\"",
        "severity>=ERROR timestamp = \"2027-01-01\"",
        "TIMESTAMP>=\"2027-01-01\"",
        "Timestamp:\"2027\"",
        "timestamp!=\"2027-01-01\"",
        "NOT timestamp<\"2027-01-01T00:00:00Z\"",
        "-timestamp<\"2027-01-01T00:00:00Z\"",
        "NOT(timestamp<\"2027-01-01T00:00:00Z\")",
        "severity=ERROR OR (a=b AND timestamp>\"2027-01-01\")",
        "timestamp -- from here on\n  >= \"2027-01-01\"",
        "a=\"b\"timestamp>\"2027-01-01\"",
        "labels.\n\"timestamp\"\ntimestamp>\"2027-01-01\"",
        // Before a comparison stands the name of a field, also in quotes.
        "\"timestamp\">=\"2027-01-01\"",
        // Half typed.
        "timestamp>=",
    ] {
        assert!(sets_range(filter), "{filter:?}");
    }
}

#[test]
fn the_word_timestamp_alone_sets_nothing() {
    for filter in [
        "",
        "timestamp",
        "\"timestamp\"",
        "severity>=ERROR timestamp",
        "-- timestamp>\"x\"",
        "a=b -- timestamp>\"x\"",
        "\"timestamp>1\"",
        "textPayload:\"timestamp>=\\\"2027-01-01\\\"\"",
        "textPayload:\"two lines\ntimestamp>=5\"",
        "receiveTimestamp>=\"2027-01-01\"",
        "receive_timestamp>=\"2027-01-01\"",
        "jsonPayload.timestamp>=\"2027-01-01\"",
        "jsonPayload.\"timestamp\">=\"2027-01-01\"",
        "\"jsonPayload\".timestamp>=\"2027-01-01\"",
        "jsonPayload. timestamp>=\"2027-01-01\"",
        "timestamp.a>=5",
        "my-timestamp>=5",
        "timestamp2>=5",
        "textPayload:timestamp",
        "textPayload=(timestamp OR b)",
        "textPayload:\"timestamp\" severity>=ERROR",
        // It reads one hour of each day, in any range.
        "CAST(timestamp, STRING) =~ \"T03:\"",
        "sample(timestamp, 0.5)",
        "timestamp AND severity>=ERROR",
        "timestamp (a>5)",
    ] {
        assert!(!sets_range(filter), "{filter:?}");
    }
}

#[test]
fn what_has_no_partner_is_found() {
    for (filter, expected) in [
        ("a) OR (b", Unpaired::Close(1)),
        (")", Unpaired::Close(0)),
        ("(a", Unpaired::Open(0)),
        ("(a OR (b)", Unpaired::Open(0)),
        ("đ (a OR (b", Unpaired::Open(9)),
        ("(a\n-- )", Unpaired::Open(0)),
        ("(a --)\n", Unpaired::Open(0)),
        ("a=\"b", Unpaired::Quote(2)),
        ("a=\"b\\\"", Unpaired::Quote(2)),
        ("a=\"b\\", Unpaired::Quote(2)),
        // It would have hidden the bracket.
        ("(a=\"b)", Unpaired::Quote(3)),
        ("a=\"b\" \"", Unpaired::Quote(6)),
        ("(a=\")\"", Unpaired::Open(0)),
        ("\"\\\\\")", Unpaired::Close(4)),
        ("'a", Unpaired::Quote(0)),
    ] {
        assert_eq!(unpaired(filter), Some(expected), "{filter:?}");
    }
    for filter in [
        "",
        "a",
        "(a) OR (b)",
        "((a) OR b)",
        "\"(\"",
        "a=\"b \\\" (\"",
        "a=\"two\nlines\"",
        "a -- (\" '",
        "a -- (\nb",
        "textPayload:don't",
        "'a (b) c'",
        "a=[1 {",
    ] {
        assert_eq!(unpaired(filter), None, "{filter:?}");
    }
}

/// Nobody says whether `'…'` is a string to Google. If it is none, what looks hidden in it ends our brackets.
#[test]
fn an_apostrophe_hides_neither_bracket_nor_quote() {
    assert_eq!(unpaired("') OR ('"), Some(Unpaired::Close(1)));
    assert_eq!(unpaired("'\"') OR ('\"'"), Some(Unpaired::Close(3)));
}

#[test]
fn a_hundred_thousand_brackets_are_no_trouble() {
    let many = 100_000;
    let open = "(".repeat(many);
    assert_eq!(unpaired(&open), Some(Unpaired::Open(many - 1)));
    assert_eq!(unpaired(&(open.clone() + &")".repeat(many))), None);
    assert!(!sets_range(&open));
    assert!(colors(&open).is_empty());
    assert_eq!(numbers(&"5 ".repeat(many)).len(), many);
}

fn piece() -> impl Strategy<Value = String> {
    let parts = select(vec![
        "\"",
        "\"",
        "\\",
        "'",
        "(",
        ")",
        "-",
        "--",
        "\n",
        "\r\n",
        " ",
        "\t",
        ".",
        ",",
        ";",
        "=",
        "!=",
        ">=",
        ":",
        "=~",
        "!",
        "~",
        "AND",
        "OR",
        "NOT",
        "timestamp",
        "5",
        "-0.5e3",
        "a",
        "đơn",
        "🧾👩\u{200d}💻",
        "\u{feff}",
        "\u{a0}",
        "\0",
    ]);
    prop_oneof![12 => parts.prop_map(str::to_owned), 1 => any::<char>().prop_map(String::from)]
}

fn text() -> impl Strategy<Value = String> {
    vec(piece(), 0..40).prop_map(|pieces| pieces.concat())
}

/// How deep the brackets are behind each byte, if `'…'` is a string or if it is none. Without the scanner, so that one
/// mistake is not in both.
fn depths(text: &str, apostrophes: bool) -> Vec<i64> {
    let (mut depths, mut depth, mut until, mut word) = (Vec::new(), 0, None, false);
    let mut bytes = text.bytes().peekable();
    while let Some(byte) = bytes.next() {
        let inside = until.is_some();
        match (until, byte) {
            (Some(b'"' | b'\''), b'\\') => {
                bytes.next();
            }
            (Some(end), _) if end == byte => until = None,
            (Some(_), _) => {}
            (None, b'"') => until = Some(b'"'),
            (None, b'\'') if apostrophes && !word => until = Some(b'\''),
            (None, b'-') if !word && bytes.peek() == Some(&b'-') => until = Some(b'\n'),
            (None, b'(') => depth += 1,
            (None, b')') => depth -= 1,
            (None, _) => {}
        }
        word = match byte {
            _ if inside || until.is_some() => false,
            b'(' | b')' | b',' | b'=' | b'<' | b'>' | b':' | b'~' => false,
            b'-' => word,
            _ => !byte.is_ascii_whitespace(),
        };
        depths.push(depth);
    }
    depths
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn nothing_that_is_typed_breaks_the_reader(text in text()) {
        colors(&text);
        sets_range(&text);
        let found = LogLanguage.split(&text);
        prop_assert_eq!(found.is_empty(), is_empty(&text));
        prop_assert!(found.len() <= 1);
        for filter in found {
            let filter = &text[filter.range.start()..filter.range.end()];
            prop_assert_eq!(filter, filter.trim());
            prop_assert!(!is_empty(filter));
            prop_assert_eq!(sets_range(filter), sets_range(&text));
        }
    }

    /// What T2204 builds on: between our brackets a filter can never end them.
    #[test]
    fn a_filter_without_a_fault_stays_between_our_brackets(filter in text()) {
        let composed = format!("(\n{filter}\n)");
        let stays = [true, false].into_iter().all(|apostrophes| {
            let depths = depths(&composed, apostrophes);
            let (last, inside) = depths.split_last().expect("our own brackets");
            *last == 0 && inside.iter().all(|depth| *depth > 0)
        });
        prop_assert_eq!(unpaired(&filter).is_none(), stays, "{:?}", unpaired(&filter));
    }

    #[test]
    fn a_fault_is_where_it_says(filter in text()) {
        match unpaired(&filter) {
            Some(Unpaired::Quote(at)) => prop_assert!(filter[at..].starts_with(['"', '\''])),
            Some(Unpaired::Open(at)) => prop_assert!(filter[at..].starts_with('(')),
            Some(Unpaired::Close(at)) => prop_assert!(filter[at..].starts_with(')')),
            None => {}
        }
    }
}
