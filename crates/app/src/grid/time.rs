//! Dates and times as PostgreSQL writes them in ISO style, from the numbers that the runtime keeps.

use std::fmt::{self, Write};

const SECOND: i64 = 1_000_000;
const DAY: i64 = 24 * 60 * 60 * SECOND;

/// `days` since 1970-01-01.
pub fn date(days: i32) -> String {
    let day = Day::of(days.into());
    format!("{day}{}", day.era())
}

/// Without a time zone. Exactly as stored, in microseconds since 1970-01-01 00:00.
pub fn timestamp(micros: i64) -> String {
    written(micros, "")
}

/// A moment, in UTC. It always says so, because there is no setting yet that could say anything else, and a zone that
/// we took from the machine would be a guess.
pub fn moment(micros: i64) -> String {
    written(micros, "+00")
}

fn written(micros: i64, offset: &str) -> String {
    let day = Day::of(micros.div_euclid(DAY));
    let rest = micros.rem_euclid(DAY);
    let (seconds, fraction) = (rest / SECOND, rest % SECOND);
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let mut text = format!("{day} {hour:02}:{minute:02}:{second:02}");
    if fraction > 0 {
        let digits = format!("{fraction:06}");
        text.push('.');
        text.push_str(digits.trim_end_matches('0'));
    }
    text.push_str(offset);
    text.push_str(day.era());
    text
}

/// A day of the Gregorian calendar, which PostgreSQL uses for all years.
struct Day {
    /// 0 is the year 1 BC.
    year: i64,
    month: i64,
    day: i64,
}

impl Day {
    /// Counts in eras of 400 years, which all have the same number of days, and in years that begin in March, so that
    /// the day of a leap year comes last.
    fn of(since_1970: i64) -> Self {
        const ERA: i64 = 146_097;
        let days = since_1970 + 719_468;
        let in_era = days.rem_euclid(ERA);
        let year = (in_era - in_era / 1_460 + in_era / 36_524 - in_era / 146_096) / 365;
        let in_year = in_era - (365 * year + year / 4 - year / 100);
        let from_march = (5 * in_year + 2) / 153;
        let month = if from_march < 10 {
            from_march + 3
        } else {
            from_march - 9
        };
        Self {
            year: year + days.div_euclid(ERA) * 400 + i64::from(month <= 2),
            month,
            day: in_year - (153 * from_march + 2) / 5 + 1,
        }
    }

    fn era(&self) -> &'static str {
        if self.year > 0 { "" } else { " BC" }
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let year = if self.year > 0 {
            self.year
        } else {
            1 - self.year
        };
        write!(f, "{year:04}")?;
        f.write_char('-')?;
        write!(f, "{:02}-{:02}", self.month, self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each pair was read from PostgreSQL 18, with `SELECT d - date '1970-01-01', d`.
    #[test]
    fn dates_are_written_as_the_server_writes_them() {
        let days = [
            (0, "1970-01-01"),
            (-1, "1969-12-31"),
            (20_819, "2027-01-01"),
            (11_016, "2000-02-29"),
            (11_017, "2000-03-01"),
            (-25_509, "1900-02-28"),
            (-25_508, "1900-03-01"),
            (-719_162, "0001-01-01"),
            (-719_163, "0001-12-31 BC"),
            (-735_160, "0044-03-15 BC"),
            (2_932_897, "10000-01-01"),
            (2_145_042_905, "5874897-12-31"),
            (-2_440_588, "4714-11-24 BC"),
        ];
        for (days, expected) in days {
            assert_eq!(date(days), expected);
        }
    }

    #[test]
    fn a_moment_says_its_offset_and_a_plain_timestamp_has_none() {
        let micros = 1_798_773_423 * SECOND;
        assert_eq!(timestamp(micros), "2027-01-01 03:17:03");
        assert_eq!(moment(micros), "2027-01-01 03:17:03+00");
        assert_eq!(
            moment(-63_517_824_000 * SECOND),
            "0044-03-15 00:00:00+00 BC"
        );
    }

    #[test]
    fn a_fraction_has_as_many_digits_as_it_needs() {
        let at = |micros| timestamp(DAY + micros);
        assert_eq!(at(0), "1970-01-02 00:00:00");
        assert_eq!(at(1), "1970-01-02 00:00:00.000001");
        assert_eq!(at(500_000), "1970-01-02 00:00:00.5");
        assert_eq!(at(120_000), "1970-01-02 00:00:00.12");
        assert_eq!(timestamp(-1), "1969-12-31 23:59:59.999999");
    }
}
