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

/// Reads a moment that the server has written itself, in the zone of its session, so that one column has one zone.
/// `None` for everything that is not exactly in the form of its ISO style, such as `infinity` or a time in another
/// style: whoever guessed there could be wrong by months.
pub fn read_moment(text: &str) -> Option<i64> {
    let (moment, before_christ) = match text.strip_suffix(" BC") {
        Some(moment) => (moment, true),
        None => (text, false),
    };
    let (date, time) = moment.split_once(' ')?;
    let (time, offset) = time.split_at(time.find(['+', '-'])?);
    let [year, month, day] = numbers(date, '-')?;
    let year = if before_christ { 1 - year } else { year };
    let (time, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let [hour, minute, second] = numbers(time, ':')?;
    let fraction = match fraction.len() {
        1..=6 => number(fraction)? * 10_i64.pow(6 - fraction.len() as u32),
        _ => return None,
    };
    let days = Day { year, month, day }.since_1970();
    let seconds = days * 24 * 3600 + hour * 3600 + minute * 60 + second;
    // The last years that PostgreSQL knows do not fit.
    let here = seconds.checked_mul(SECOND)?.checked_add(fraction)?;
    let east = seconds_east(offset)?;
    // Written again it has to be the same, or it was another form, or a day such as February 30.
    let exact = written(here, offset) == text;
    exact.then(|| here.checked_sub(east * SECOND)).flatten()
}

/// Of `+07`, `-03:30` or `+07:06:30`.
fn seconds_east(offset: &str) -> Option<i64> {
    let (sign, parts) = offset.split_at_checked(1)?;
    let two = |part: &str| (part.len() == 2).then(|| number(part)).flatten();
    let parts: Vec<_> = parts.split(':').map(two).collect::<Option<_>>()?;
    let seconds = match parts[..] {
        [hours] => hours * 3600,
        [hours, minutes] => hours * 3600 + minutes * 60,
        [hours, minutes, seconds] => hours * 3600 + minutes * 60 + seconds,
        _ => return None,
    };
    Some(if sign == "-" { -seconds } else { seconds })
}

fn numbers(text: &str, between: char) -> Option<[i64; 3]> {
    let mut parts = text.split(between).map(number);
    let all = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(all)
}

/// Only digits, and not more than a year has.
fn number(digits: &str) -> Option<i64> {
    let fits = (1..=7).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit());
    fits.then(|| digits.parse().ok()).flatten()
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

    fn since_1970(&self) -> i64 {
        // January and February belong to the year before, see `of`.
        let year = self.year - i64::from(self.month <= 2);
        let from_march = (self.month + 9) % 12;
        let in_year = (153 * from_march + 2) / 5 + self.day - 1;
        let in_era = year.rem_euclid(400);
        let in_era = in_era * 365 + in_era / 4 - in_era / 100 + in_year;
        year.div_euclid(400) * 146_097 + in_era - 719_468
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

    #[test]
    fn a_moment_of_the_server_is_read_in_any_zone() {
        let same = [
            "2027-01-01 03:17:03.5+00",
            "2027-01-01 10:17:03.5+07",
            "2026-12-31 22:17:03.5-05",
            "2027-01-01 08:47:03.5+05:30",
            "2026-12-31 23:47:03.5-03:30",
        ];
        for text in same {
            let written = read_moment(text).map(moment);
            assert_eq!(written.as_deref(), Some(same[0]), "{text}");
        }
        for text in [
            "0044-03-15 00:00:00+00 BC",
            "0001-12-31 23:59:59.999999+00 BC",
            "1890-06-01 07:06:30+00",
            "2000-02-29 12:00:00+00",
            "19999-02-28 12:00:00.000001+00",
        ] {
            assert_eq!(read_moment(text).map(moment).as_deref(), Some(text));
        }
        // Zones had seconds once.
        let old = read_moment("1890-06-01 14:13:00+07:06:30").map(moment);
        assert_eq!(old.as_deref(), Some("1890-06-01 07:06:30+00"));
    }

    #[test]
    fn what_is_no_such_moment_stays_as_it_is() {
        for text in [
            "",
            "infinity",
            "-infinity",
            "2027-01-01",
            "2027-01-01 03:17:03",
            "2027-02-30 03:17:03+00",
            "2027-01-01 03:17:03.1234567+00",
            "Fri Jan 01 03:17:03 2027 UTC",
            "01/01/2027 03:17:03 +07",
            "294276-12-31 23:59:59.999999+00",
            "2027-01-01 03:17:03+00 ",
            "2027-01-01  03:17:03+00",
            "٢٠٢٧-01-01 03:17:03+00",
            "2027-01-01 03:17:03.50+00",
            "2027-1-1 03:17:03+00",
            "2027-01-01 24:00:00+00",
            "2027-01-01 03:17:03+7",
            "2027-01-01 03:17:03+07:00:00:00",
            "2027-01-01 03:17:03+00 BC BC",
            "0000-01-01 03:17:03+00",
        ] {
            assert_eq!(read_moment(text), None, "{text}");
        }
    }
}
