//! How wide a column is at first: as wide as its header and its first values need, up to a limit.
//!
//! Decided once. Later rows do not change it, or the columns would jump while somebody reads them.

use super::{
    draw::{EDGE, Faces, PADDING},
    table::Column,
    value::{self, Look},
};
use crate::{strings::grid as words, theme::tokens};
use gpui_kit::{Font, Pixels, Window, px};
use std::collections::HashMap;
use tandem_runtime::{ColumnKind, ResultRows};

/// One long text must not push all others out of the window.
const WIDEST_AT_FIRST: Pixels = px(330.);
pub const NARROWEST: Pixels = px(40.);
/// As far as a person can widen a column. Wider than most windows, and a value that is longer would not fit anyway.
pub const WIDEST: Pixels = px(2_000.);
/// What the first look may cost, in values, however many columns there are.
const VALUES: usize = 20_000;
/// The same for one value, in characters.
const CHARACTERS: usize = 60;
/// Widths are added up from single letters here, and a whole line can be a little wider.
const SLACK: Pixels = px(3.);

pub fn decide(
    columns: &[Column],
    rows: Option<(&ResultRows, usize)>,
    faces: &Faces,
    window: &Window,
) -> Vec<Pixels> {
    let mut names = Ruler::new(faces.name.clone(), tokens::size::BODY);
    let mut types = Ruler::new(faces.label.clone(), tokens::size::META);
    let mut values = Ruler::new(faces.value.clone(), tokens::size::BODY);
    let sample = (VALUES / columns.len().max(1)).clamp(10, 100);
    let widest = |(at, column): (usize, &Column)| {
        let mut width = names.measure(&column.name.shown, window);
        width = width.max(types.measure(&column.type_name.shown, window));
        width = width.max(values.measure("0", window) * least(column.kind));
        let (rows, count) = match rows {
            Some((rows, count)) => (Some(rows), count.min(sample)),
            None => (None, 0),
        };
        for row in 0..count {
            let Some(cell) = rows.and_then(|rows| rows.cell(row, at)) else {
                break;
            };
            width = width.max(match value::look(cell, column.kind, CHARACTERS) {
                Look::Null => values.measure(words::NULL, window),
                // The edge of its label comes on top.
                Look::Empty => types.measure(words::EMPTY, window) + PADDING + EDGE * 2.,
                Look::Text(text) => values.measure(&text.shown, window),
            });
            if width >= WIDEST_AT_FIRST {
                break;
            }
        }
        (width + PADDING * 2. + EDGE + SLACK)
            .ceil()
            .clamp(NARROWEST, WIDEST_AT_FIRST)
    };
    columns.iter().enumerate().map(widest).collect()
}

/// For how many letters there is always room. The first ids have two digits and the last ones five, and a text that is
/// short in the first rows is often a little longer further down.
fn least(kind: ColumnKind) -> f32 {
    match kind {
        ColumnKind::Integer | ColumnKind::Number => 8.,
        ColumnKind::Text | ColumnKind::Json | ColumnKind::Binary | ColumnKind::Other => 12.,
        // As long in every row.
        ColumnKind::Boolean
        | ColumnKind::Date
        | ColumnKind::Timestamp
        | ColumnKind::TimestampTz => 0.,
    }
}

/// Adds up the letters of a text. Shaping every line of a first look would take longer than a frame.
struct Ruler {
    font: Font,
    size: Pixels,
    letters: HashMap<char, Pixels>,
}

impl Ruler {
    fn new(font: Font, size: Pixels) -> Self {
        Self {
            font,
            size,
            letters: HashMap::new(),
        }
    }

    fn measure(&mut self, text: &str, window: &Window) -> Pixels {
        let Self {
            font,
            size,
            letters,
        } = self;
        let width = |letter: char| {
            // All digits are drawn as wide as this one, and alone some are narrower.
            let letter = if letter.is_ascii_digit() { '0' } else { letter };
            *letters.entry(letter).or_insert_with(|| {
                let system = window.text_system();
                let font = system.resolve_font(font);
                // Without a glyph here it comes from another font, where a sign of Chinese or an emoji is the widest.
                system
                    .advance(font, *size, letter)
                    .map_or(*size * 1.2, |advance| advance.width)
            })
        };
        text.chars().map(width).fold(px(0.), |all, one| all + one)
    }
}
