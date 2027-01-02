//! What the statement says itself: its constants, and the values of its parameters as far as somebody has told us.
//!
//! Who compares a value from the statement with a JSON text learns whether the two are the same. That is harmless as long
//! as the value has no masked key. So every value is read here as the server keeps it, and one that cannot be read makes
//! the statement not known.

use super::allowed::{NAME, TEXT};
use super::objects::{Masks, Objects};
use crate::tree::{Doubt, Label, Node, Value};

/// What we know of one value before the statement runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Told {
    /// The masked word, if it is a key or has one.
    pub key: Option<usize>,
    /// It can be equal to a value with a masked key, or become one.
    pub is_guess: bool,
    /// It has letters that can mean something else than we think.
    pub is_strange: bool,
}

impl Told {
    fn and(self, other: Self) -> Self {
        Self {
            key: self.key.or(other.key),
            is_guess: self.is_guess || other.is_guess,
            is_strange: self.is_strange || other.is_strange,
        }
    }
}

const TEXT_ARRAY: u32 = 1009;
const VARCHAR_ARRAY: u32 = 1015;
const JSON_ARRAY: u32 = 199;
const JSONB_ARRAY: u32 = 3807;
const JSONB: u32 = 3802;

/// Any length, which then stands before the value.
const VARIES: &str = "-1";

impl Objects {
    /// What a `CONST` says.
    pub(super) fn constant(&self, node: &Node) -> Result<Told, Doubt> {
        let Some(Value::Bytes(bytes)) = node.get(Label::constvalue) else {
            return Ok(Told::default());
        };
        let of_type = node.number(Label::consttype);
        let length = node.need(Label::constlen)?;
        // Of those with a fixed length, only a name has letters.
        let is_fixed = !length.starts_with('-') && of_type != NAME;
        if is_fixed || self.traits_of(of_type).is_simple {
            return Ok(Told::default());
        }
        if length != VARIES {
            return Ok(self.letters(bytes));
        }
        let (length, bytes) = bytes.split_at_checked(4).ok_or(Doubt::Shape)?;
        if int4(length, 0)? as usize != (bytes.len() + 4) * 4 {
            return Err(Doubt::Shape);
        }
        if ![TEXT_ARRAY, VARCHAR_ARRAY, JSON_ARRAY, JSONB_ARRAY].contains(&of_type) {
            return self.of_type(of_type, bytes);
        }
        let (of_type, elements) = elements(bytes)?;
        elements.iter().try_fold(Told::default(), |all, element| {
            Ok(all.and(self.of_type(of_type, element)?))
        })
    }

    /// The value of a parameter, as a text. Nothing if it can mean something that we do not see.
    pub(super) fn given(&self, text: &str, of_type: u32) -> Option<Told> {
        if self.traits_of(of_type).is_simple {
            return Some(Told::default());
        }
        let told = self.letters(text.as_bytes());
        if told.is_strange {
            return None;
        }
        // In a type that is no text, keys and values look the same.
        let is_text = TEXT.contains(&of_type);
        let is_guess = || text.contains('\\') || self.masks.is_anywhere_in(text.as_bytes());
        Some(Told {
            is_guess: told.is_guess || !is_text && is_guess(),
            ..told
        })
    }

    fn of_type(&self, of_type: u32, bytes: &[u8]) -> Result<Told, Doubt> {
        if of_type != JSONB {
            return Ok(self.letters(bytes));
        }
        let mut all = Told::default();
        for (is_key, text) in strings(bytes)? {
            let told = self.letters(text);
            all = all.and(Told {
                // A name that stands in a value is no key, and no text that a key has becomes a value.
                key: told.key.filter(|_| is_key),
                is_guess: if is_key {
                    told.key.is_some()
                } else {
                    told.is_guess
                },
                ..told
            });
        }
        Ok(all)
    }

    fn letters(&self, text: &[u8]) -> Told {
        Told {
            key: self.masks.key_in(text),
            is_guess: can_hold_object(text, &self.masks),
            is_strange: !self.is_utf8() && !text.is_ascii(),
        }
    }
}

/// Whether a text is JSON with a masked key, or turns into it. A backslash can write a letter in another way, or a whole
/// object once the text is cast.
fn can_hold_object(text: &[u8], masks: &Masks) -> bool {
    let has = |letters: &[u8]| text.iter().any(|letter| letters.contains(letter));
    has(b"\\") || has(b"{[") && masks.is_anywhere_in(text)
}

