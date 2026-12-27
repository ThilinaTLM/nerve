//! `Date`: ISO output and the part of `Date.parse` that stored data and providers use.

const DAY_MS: i64 = 86_400_000;
/// The range of a JavaScript `Date`, in milliseconds around the epoch.
const MAX_MS: i64 = 8_640_000_000_000_000;

/// `new Date(ms).toISOString()`; `None` where JavaScript throws `RangeError`.
pub fn to_iso_string(ms: i64) -> Option<String> {
    if !(-MAX_MS..=MAX_MS).contains(&ms) {
        return None;
    }
    let (year, month, day) = civil_from_days(ms.div_euclid(DAY_MS));
    let time = ms.rem_euclid(DAY_MS);
    let year = if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else {
        format!("{}{:06}", if year < 0 { '-' } else { '+' }, year.abs())
    };
    Some(format!(
        "{year}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        time / 3_600_000,
        time / 60_000 % 60,
        time / 1000 % 60,
        time % 1000
    ))
}

/// A parsed date. JavaScript reads a date and time without a zone as local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parsed {
    /// Milliseconds since the epoch.
    Utc(i64),
    /// Local wall time, as milliseconds since the epoch as if it were UTC.
    Local(i64),
}

impl Parsed {
    /// Epoch milliseconds, given the local zone's offset east of UTC in minutes.
    pub fn epoch_ms(self, local_offset_minutes: i32) -> i64 {
        match self {
            Parsed::Utc(ms) => ms,
            Parsed::Local(ms) => ms - i64::from(local_offset_minutes) * 60_000,
        }
    }
}

/// `Date.parse(text)` for the ECMAScript date time format (`2026-01-02T03:04:05.678Z`, date
/// only, `+01:00` offsets, a space instead of `T`) and for HTTP and RFC 2822 dates
/// (`Tue, 15 Nov 1994 08:12:31 GMT`). `None` is `NaN`.
///
/// V8 also guesses many other forms; those give `None` here.
pub fn parse(text: &str) -> Option<Parsed> {
    let parsed = parse_iso(text).or_else(|| parse_http(text))?;
    let (Parsed::Utc(ms) | Parsed::Local(ms)) = parsed;
    (-MAX_MS..=MAX_MS).contains(&ms).then_some(parsed)
}

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn eat(&mut self, byte: u8) -> bool {
        let found = self.0.first() == Some(&byte);
        if found {
            self.0 = &self.0[1..];
        }
        found
    }

    fn digits(&mut self, count: usize) -> Option<i64> {
        let head = self.0.get(..count)?;
        if !head.iter().all(u8::is_ascii_digit) {
            return None;
        }
        self.0 = &self.0[count..];
        Some(head.iter().fold(0, |n, b| n * 10 + i64::from(b - b'0')))
    }
}

fn parse_iso(text: &str) -> Option<Parsed> {
    let mut c = Cursor(text.as_bytes());
    let year = if c.eat(b'+') {
        c.digits(6)?
    } else if c.eat(b'-') {
        Some(c.digits(6)?).filter(|&y| y != 0).map(|y| -y)?
    } else {
        c.digits(4)?
    };
    let month = if c.eat(b'-') { c.digits(2)? } else { 1 };
    let day = if month >= 1 && c.eat(b'-') {
        c.digits(2)?
    } else {
        1
    };
    // V8 allows day 31 in every month and carries it over.
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let date = days_from_civil(year, month, day) * DAY_MS;
    if c.0.is_empty() {
        return Some(Parsed::Utc(date));
    }
    if !(c.eat(b'T') || c.eat(b't')) {
        // With a space V8 switches to its own parser, which agrees only for a full date
        // of this millennium and an upper-case `Z`.
        let full = text.len() - c.0.len() == 10 && year >= 1000;
        if !full || !c.eat(b' ') || text.ends_with('z') {
            return None;
        }
    }
    let hour = c.digits(2)?;
    if !c.eat(b':') {
        return None;
    }
    let minute = c.digits(2)?;
    let mut second = 0;
    let mut millis = 0;
    if c.eat(b':') {
        second = c.digits(2)?;
        if c.eat(b'.') {
            let count = c.0.iter().take_while(|b| b.is_ascii_digit()).count();
            if count == 0 {
                return None;
            }
            let fraction = c.0[..count].iter().copied().chain(std::iter::repeat(b'0'));
            millis = fraction
                .take(3)
                .fold(0, |n, b| n * 10 + i64::from(b - b'0'));
            c.0 = &c.0[count..];
        }
    }
    let end_of_day = hour == 24 && minute == 0 && second == 0 && millis == 0;
    if (hour > 23 && !end_of_day) || minute > 59 || second > 59 {
        return None;
    }
    let ms = date + ((hour * 60 + minute) * 60 + second) * 1000 + millis;
    if c.0.is_empty() {
        return Some(Parsed::Local(ms));
    }
    let offset = if c.eat(b'Z') || c.eat(b'z') {
        0
    } else {
        let sign = if c.eat(b'+') {
            1
        } else if c.eat(b'-') {
            -1
        } else {
            return None;
        };
        let hours = c.digits(2)?;
        c.eat(b':');
        let minutes = c.digits(2)?;
        if hours > 23 || minutes > 59 {
            return None;
        }
        sign * (hours * 60 + minutes)
    };
    c.0.is_empty().then_some(Parsed::Utc(ms - offset * 60_000))
}

fn parse_http(text: &str) -> Option<Parsed> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut words = text.split_ascii_whitespace().peekable();
    if words.peek()?.ends_with(',') {
        words.next();
    }
    let number = |word: &str, max_len: usize| {
        (!word.is_empty() && word.len() <= max_len && word.bytes().all(|b| b.is_ascii_digit()))
            .then(|| word.parse::<i64>().ok())
            .flatten()
    };
    let day = number(words.next()?, 2).filter(|d| (1..=31).contains(d))?;
    let name = words.next()?.to_ascii_lowercase();
    let month = MONTHS.iter().position(|&m| m == name)? as i64 + 1;
    let year = words.next().filter(|w| w.len() == 4)?;
    let year = number(year, 4)?;
    let mut time = words.next()?.split(':');
    let hour = number(time.next()?, 2).filter(|&h| h < 24)?;
    let minute = number(time.next()?, 2).filter(|&m| m < 60)?;
    let second = match time.next() {
        Some(word) => number(word, 2).filter(|&s| s < 60)?,
        None => 0,
    };
    let ms =
        days_from_civil(year, month, day) * DAY_MS + ((hour * 60 + minute) * 60 + second) * 1000;
    let parsed = match words.next() {
        None => Parsed::Local(ms),
        Some("GMT" | "UTC" | "UT" | "Z") => Parsed::Utc(ms),
        Some(zone) => {
            let sign = match zone.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let value = number(&zone[1..], 4).filter(|_| zone.len() == 5)?;
            Parsed::Utc(ms - sign * (value / 100 * 60 + value % 100) * 60_000)
        }
    };
    words.next().is_none().then_some(parsed)
}

// Howard Hinnant's algorithms for the proleptic Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * shifted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let shifted = (5 * doy + 2) / 153;
    let day = doy - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}
