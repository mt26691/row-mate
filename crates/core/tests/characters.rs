//! What a reader takes a character for.
#![cfg(test)]

use tandem_core::read_as;

fn read(text: &str) -> String {
    let mut plain = String::new();
    text.chars()
        .for_each(|character| read_as(character, |plain_one| plain.push(plain_one)));
    plain
}

#[test]
fn letters_digits_and_signs_are_read_as_what_they_look_like() {
    for (text, plain) in [
        ("plain text, 42.", "plain text, 42."),
        ("Điện thoại", "Dien thoai"),
        ("ａ＠ｂ．ｃｏ", "a@b.co"),
        ("４１１１ 𝟒𝟏𝟏𝟏 ٤١١١ ४१११ ೪೧೧೧", "4111 4111 4111 4111 4111"),
        // Two sets of digits that stand right behind each other.
        ("\u{116d4}\u{116d1} \u{116de}\u{116db}", "41 41"),
        ("1\u{2011}2\u{2013}3\u{2212}4", "1-2-3-4"),
        ("1\u{a0}2\u{202f}3\u{1680}4", "1 2 3 4"),
        ("a\u{200b}b\u{ad}c\u{feff}d", "abcd"),
        ("“x” ‘y’", "\"x\" 'y'"),
        ("ﬁ", "fi"),
        ("Straße STRAẞE ſ", "Strasse STRASSE s"),
        ("İIıi", "IIii"),
        ("日本", "日本"),
    ] {
        assert_eq!(read(text), plain, "{text}");
    }
}
