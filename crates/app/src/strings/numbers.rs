//! How numbers and times are written everywhere.

use std::time::Duration;

/// `3,500`
pub fn count(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// `1 row`, `3,500 rows`
pub fn rows(number: u64) -> String {
    match number {
        1 => "1 row".to_owned(),
        _ => format!("{} rows", count(number)),
    }
}

/// How long something took: `184 ms`, `4.2 s`, `2 min 5 s`.
pub fn took(time: Duration) -> String {
    match time {
        time if time < Duration::from_secs(1) => format!("{} ms", time.as_millis()),
        time => so_far(time),
    }
}

/// How long something has gone on. Without milliseconds, which would only flicker.
pub fn so_far(time: Duration) -> String {
    let tenths = time.as_millis() / 100;
    match time.as_secs() {
        0..60 => format!("{}.{} s", tenths / 10, tenths % 10),
        seconds => format!("{} min {} s", seconds / 60, seconds % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_by_thousands() {
        let written = [0, 1, 999, 1_000, 34_000, 1_234_567].map(rows);
        let expected = [
            "0 rows",
            "1 row",
            "999 rows",
            "1,000 rows",
            "34,000 rows",
            "1,234,567 rows",
        ];
        assert_eq!(written, expected);
    }

    #[test]
    fn a_time_has_the_unit_that_fits() {
        let ms = Duration::from_millis;
        assert_eq!(
            [0, 184, 999].map(|time| took(ms(time))),
            ["0 ms", "184 ms", "999 ms"]
        );
        assert_eq!(
            [1_000, 4_250, 59_999].map(|time| took(ms(time))),
            ["1.0 s", "4.2 s", "59.9 s"]
        );
        assert_eq!(
            [60_000, 3_725_000].map(|time| took(ms(time))),
            ["1 min 0 s", "62 min 5 s"]
        );
        assert_eq!(
            [0, 184, 4_250].map(|time| so_far(ms(time))),
            ["0.0 s", "0.1 s", "4.2 s"]
        );
    }
}
