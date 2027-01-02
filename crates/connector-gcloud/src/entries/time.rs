use tandem_connector_api::Timestamp;

/// When an entry happened, as Google wrote it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SentTime {
    /// With up to nine digits behind the second. To ask Google for what is older, send exactly this.
    pub(crate) text: String,
    pub(crate) moment: Moment,
}

/// Two texts can mean the same moment: `…59.12Z` and `…59.120Z`. So compare these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Moment {
    /// Since 1970, and negative before.
    seconds: i64,
    nanos: u32,
}

impl Moment {
    /// The grid keeps six digits. The last three are dropped and not rounded, or an entry of 23:59:59 could stand in the
    /// next day.
    pub(crate) fn timestamp(self) -> Timestamp {
        Timestamp::from_micros(self.seconds * 1_000_000 + i64::from(self.nanos / 1_000))
    }
}

impl SentTime {
    /// Google always writes `2027-01-01T02:59:59.123456789Z`, with no or up to nine digits behind the second.
    pub(super) fn read(text: String) -> Option<Self> {
        let moment = moment(&text)?;
        Some(Self { text, moment })
    }
}

fn moment(text: &str) -> Option<Moment> {
    let (whole, rest) = text.strip_suffix('Z')?.split_at_checked(19)?;
    let whole = whole.as_bytes();
    let signs = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    if signs.iter().any(|(at, sign)| whole[*at] != *sign) {
        return None;
    }
    let days = days_since_1970(
        number(&whole[..4])?,
        number(&whole[5..7])?,
        number(&whole[8..10])?,
    )?;
    let (hour, minute, second) = (
        number(&whole[11..13])?,
        number(&whole[14..16])?,
        number(&whole[17..])?,
    );
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let nanos = match rest.strip_prefix('.') {
        None if rest.is_empty() => 0,
        Some(digits) if (1..=9).contains(&digits.len()) => {
            let missing = 9 - digits.len() as u32;
            number(digits.as_bytes())? * 10_i64.pow(missing)
        }
        _ => return None,
    };
    Some(Moment {
        seconds: ((days * 24 + hour) * 60 + minute) * 60 + second,
        nanos: nanos.try_into().ok()?,
    })
}

/// At most nine digits come here.
fn number(digits: &[u8]) -> Option<i64> {
    digits.iter().try_fold(0, |number, digit| {
        digit
            .is_ascii_digit()
            .then(|| number * 10 + i64::from(digit - b'0'))
    })
}

fn days_since_1970(year: i64, month: i64, day: i64) -> Option<i64> {
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let february = if is_leap { 29 } else { 28 };
    let months = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let before = usize::try_from(month - 1).ok()?;
    if year < 1 || !(1..=*months.get(before)?).contains(&day) {
        return None;
    }
    let years = year - 1;
    let days = years * 365 + years / 4 - years / 100 + years / 400;
    // So many days lie between the first day of the year 1 and the first of 1970.
    Some(days + months[..before].iter().sum::<i64>() + day - 1 - 719_162)
}
