//! Text that a stranger wrote, made safe to stand between ours.
//!
//! A server can put anything into a message, and a table can have any name. None of it is markup or a link here, because
//! it is only ever drawn as plain text. What is left are characters that nobody sees and that change what stands around
//! them, such as the one that turns the writing direction. They are written out as their number. That also shows the
//! space without a width that made a name unknown to the server.

use crate::strings::errors::{more, number};

/// So much of one text is drawn. Nobody reads more in a pane, and each character costs time in every frame.
const MOST: usize = 10_000;
/// Many empty lines are short and still push everything else away.
const MOST_LINES: usize = 200;
/// So much of a name stands in a sentence of ours.
const NAME: usize = 60;

/// The whole text, for the clipboard.
pub(crate) fn whole(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut characters = text.trim_end().chars().peekable();
    while let Some(c) = characters.next() {
        match c {
            // A line break from Windows.
            '\r' if characters.peek() == Some(&'\n') => {}
            '\n' | '\t' => shown.push(c),
            c if is_hidden(c) => shown.push_str(&number(c)),
            c => shown.push(c),
        }
    }
    shown
}

/// As it is drawn: its beginning, if it is too long, and then how much is missing.
pub(crate) fn shown(text: &str) -> String {
    let whole = whole(text);
    let line = whole.match_indices('\n').nth(MOST_LINES - 1);
    let length = whole.char_indices().nth(MOST);
    let cut = [line.map(|(at, _)| at), length.map(|(at, _)| at)];
    let Some(cut) = cut.into_iter().flatten().min() else {
        // The font has no width for a tab.
        return whole.replace('\t', "    ");
    };
    let (beginning, rest) = whole.split_at(cut);
    let missing = rest.chars().count() as u64;
    format!("{}\n{}", beginning.replace('\t', "    "), more(missing))
}

/// A name inside a sentence: on one line, and not longer than the sentence can bear.
pub(crate) fn name(name: &str) -> String {
    short(name, NAME)
}

/// The beginning of a text on one line.
pub(crate) fn short(text: &str, most: usize) -> String {
    let line = whole(text.trim()).replace(['\n', '\t'], " ");
    match line.char_indices().nth(most) {
        Some((cut, _)) => format!("{}…", line[..cut].trim_end()),
        None => line,
    }
}

/// Without a shape of its own. Two of that kind are missing, because Persian, Hindi and emoji are wrong without them:
/// U+200C and U+200D.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}' | '\u{180e}' | '\u{200b}'
            | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e007f}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_seen_stays_as_it_is() {
        for text in [
            "cột \"số_tiền\" không tồn tại",
            "cafe\u{301}",
            "列 \"金额\" 不存在",
            "👩\u{200d}💻 🇻🇳 ❤\u{fe0f}",
            "ستون نمی\u{200c}شود",
            "عمود غير موجود",
            "no\u{a0}break",
            "two\n  lines",
        ] {
            assert_eq!(whole(text), text);
            assert_eq!(shown(text), text);
        }
    }

    #[test]
    fn what_cannot_be_seen_says_so() {
        for (text, expected) in [
            ("a\u{200b}b", "a[U+200B]b"),
            ("\u{202e}gnp.exe", "[U+202E]gnp.exe"),
            ("\u{2066}a\u{2069}", "[U+2066]a[U+2069]"),
            ("\u{feff}id", "[U+FEFF]id"),
            ("so\u{ad}tien", "so[U+00AD]tien"),
            ("\u{1b}[31mred", "[U+001B][31mred"),
            ("a\rb", "a[U+000D]b"),
            ("a\u{2028}b", "a[U+2028]b"),
            ("x\u{e0041}", "x[U+E0041]"),
        ] {
            assert_eq!(whole(text), expected);
        }
    }

    #[test]
    fn breaks_and_tabs_keep_their_meaning() {
        assert_eq!(whole("a\r\nb\tc\r\n\n"), "a\nb\tc");
        assert_eq!(shown("a\r\nb\tc"), "a\nb    c");
        assert_eq!(short(" a\r\nb\tc ", 9), "a b c");
    }

    #[test]
    fn a_long_text_shows_its_beginning_and_what_is_missing() {
        let whole_lines = "ộ\n".repeat(MOST_LINES + 50);
        let lines = shown(&whole_lines);
        assert_eq!(lines.matches('ộ').count(), MOST_LINES);
        assert!(
            lines.ends_with(
                "\n100 more characters are not shown. “Copy the error” takes all of it."
            )
        );
        assert_eq!(whole(&whole_lines), whole_lines.trim_end());

        let line = shown(&"🦀".repeat(MOST + 1));
        assert_eq!(line.matches('🦀').count(), MOST);
        assert_eq!(shown(&"🦀".repeat(MOST)).chars().count(), MOST);
    }

    #[test]
    fn a_name_is_short_enough_for_a_sentence() {
        assert_eq!(name("orders"), "orders");
        assert_eq!(name(&"ộ".repeat(NAME)), "ộ".repeat(NAME));
        assert_eq!(name(&"ộ".repeat(NAME + 1)), "ộ".repeat(NAME) + "…");
        assert_eq!(name("a\n\nb"), "a  b");
    }
}
