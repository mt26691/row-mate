//! What a value looks like in the grid, and what a screen reader says for it.
//!
//! **Whatever cannot be seen in a text is replaced by a mark,** which is drawn on a patch of its own, and so is a sign
//! that passes for one of `- , . : '`. So nothing that a stranger has written can turn the direction of the text around
//! it or break its line either.
//!
//! Two different values can still look the same. There is no mark for
//!
//! - letters and digits of two alphabets that look alike, such as the Latin and the Cyrillic `a`, and signs that look
//!   like another one than those five,
//! - an accent that stands on its letter once or twice,
//! - the order of numbers beside Hebrew or Arabic: `INV א 12 34` and `INV 34 12 א`,
//! - two characters for which this machine has no font.

use super::time;
use crate::{
    parts::hidden::{is_hidden, number, passes_for_ascii},
    strings::{errors, grid as words, numbers},
};
use std::{borrow::Cow, fmt::Write, ops::Range};
use tandem_runtime::{Cell, ColumnKind};
use unicode_normalization::{
    char::{canonical_combining_class, compose},
    is_nfc,
};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// No language puts more marks on one letter. What has more would be drawn over its neighbours, or cut.
const MOST_ON_A_LETTER: usize = 3;
/// How much of a text a screen reader gets.
const MOST_SPOKEN: usize = 1_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    Null,
    Empty,
    Text(Text),
}

/// One line of text without anything in it that could not be seen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub shown: String,
    /// The parts that stand for something invisible, in bytes of `shown`.
    pub marks: Vec<Range<usize>>,
    /// More follows that is not in `shown`.
    pub cut: bool,
}

impl Text {
    /// Words of ours, which hide nothing.
    pub fn plain(words: impl Into<String>) -> Self {
        Self {
            shown: words.into(),
            ..Self::default()
        }
    }
}

/// How to draw a value. Looks at no more than `room` characters, because a value can have 300 MB.
pub fn look(cell: Cell<'_>, kind: ColumnKind, room: usize) -> Look {
    match shown(cell, kind).as_deref() {
        None => Look::Null,
        Some("") => Look::Empty,
        Some(text) => Look::Text(visible(text, room)),
    }
}

/// For a cell of a screen reader, which hears the marks in words.
pub fn spoken(cell: Cell<'_>, kind: ColumnKind) -> String {
    match shown(cell, kind).as_deref() {
        None => words::NO_VALUE.to_owned(),
        Some("") => words::EMPTY_TEXT.to_owned(),
        Some(text) => spoken_text(text),
    }
}

