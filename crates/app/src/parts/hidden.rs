//! Characters that nobody sees, that change what stands around them, or that look exactly like another sign. This is the
//! only list of them.
//!
//! Where text of a stranger is drawn, they are written out as their number. A cell of the grid and the message of a
//! server do not want the same:
//!
//! | | Writes out |
//! | --- | --- |
//! | a cell, `grid::value` | all of them, because a person compares values and copies them into a condition |
//! | a name in a list, [`written_out`] | the [hidden](is_hidden) ones |
//! | a message, `errors::foreign` | the [hidden](is_hidden) ones but those that [a sentence needs](is_needed_in_a_sentence) |

use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// Controls, marks without a width, every space but the usual one, letters that are blank, and what is not assigned,
/// which would be a box.
pub(crate) fn is_hidden(character: char) -> bool {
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

/// Whether it is taken for one of `- , . : '`. With U+2212 in front `-500` is no number, and a search for `-500` does
/// not find it.
///
/// The list is a part of `confusables.txt` of Unicode Technical Standard 39, 18.0, read as the crate `unicode-security`
/// 0.1.4 has it. Left out is what people write on purpose, such as the dash `–` and the quotes `‘ ’ ´`, what is twice as
/// wide, and all letters and signs of an alphabet: the apostrophe of Ukrainian, the stress and the length in a
/// dictionary.
pub(crate) fn passes_for_ascii(character: char) -> bool {
    match character {
        // -
        '\u{2d7}' | '\u{2010}'..='\u{2012}' | '\u{2043}' | '\u{2212}' | '\u{fe58}' | '\u{fe63}' => {
            true
        }
        // ,
        '\u{b8}' | '\u{201a}' | '\u{2e12}' | '\u{fe50}' => true,
        // .
        '\u{2024}' | '\u{fe52}' => true,
        // :
        '\u{2f8}' | '\u{205a}' | '\u{2236}' | '\u{a789}' | '\u{fe55}' => true,
        // '
        '\u{2f4}' | '\u{201b}' | '\u{2032}' | '\u{2035}' => true,
        _ => false,
    }
}

/// Of the hidden ones. Persian, Hindi and emoji are wrong without U+200C and U+200D, emoji also without their
/// variants, and French and Chinese have spaces of their own.
pub(crate) fn is_needed_in_a_sentence(character: char) -> bool {
    matches!(
        character,
        '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}'
    ) || character.general_category() == GeneralCategory::SpaceSeparator
}

/// A name with all of them written out.
pub(crate) fn written_out(name: &str) -> String {
    let mut shown = String::with_capacity(name.len());
    for character in name.chars() {
        match is_hidden(character) {
            true => shown.push_str(&number(character)),
            false => shown.push(character),
        }
    }
    shown
}

/// `U+200B`
pub(crate) fn number(character: char) -> String {
    format!("U+{:04X}", u32::from(character))
}
