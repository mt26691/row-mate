//! Which columns become native Arrow arrays, and when.
//!
//! A number takes less memory than its text and sorts without being read again. But what the human sees and copies has
//! to be the text of the server, so a value is only taken from a text that can be built again from it, to the letter:
//!
//! | Type | Text |
//! | --- | --- |
//! | integers, `oid` | The digits without a zero in front, and `-` before them if it is negative |
//! | `boolean` | `t` or `f` |
//! | `date` | `2026-02-01`, in the years 0001 to 9999 |
//! | `timestamp` | `2026-02-01 10:12:07`, and behind it a fraction such as `.12` if it is not zero |
//!
//! The form alone decides, and never a setting. `DateStyle` can be anything, and a function can change it between two
//! rows, but only its ISO form begins with a year and dashes. `01/02/2026` can be two days and so stays text.
//!
//! `timestamptz` is always text. What it shows depends on the time zone of the session, with an offset that changes
//! from row to row (`+07`, `-04`, `+07:06:30`), and an array of moments has no place for that.

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{
    Array, ArrayRef, BooleanArray, BooleanBufferBuilder, PrimitiveArray, StringArray,
};
use arrow::datatypes::{
    ArrowPrimitiveType, Date32Type, Int16Type, Int32Type, Int64Type, TimestampMicrosecondType,
    UInt32Type,
};

/// A type that has an array of its own.
#[derive(Clone, Copy)]
pub(super) enum Native {
    Boolean,
    Int2,
    Int4,
    Int8,
    Oid,
    Date,
    Timestamp,
}

impl Native {
    /// By the number of the type. `None` for all that are always text.
    pub fn of(type_number: u32) -> Option<Self> {
        Some(match type_number {
            16 => Self::Boolean,
            20 => Self::Int8,
            21 => Self::Int2,
            23 => Self::Int4,
            26 => Self::Oid,
            1082 => Self::Date,
            1114 => Self::Timestamp,
            _ => return None,
        })
    }

    /// All of them in that array, or the texts as they were if a single one has to stay text.
    pub fn read(self, texts: StringArray) -> ArrayRef {
        let read = match self {
            Self::Boolean => booleans(&texts),
            Self::Int2 => numbers::<Int16Type>(&texts, integer),
            Self::Int4 => numbers::<Int32Type>(&texts, integer),
            Self::Int8 => numbers::<Int64Type>(&texts, integer),
            Self::Oid => numbers::<UInt32Type>(&texts, integer),
            Self::Date => numbers::<Date32Type>(&texts, |text| date(text.as_bytes())),
            Self::Timestamp => numbers::<TimestampMicrosecondType>(&texts, timestamp),
        };
        read.unwrap_or_else(|| Arc::new(texts))
    }
}

/// `None` if one of them has to stay text.
fn numbers<T: ArrowPrimitiveType>(
    texts: &StringArray,
    read: impl Fn(&str) -> Option<T::Native>,
) -> Option<ArrayRef> {
    let mut numbers = Vec::with_capacity(texts.len());
    for text in texts {
        numbers.push(match text {
            Some(text) => read(text)?,
            None => T::Native::default(),
        });
    }
    let numbers = PrimitiveArray::<T>::try_new(numbers.into(), texts.nulls().cloned());
    Some(Arc::new(numbers.ok()?))
}

fn booleans(texts: &StringArray) -> Option<ArrayRef> {
    let mut values = BooleanBufferBuilder::new(texts.len());
    for text in texts {
        values.append(match text {
            Some("t") => true,
            Some("f") | None => false,
            Some(_) => return None,
        });
    }
    let values = BooleanArray::new(values.finish(), texts.nulls().cloned());
    Some(Arc::new(values))
}

fn integer<T: FromStr>(text: &str) -> Option<T> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let is_exact = text == "0" || matches!(digits.as_bytes(), [b'1'..=b'9', ..]);
    is_exact.then(|| text.parse().ok())?
}

/// Days since 1970-01-01.
fn date(text: &[u8]) -> Option<i32> {
    let [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] = text else {
        return None;
    };
    let year = 100 * two(*y1, *y2)? + two(*y3, *y4)?;
    let (month, day) = (two(*m1, *m2)?, two(*d1, *d2)?);
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return None,
    };
    if year == 0 || !(1..=last).contains(&day) {
        return None;
    }
    // A year that begins in March has its leap day at the end, and its months begin after (153 m + 2) / 5 days.
    let (year, month) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let leap_days = year / 4 - year / 100 + year / 400;
    Some(365 * year + leap_days + (153 * month + 2) / 5 + day - 1 - TO_1970)
}

/// Days from 0000-03-01 to 1970-01-01.
const TO_1970: i32 = 719_468;

/// Microseconds since 1970-01-01 00:00.
fn timestamp(text: &str) -> Option<i64> {
    let (day, time) = text.as_bytes().split_at_checked(10)?;
    let day = date(day)?;
    let [b' ', h1, h2, b':', m1, m2, b':', s1, s2, fraction @ ..] = time else {
        return None;
    };
    let (hour, minute, second) = (two(*h1, *h2)?, two(*m1, *m2)?, two(*s1, *s2)?);
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let seconds = i64::from(day) * 86_400 + i64::from(hour * 3_600 + minute * 60 + second);
    Some(seconds * 1_000_000 + microseconds(fraction)?)
}

/// Of `.12`, or of nothing.
fn microseconds(fraction: &[u8]) -> Option<i64> {
    let digits = match fraction {
        [] => return Some(0),
        [b'.', .., b'0'] => return None,
        [b'.', digits @ ..] if (1..=6).contains(&digits.len()) => digits,
        _ => return None,
    };
    let mut value = 0;
    for at in 0..6 {
        value = 10 * value + i64::from(digits.get(at).map_or(Some(0), |digit| one(*digit))?);
    }
    Some(value)
}

fn two(tens: u8, ones: u8) -> Option<i32> {
    Some(10 * one(tens)? + one(ones)?)
}

fn one(digit: u8) -> Option<i32> {
    digit.is_ascii_digit().then(|| i32::from(digit - b'0'))
}