/// The text of the server to the letter, which is what `psql` prints. `None` is NULL.
///
/// **Whatever is copied has to come from here** (S6). What is shown differs from it in two kinds, see [`shown`]. The
/// numbers can be written as the text that they were, because the connector takes only those that can, see
/// `connector-postgres/src/read/values.rs`.
pub fn exact(cell: Cell<'_>, kind: ColumnKind) -> Option<Cow<'_, str>> {
    Some(match cell {
        Cell::Null => return None,
        Cell::Text(text) => text.into(),
        Cell::Boolean(true) => "t".into(),
        Cell::Boolean(false) => "f".into(),
        Cell::Integer(value) => value.to_string().into(),
        Cell::Date(days) => time::date(days).into(),
        // No connector sends it as a number yet, because the offset of the server is lost in one.
        Cell::Timestamp(micros) if kind == ColumnKind::TimestampTz => time::moment(micros).into(),
        Cell::Timestamp(micros) => time::timestamp(micros).into(),
    })
}

/// Like [`exact`], but a boolean is a word, and a moment is in the one zone of this app. Whether a value has arrived as
/// a number or as text can change from batch to batch, and makes no difference here.
fn shown(cell: Cell<'_>, kind: ColumnKind) -> Option<Cow<'_, str>> {
    let exact = exact(cell, kind)?;
    Some(match (kind, &*exact) {
        (ColumnKind::Boolean, "t") => "true".into(),
        (ColumnKind::Boolean, "f") => "false".into(),
        (ColumnKind::TimestampTz, text) => match time::read_moment(text) {
            Some(micros) => time::moment(micros).into(),
            None => exact,
        },
        _ => exact,
    })
}

/// Also for the names of columns, which a statement can choose.
pub fn visible(text: &str, room: usize) -> Text {
    let mut pieces = Pieces::of(text, room);
    let mut look = Text::default();
    for piece in &mut pieces {
        let from = look.shown.len();
        // Writing to a string does not fail.
        let _ = match piece {
            Piece::Plain(text) => {
                look.shown.push_str(text);
                continue;
            }
            Piece::Spaces(count) => {
                look.shown.extend(std::iter::repeat_n('·', count));
                Ok(())
            }
            Piece::Hidden('\t') => write!(look.shown, "→"),
            Piece::Hidden('\n') => write!(look.shown, "↵"),
            Piece::Hidden('\r') => write!(look.shown, "CR"),
            Piece::Hidden('\u{a0}') => write!(look.shown, "␣"),
            Piece::Hidden(character) => write!(look.shown, "{}", number(character)),
            Piece::Apart(mark) => write!(look.shown, "◌{mark}"),
        };
        look.marks.push(from..look.shown.len());
    }
    look.cut = !pieces.rest.is_empty();
    look
}

fn spoken_text(text: &str) -> String {
    let mut pieces = Pieces::of(text, MOST_SPOKEN);
    let mut said = String::new();
    if words::sounds_like_ours(text) {
        said.push_str(words::THE_TEXT);
    }
    for piece in &mut pieces {
        match piece {
            Piece::Plain(text) => said.push_str(text),
            Piece::Spaces(count) => said.push_str(&words::spaces(count)),
            Piece::Hidden('\t') => said.push_str(words::TAB),
            Piece::Hidden('\n') => said.push_str(words::LINE_BREAK),
            Piece::Hidden('\r') => said.push_str(words::CARRIAGE_RETURN),
            Piece::Hidden('\u{a0}') => said.push_str(words::FIXED_SPACE),
            Piece::Hidden(character) => said.push_str(&errors::number(character)),
            Piece::Apart(mark) => said.push_str(&words::apart(&number(mark))),
        }
    }
    if !pieces.rest.is_empty() {
        said.push_str(&words::cut(&numbers::size(text.len())));
    }
    said
}

enum Piece<'a> {
    Plain(&'a str),
    /// At the start, at the end, or more than one: where nobody would see them, or how many there are.
    Spaces(usize),
    /// Something that would not be seen, or that looks exactly like another character.
    Hidden(char),
    /// An accent that is a character of its own, although one exists that has both. `ễ` can be written in three ways,
    /// and a search for one does not find the others.
    Apart(char),
}

/// Takes a text apart, from its start and no further than asked.
struct Pieces<'a> {
    rest: &'a str,
    /// How many characters may still be taken.
    left: usize,
    at_start: bool,
    /// The letter before `rest`, as far as it is composed.
    letter: Option<char>,
}

impl<'a> Pieces<'a> {
    fn of(text: &'a str, room: usize) -> Self {
        Self {
            rest: text,
            left: room,
            at_start: true,
            letter: None,
        }
    }

    fn take(&mut self, bytes: usize, characters: usize) -> &'a str {
        let (taken, rest) = self.rest.split_at(bytes);
        self.rest = rest;
        self.left = self.left.saturating_sub(characters);
        self.at_start = false;
        taken
    }

    fn spaces(&mut self) -> Piece<'a> {
        let count = self.rest.bytes().take(self.left);
        let count = count.take_while(|byte| *byte == b' ').count();
        let seen = count == 1 && !self.at_start && self.rest.len() > 1;
        let spaces = self.take(count, count);
        self.letter = None;
        match seen {
            true => Piece::Plain(spaces),
            false => Piece::Spaces(count),
        }
    }

    /// Letters, digits and signs that are always what they look like.
    fn ascii(&mut self) -> Option<Piece<'a>> {
        let bytes = self.rest.as_bytes();
        let count = bytes.iter().take(self.left);
        let count = count.take_while(|byte| byte.is_ascii_graphic()).count();
        // An accent may follow, and then the last letter belongs to it.
        let accent = bytes.get(count).is_some_and(|byte| !byte.is_ascii());
        let count = count - usize::from(accent && count > 0);
        if count == 0 {
            return None;
        }
        self.letter = None;
        Some(Piece::Plain(self.take(count, count)))
    }

    fn letter(&mut self, first: char) -> Piece<'a> {
        if is_accent(first) {
            self.take(first.len_utf8(), 1);
            return Piece::Apart(first);
        }
        let joins = self.letter.take().and_then(|before| compose(before, first));
        let marked = is_hidden(first) || passes_for_ascii(first);
        if joins.is_some() || marked || !is_nfc(first.encode_utf8(&mut [0; 4])) {
            self.take(first.len_utf8(), 1);
            self.letter = joins;
            return Piece::Hidden(first);
        }
        let accents = self.rest[first.len_utf8()..].chars();
        let accents = accents.take_while(|next| is_accent(*next));
        let (mut count, mut bytes) = (1, first.len_utf8());
        for accent in accents.take(MOST_ON_A_LETTER + 1) {
            count += 1;
            bytes += accent.len_utf8();
        }
        let whole = count <= MOST_ON_A_LETTER + 1 && is_nfc(&self.rest[..bytes]);
        if !whole {
            (count, bytes) = (1, first.len_utf8());
        }
        self.letter = Some(first);
        Piece::Plain(self.take(bytes, count))
    }
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let first = self.rest.chars().next().filter(|_| self.left > 0)?;
        if first == ' ' {
            return Some(self.spaces());
        }
        if first.is_ascii_graphic()
            && let Some(piece) = self.ascii()
        {
            return Some(piece);
        }
        Some(self.letter(first))
    }
}

