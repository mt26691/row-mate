use unicode_normalization::char::{decompose_compatible, is_combining_mark};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// Whether nobody sees this character, or sees only a gap or a box: controls, marks without a width, every space but the
/// usual one, letters that are blank, and what is not assigned.
///
/// The only list of them. Where text of a stranger is drawn, `app` writes them out as their number, and a name that
/// Tandem itself stores has none.
pub fn is_hidden(character: char) -> bool {
    use GeneralCategory::{
        Control, Format, LineSeparator, ParagraphSeparator, PrivateUse, SpaceSeparator, Unassigned,
    };
    match character {
        ' '..='~' => false,
        // Letters, signs and accents by their category, and blank all the same.
        '\u{34f}'
        | '\u{115f}'..='\u{1160}'
        | '\u{17b4}'..='\u{17b5}'
        | '\u{180b}'..='\u{180f}'
        | '\u{2800}'
        | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{ffa0}'
        | '\u{e0100}'..='\u{e01ef}' => true,
        _ => matches!(
            character.general_category(),
            Control
                | Format
                | LineSeparator
                | ParagraphSeparator
                | PrivateUse
                | SpaceSeparator
                | Unassigned
        ),
    }
}

/// What a reader takes this character for, one by one: `đ` and the Cyrillic `а` are plain letters, `４` is a digit, `ﬁ` are
/// two letters and so is `ß`, every dash is `-` and every space is a space. Accents and what nobody sees are nothing at all. Case stays,
/// and so does a letter of another script that looks like none of ours.
///
/// For finding things in names and in values, and never for showing them.
pub fn read_as(character: char, mut to: impl FnMut(char)) {
    if character.is_ascii() {
        return to(character);
    }
    if let 'ß' | 'ẞ' = character {
        let letter = if character == 'ß' { 's' } else { 'S' };
        to(letter);
        return to(letter);
    }
    decompose_compatible(character, |part| {
        if let Some(part) = one_read_as(part) {
            to(part);
        }
    });
}

fn one_read_as(part: char) -> Option<char> {
    use GeneralCategory::{DashPunctuation, DecimalNumber, SpaceSeparator};
    if part.is_ascii() {
        return Some(part);
    }
    let category = part.general_category();
    match category {
        SpaceSeparator => return Some(' '),
        DashPunctuation => return Some('-'),
        DecimalNumber => return Some(digit(part)),
        _ if is_hidden(part) || is_combining_mark(part) => return None,
        _ => {}
    }
    Some(match part {
        '\u{2d7}' | '\u{2043}' | '\u{2212}' => '-',
        '\u{2024}' | '\u{3002}' | '\u{ff61}' => '.',
        '\u{2f8}' | '\u{205a}' | '\u{2236}' | '\u{a789}' => ':',
        '\u{2018}'..='\u{201b}' | '\u{2032}' | '\u{2035}' => '\'',
        '\u{201c}'..='\u{201f}' | '«' | '»' => '"',
        'đ' | 'ԁ' => 'd',
        'Đ' => 'D',
        'ł' => 'l',
        'Ł' | '\u{2cd0}' => 'L',
        'ø' | 'о' | 'ο' => 'o',
        'Ø' | 'О' | 'Ο' => 'O',
        'ı' | 'і' | 'ι' => 'i',
        'І' | 'Ι' | 'Ӏ' => 'I',
        'а' | 'α' | 'ɑ' => 'a',
        'А' | 'Α' => 'A',
        'В' | 'Β' => 'B',
        'с' | 'ϲ' => 'c',
        'С' | 'Ϲ' => 'C',
        'е' => 'e',
        'Е' | 'Ε' => 'E',
        'ɡ' => 'g',
        'һ' => 'h',
        'Н' | 'Η' => 'H',
        'ј' => 'j',
        'Ј' => 'J',
        'к' | 'κ' => 'k',
        'К' | 'Κ' => 'K',
        'М' | 'Μ' => 'M',
        'Ν' => 'N',
        'р' | 'ρ' => 'p',
        'Р' | 'Ρ' => 'P',
        'ԛ' => 'q',
        'ѕ' => 's',
        'Ѕ' => 'S',
        'Т' | 'Τ' => 'T',
        'υ' => 'u',
        'ν' | 'ѵ' => 'v',
        'ԝ' => 'w',
        'х' | 'χ' => 'x',
        'Х' | 'Χ' => 'X',
        'у' => 'y',
        'У' | 'Υ' => 'Y',
        'Ζ' => 'Z',
        other => other,
    })
}

/// Unicode keeps the ten digits of a script together and in their order. So the place says which one it is.
fn digit(digit: char) -> char {
    let is_digit = |number: u32| {
        let character = char::from_u32(number);
        character.is_some_and(|it| it.general_category() == GeneralCategory::DecimalNumber)
    };
    let number = u32::from(digit);
    let before = (1..number).take_while(|back| is_digit(number - back));
    u32::try_from(before.count() % 10)
        .ok()
        .and_then(|value| char::from_digit(value, 10))
        .unwrap_or(digit)
}