/// The server writes its numbers the way its processor keeps them, and the lowest byte comes first on each that we know.
/// On any other, the length of a constant does not fit.
fn int4(bytes: &[u8], at: usize) -> Result<u32, Doubt> {
    let bytes = at.checked_add(4).and_then(|end| bytes.get(at..end));
    let bytes = bytes.and_then(|bytes| bytes.try_into().ok());
    bytes.map(u32::from_le_bytes).ok_or(Doubt::Shape)
}

fn size(bytes: &[u8], at: usize) -> Result<usize, Doubt> {
    usize::try_from(int4(bytes, at)?).map_err(|_| Doubt::Shape)
}

/// Values begin at a multiple of four, counted from the length before them.
fn aligned(at: usize) -> usize {
    at.next_multiple_of(4)
}

/// The type of the elements of an array, and each of them, without its length. See `array.h` of the server.
fn elements(array: &[u8]) -> Result<(u32, Vec<&[u8]>), Doubt> {
    // The length before the array is not in here any more.
    const LENGTH: usize = 4;
    const MOST_DIMENSIONS: usize = 6;
    let dimensions = size(array, 0)?;
    let (begin, of_type) = (size(array, 4)?, int4(array, 8)?);
    if dimensions > MOST_DIMENSIONS {
        return Err(Doubt::Shape);
    }
    if dimensions == 0 {
        return Ok((of_type, Vec::new()));
    }
    let mut count = 1_usize;
    for dimension in 0..dimensions {
        let length = size(array, 12 + 4 * dimension)?;
        count = count.checked_mul(length).ok_or(Doubt::Shape)?;
    }
    let bitmap = 12 + 8 * dimensions;
    let mut at = match begin {
        0 => bitmap,
        // Some are NULL, and a bit for each says which.
        begin => {
            let bits = array.get(bitmap..).ok_or(Doubt::Shape)?;
            let bits = bits.get(..count.div_ceil(8)).ok_or(Doubt::Shape)?;
            count = (0..count)
                .filter(|at| bits[at / 8] >> (at % 8) & 1 == 1)
                .count();
            begin.checked_sub(LENGTH).ok_or(Doubt::Shape)?
        }
    };
    let mut elements = Vec::new();
    while elements.len() < count {
        at = aligned(at);
        let length = size(array, at)?;
        let end = at.checked_add(length / 4).ok_or(Doubt::Shape)?;
        if length % 4 != 0 || length < 4 * LENGTH {
            return Err(Doubt::Shape);
        }
        elements.push(array.get(at + LENGTH..end).ok_or(Doubt::Shape)?);
        at = end;
    }
    Ok((of_type, elements))
}

/// Every string in a `jsonb`, and whether it is a key. See `jsonb.h` of the server.
fn strings(json: &[u8]) -> Result<Vec<(bool, &[u8])>, Doubt> {
    const COUNT: u32 = 0x0fff_ffff;
    const IS_OBJECT: u32 = 0x2000_0000;
    const IS_ARRAY: u32 = 0x4000_0000;
    /// The entry says where its value ends, and not how long it is.
    const HAS_END: u32 = 0x8000_0000;
    const STRING: u32 = 0;
    const CONTAINER: u32 = 5;

    let mut strings = Vec::new();
    let mut open = vec![json];
    while let Some(container) = open.pop() {
        let head = int4(container, 0)?;
        let is_object = head & IS_OBJECT != 0;
        if is_object == (head & IS_ARRAY != 0) {
            return Err(Doubt::Shape);
        }
        let keys = if is_object {
            (head & COUNT) as usize
        } else {
            0
        };
        let count = (head & COUNT) as usize + keys;
        let values = container.get(4 + 4 * count..).ok_or(Doubt::Shape)?;
        let mut end = 0;
        for entry in 0..count {
            let begin = end;
            let is_key = entry < keys;
            let entry = int4(container, 4 + 4 * entry)?;
            let length = (entry & COUNT) as usize;
            end = if entry & HAS_END == 0 {
                begin + length
            } else {
                length
            };
            let value = values.get(begin..end).ok_or(Doubt::Shape)?;
            match entry >> 28 & 7 {
                STRING => strings.push((is_key, value)),
                _ if is_key => return Err(Doubt::Shape),
                CONTAINER => {
                    let value = value.get(aligned(begin) - begin..);
                    open.push(value.ok_or(Doubt::Shape)?);
                }
                kind if kind > CONTAINER => return Err(Doubt::Shape),
                _ => {}
            }
        }
    }
    Ok(strings)
}