/// Whether it is drawn onto the letter before it.
fn is_accent(character: char) -> bool {
    use GeneralCategory::{EnclosingMark, NonspacingMark};
    !character.is_ascii()
        && !is_hidden(character)
        && (canonical_combining_class(character) != 0
            || matches!(character.general_category(), NonspacingMark | EnclosingMark))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, time::Duration};
    use tandem_testkit::Watch;

    /// Values that a careless grid shows alike. `Nguyễn` in four ways: as one letter, as a letter and two accents, as
    /// `ê` and a tilde, and with the accents the other way round.
    const DIFFICULT: &[&str] = &[
        "",
        " ",
        "  ",
        "   ",
        "\u{a0}",
        "\u{2009}",
        "\u{3000}",
        "\t",
        "\n",
        "\r\n",
        "\r",
        "NULL",
        "null",
        "\\N",
        "\\n",
        "empty",
        "·",
        "···",
        "→",
        "↵",
        "CR",
        "␣",
        "…",
        "◌",
        "U+200B",
        "paid",
        " paid",
        "paid ",
        "paid  ",
        "paid\n",
        "paid\t",
        "paid\u{a0}",
        "paid\u{200b}",
        "\u{feff}paid",
        "pa\u{ad}id",
        "pa\u{200d}id",
        "pa\u{200c}id",
        "pa\u{2060}id",
        "pa\u{34f}id",
        "pa\u{3164}id",
        "pa\u{2800}id",
        "pa id",
        "pa  id",
        "pa\u{a0}id",
        "\u{202e}diap",
        "\u{202e}diap\u{202c}",
        "\u{2067}paid\u{2069}",
        "diap",
        "paid\0",
        "paid\u{7}",
        "paid\u{1b}[31m",
        "paid\u{85}",
        "paid\u{2028}",
        "❤",
        "❤\u{fe0f}",
        "\u{e000}",
        "\u{e001}",
        "Nguyễn",
        "Nguye\u{302}\u{303}n",
        "Nguy\u{ea}\u{303}n",
        "Nguye\u{303}\u{302}n",
        "\u{212b}",
        "\u{c5}",
        "A\u{30a}",
        "가",
        "\u{1100}\u{1161}",
        "\u{301}a",
        "a\u{301}",
        "a \u{301}",
    ];

    fn shown(text: &str) -> Text {
        match look(Cell::Text(text), ColumnKind::Text, 200) {
            Look::Text(shown) => shown,
            other => panic!("{text:?} looks like {other:?}"),
        }
    }

    /// The text with every mark in angle brackets.
    fn marked(text: &str) -> String {
        let Text { shown, marks, cut } = shown(text);
        let (mut all, mut from) = (String::new(), 0);
        for mark in marks {
            all += &shown[from..mark.start];
            all += &format!("<{}>", &shown[mark.clone()]);
            from = mark.end;
        }
        all + &shown[from..] + if cut { "…" } else { "" }
    }

    fn said(text: &str) -> String {
        spoken(Cell::Text(text), ColumnKind::Text)
    }

    #[test]
    fn no_two_difficult_values_look_or_sound_the_same() {
        let all = || {
            DIFFICULT
                .iter()
                .map(|text| Cell::Text(text))
                .chain([Cell::Null])
        };
        let looks: HashSet<_> = all()
            .map(|cell| format!("{:?}", look(cell, ColumnKind::Text, 200)))
            .collect();
        let words: HashSet<_> = all().map(|cell| spoken(cell, ColumnKind::Text)).collect();
        assert_eq!(looks.len(), DIFFICULT.len() + 1);
        assert_eq!(words.len(), DIFFICULT.len() + 1);
    }

    #[test]
    fn nothing_invisible_reaches_the_screen_or_the_screen_reader() {
        for text in DIFFICULT {
            for written in [shown_or_empty(text), said(text)] {
                let hidden = written
                    .chars()
                    .find(|character| character.is_control() || is_hidden(*character));
                assert_eq!(hidden, None, "{text:?} became {written:?}");
            }
        }
    }

    fn shown_or_empty(text: &str) -> String {
        match text {
            "" => String::new(),
            _ => shown(text).shown,
        }
    }

    #[test]
    fn what_cannot_be_seen_gets_a_mark() {
        let marks = [
            ("   ", "<···>"),
            (" a", "<·>a"),
            ("a ", "a<·>"),
            ("a b  c", "a b<··>c"),
            ("a\tb\nc\r\n", "a<→>b<↵>c<CR><↵>"),
            ("1\u{a0}000", "1<␣>000"),
            ("a\u{200b}b", "a<U+200B>b"),
            ("\u{202e}live\u{202c}", "<U+202E>live<U+202C>"),
            ("\\N", "\\N"),
            ("NULL", "NULL"),
        ];
        for (text, expected) in marks {
            assert_eq!(marked(text), expected);
        }
    }

    #[test]
    fn a_sign_that_passes_for_another_gets_a_mark() {
        for (text, expected) in [
            ("-500", "-500"),
            ("\u{2010}500", "<U+2010>500"),
            ("\u{2011}500", "<U+2011>500"),
            ("\u{2212}500", "<U+2212>500"),
            ("1\u{201a}000", "1<U+201A>000"),
            ("1\u{2024}000", "1<U+2024>000"),
            ("10\u{2236}30", "10<U+2236>30"),
            ("O\u{2032}Brien", "O<U+2032>Brien"),
        ] {
            assert_eq!(marked(text), expected);
        }
        assert_eq!(said("\u{2212}500"), "[U+2212]500");
        // What people write in ordinary texts, and what belongs to an alphabet.
        for prose in [
            "2 – 3 — “khách” ‘hàng’…",
            "L’été, «déjà»",
            "15 °C ± 2, ½ × 3",
            "ˈsiː, oʻzbek",
            "价格：100，好。",
            "السعر: 1٫5",
        ] {
            assert_eq!(marked(prose), prose);
            assert_eq!(said(prose), prose);
        }
    }

    #[test]
    fn a_letter_keeps_its_accents_unless_they_are_characters_of_their_own() {
        assert_eq!(marked("Nguyễn Thị Hằng"), "Nguyễn Thị Hằng");
        assert_eq!(
            marked("Nguye\u{302}\u{303}n Thi\u{323}"),
            "Nguye<◌\u{302}><◌\u{303}>n Thi<◌\u{323}>"
        );
        assert_eq!(marked("Nguyê\u{303}n"), "Nguyê<◌\u{303}>n");
        // There is no other way to write these, so they are as they should be.
        for whole in ["ที่นี่", "हिन्दी", "q\u{303}", "שָׁלוֹם"] {
            let marks = shown(whole).marks;
            assert!(marks.is_empty() || whole.starts_with('ש'), "{whole}");
        }
        assert_eq!(marked("\u{212b}"), "<U+212B>");
        // More accents than any language has would reach into the rows above and below.
        let heap = "a".to_owned() + &"\u{489}\u{336}".repeat(40);
        assert!(shown(&heap).marks.len() >= 39);
    }

    #[test]
    fn a_screen_reader_says_what_a_mark_stands_for() {
        assert_eq!(spoken(Cell::Null, ColumnKind::Text), "no value, NULL");
        assert_eq!(said(""), "empty text");
        assert_eq!(said("   "), "[3 spaces]");
        assert_eq!(said("a\tb\n"), "a[tab]b[line break]");
        assert_eq!(said("a\u{200b}"), "a[U+200B]");
        assert_eq!(said("e\u{302}"), "e[separate accent U+0302]");
        assert_eq!(said("NULL"), "NULL");
        assert_eq!(said("no value, NULL"), "the text no value, NULL");
        assert_eq!(said("a[tab]b"), "the text a[tab]b");
    }

    #[test]
    fn a_long_text_is_cut_before_anybody_looks_at_all_of_it() {
        let (long, spaces) = ("ằ ".repeat(50 << 20), " ".repeat(200 << 20));
        let watch = Watch::start();
        let Text { shown, cut, .. } = shown(&long);
        assert_eq!((shown.chars().count(), cut), (200, true));
        assert!(said(&long).ends_with("[cut, 200 MB in all]"));
        assert_eq!(self::shown(&spaces).shown, "·".repeat(200));
        assert!(watch.worked() < Duration::from_millis(50));
        assert!(!self::shown(&"a".repeat(200)).cut);
        assert!(self::shown(&"a".repeat(201)).cut);
    }

    #[test]
    fn a_number_is_shown_digit_by_digit() {
        let plain = |cell, kind| match look(cell, kind, 200) {
            Look::Text(text) if text.marks.is_empty() && !text.cut => text.shown,
            other => panic!("{other:?}"),
        };
        for number in [0, 8_841, -5, i64::MIN] {
            let shown = plain(Cell::Integer(number), ColumnKind::Integer);
            assert_eq!(shown, number.to_string());
        }
        for number in ["1.50", "1290000", "-0.000", "NaN", "Infinity"] {
            assert_eq!(plain(Cell::Text(number), ColumnKind::Number), number);
        }
        assert_eq!(plain(Cell::Boolean(true), ColumnKind::Boolean), "true");
    }

    /// The texts are what PostgreSQL 18 sends for the same value.
    #[test]
    fn a_value_looks_the_same_as_a_number_and_as_text() {
        let micros = 1_798_773_423_500_000;
        let both = [
            (ColumnKind::Boolean, Cell::Boolean(true), "t", "true"),
            (ColumnKind::Boolean, Cell::Boolean(false), "f", "false"),
            (ColumnKind::Integer, Cell::Integer(-42), "-42", "-42"),
            (
                ColumnKind::Date,
                Cell::Date(20_819),
                "2027-01-01",
                "2027-01-01",
            ),
            (
                ColumnKind::Timestamp,
                Cell::Timestamp(micros),
                "2027-01-01 03:17:03.5",
                "2027-01-01 03:17:03.5",
            ),
            (
                ColumnKind::TimestampTz,
                Cell::Timestamp(micros),
                "2027-01-01 10:17:03.5+07",
                "2027-01-01 03:17:03.5+00",
            ),
        ];
        for (kind, native, text, expected) in both {
            for cell in [native, Cell::Text(text)] {
                assert_eq!(spoken(cell, kind), expected);
                assert_eq!(look(cell, kind, 200), Look::Text(Text::plain(expected)));
            }
        }
    }

    /// Each row of the table at the top of `connector-postgres/src/read/values.rs`, with the texts at its edges.
    #[test]
    fn what_was_read_as_a_number_is_the_text_of_the_server_again() {
        use ColumnKind::{Boolean, Date, Integer, Number, Timestamp, TimestampTz};
        let texts = [
            (Boolean, Cell::Boolean(true), "t"),
            (Boolean, Cell::Boolean(false), "f"),
            (Integer, Cell::Integer(0), "0"),
            (Integer, Cell::Integer(-32_768), "-32768"),
            (Integer, Cell::Integer(4_294_967_295), "4294967295"),
            (Integer, Cell::Integer(i64::MIN), "-9223372036854775808"),
            (Date, Cell::Date(-719_162), "0001-01-01"),
            (Date, Cell::Date(20_485), "2026-02-01"),
            (Date, Cell::Date(2_932_896), "9999-12-31"),
            (
                Timestamp,
                Cell::Timestamp(-62_135_596_800_000_000),
                "0001-01-01 00:00:00",
            ),
            (
                Timestamp,
                Cell::Timestamp(1_769_940_727_000_000),
                "2026-02-01 10:12:07",
            ),
            (
                Timestamp,
                Cell::Timestamp(1_769_940_727_120_000),
                "2026-02-01 10:12:07.12",
            ),
            (
                Timestamp,
                Cell::Timestamp(253_402_300_799_999_999),
                "9999-12-31 23:59:59.999999",
            ),
        ];
        for (kind, cell, text) in texts {
            assert_eq!(exact(cell, kind).as_deref(), Some(text));
        }
        // And what came as text stays as it came, also where something else is shown.
        for (kind, text) in [
            (Boolean, "t"),
            (Date, "0044-03-15 BC"),
            (Timestamp, "infinity"),
            (TimestampTz, "1890-06-01 14:13:00+07:06:30"),
            (Number, "1.50"),
            (ColumnKind::Text, ""),
        ] {
            assert_eq!(exact(Cell::Text(text), kind).as_deref(), Some(text));
        }
        assert_eq!(exact(Cell::Null, Integer), None);
    }

    #[test]
    fn a_text_is_changed_only_where_its_kind_says_what_it_means() {
        let same = [
            (ColumnKind::Text, "t"),
            (ColumnKind::Text, "2027-01-01 10:17:03+07"),
            (ColumnKind::Date, "infinity"),
            (ColumnKind::TimestampTz, "-infinity"),
            (ColumnKind::Integer, "0042"),
        ];
        for (kind, text) in same {
            assert_eq!(spoken(Cell::Text(text), kind), text);
        }
    }
}
