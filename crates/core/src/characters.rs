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
