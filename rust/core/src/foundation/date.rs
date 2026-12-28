//! Date, the point in time that a predicate compares and computes with.

use crate::foundation::gofmt;
use std::cmp::Ordering;
use std::fmt;

const NS: i64 = 1_000_000_000;
// More seconds than any text of a date can write, and few enough that adding two never overflows.
const LIMIT: i64 = i64::MAX / 4;
// The nanoseconds of a date that is further away than LIMIT or isn't a number, which has the bits of its double as its seconds.
const FAR: u32 = u32::MAX;

/**
A point in time to the nanosecond, counted from NSDate's reference date, 2001-01-01T00:00:00Z.

A text or a request gives one from the years 0000 to 9999. Arithmetic and CAST in a predicate can go past them, to any double, as an NSDate can.
*/
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Date {
    // whole seconds, rounded down, and the nanoseconds after them, so that dates order as these two do
    seconds: i64,
    nanoseconds: u32,
}

impl Date {
    /// from_nanoseconds is the date this many nanoseconds after the reference date.
    pub const fn from_nanoseconds(nanoseconds: i64) -> Date {
        Date::new(nanoseconds.div_euclid(NS), nanoseconds.rem_euclid(NS))
    }

    /// from_rfc3339 reads a date such as 2026-01-01T00:00:00Z or 2026-01-01T01:00:00.5+01:00, or gives None for another text or a date outside the years 0000 to 9999.
    pub fn from_rfc3339(text: &str) -> Option<Date> {
        gofmt::parse_rfc3339(text).ok()
    }

    // new takes nanoseconds from 0 up to a second.
    pub(crate) const fn new(seconds: i64, nanoseconds: i64) -> Date {
        Date {
            seconds,
            nanoseconds: nanoseconds as u32,
        }
    }

    // has_text says whether a text can write the date, which is from the years 0000 to 9999.
    pub(crate) fn has_text(self) -> bool {
        (gofmt::FIRST..=gofmt::LAST).contains(&self)
    }

    // is_nan says whether the date isn't a number, which only a CAST or arithmetic makes.
    pub(crate) fn is_nan(self) -> bool {
        self.as_seconds().is_nan()
    }

    /// seconds is the whole seconds from the reference date, rounded down. It is no further from 0 than 2^61, and 0 for a date that isn't a number, where as_seconds has what it is.
    pub fn seconds(self) -> i64 {
        match self.nanoseconds {
            FAR => (self.as_seconds() as i64).clamp(-LIMIT, LIMIT),
            _ => self.seconds,
        }
    }

    /// nanoseconds is what follows the whole seconds, less than a second.
    pub const fn nanoseconds(self) -> u32 {
        match self.nanoseconds {
            FAR => 0,
            n => n,
        }
    }

    /**
    as_seconds is the seconds from the reference date as a double, which is all that an NSDate holds: a tenth of a microsecond, about, for a date of today.

    Predicates compare dates and compute with them by it, so that an answer is NSDate's down to the last bit.
    */
    pub fn as_seconds(self) -> f64 {
        if self.nanoseconds == FAR {
            return f64::from_bits(self.seconds as u64);
        }
        // so many nanoseconds are a double, whose quotient is the one nearest to the date
        if self.seconds.abs() < 9_000_000 {
            return (self.seconds * NS + i64::from(self.nanoseconds)) as f64 / 1e9;
        }
        // both parts of one sign, so that a date just before the reference date keeps its digits
        if self.seconds < 0 && self.nanoseconds > 0 {
            (self.seconds + 1) as f64 + (i64::from(self.nanoseconds) - NS) as f64 / 1e9
        } else {
            self.seconds as f64 + f64::from(self.nanoseconds) / 1e9
        }
    }

    // from_seconds is the date nearest to seconds from the reference date.
    pub(crate) fn from_seconds(seconds: f64) -> Date {
        let whole = seconds.floor();
        if seconds.is_nan() || whole.abs() > LIMIT as f64 {
            // one NaN is as another
            let seconds = if seconds.is_nan() { f64::NAN } else { seconds };
            return Date {
                seconds: seconds.to_bits() as i64,
                nanoseconds: FAR,
            };
        }
        let nanoseconds = ((seconds - whole) * 1e9).round() as i64;
        Date::new(whole as i64 + nanoseconds / NS, nanoseconds % NS)
    }

    // plus_seconds adds seconds as NSDate does.
    pub(crate) fn plus_seconds(self, seconds: f64) -> Date {
        Date::from_seconds(self.as_seconds() + seconds)
    }
}

impl Ord for Date {
    // Dates order as their seconds and nanoseconds do, and one that isn't a number is after all others.
    fn cmp(&self, other: &Date) -> Ordering {
        if self.nanoseconds == FAR || other.nanoseconds == FAR {
            return self.as_seconds().total_cmp(&other.as_seconds());
        }
        (self.seconds, self.nanoseconds).cmp(&(other.seconds, other.nanoseconds))
    }
}

impl PartialOrd for Date {
    fn partial_cmp(&self, other: &Date) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Date {
    /// fmt writes the date as spec/foundation/wire.md does, such as 2001-01-01T00:00:00.5Z.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&gofmt::rfc3339(*self, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_and_subtracts() {
        let zero = Date::from_nanoseconds(0);
        for (f, seconds, nanoseconds) in [
            (1.5, 1, 500_000_000),
            (-1.5, -2, 500_000_000),
            (5.3, 5, 300_000_000),
            (-1e-9, -1, 999_999_999),
            (63_113_904_000.0, 63_113_904_000, 0),
            (63_113_904_000.5, 63_113_904_000, 500_000_000),
            (-63_113_904_000.5, -63_113_904_001, 500_000_000),
            (1e18, 1_000_000_000_000_000_000, 0),
            (1e300, LIMIT, 0),
            (-1e19, -LIMIT, 0),
            (f64::INFINITY, LIMIT, 0),
            (f64::NEG_INFINITY, -LIMIT, 0),
            (f64::NAN, 0, 0),
        ] {
            let d = zero.plus_seconds(f);
            assert_eq!((d.seconds(), d.nanoseconds()), (seconds, nanoseconds), "{f}");
            assert_eq!(d.as_seconds().to_bits(), f.to_bits());
            assert!(d.to_string().ends_with('Z') && gofmt::date_description(d, false).is_empty() == (f.abs() > 1e15 || f.is_nan()));
        }
        let ordered = [f64::NEG_INFINITY, -1e300, -1e19, -1e18, 0.0, 1e18, 3e18, f64::INFINITY, f64::NAN].map(Date::from_seconds);
        assert!(ordered.is_sorted() && ordered.windows(2).all(|w| w[0] != w[1]));
        assert_eq!(Date::from_seconds(-f64::NAN), Date::from_seconds(f64::NAN));
        // the furthest dates can be added to, subtracted and written
        let (first, last) = (zero.plus_seconds(f64::NEG_INFINITY), zero.plus_seconds(f64::INFINITY));
        assert_eq!(last.plus_seconds(f64::INFINITY), last);
        assert!(first < zero && zero < last && last.as_seconds() - first.as_seconds() > 1e18);
        assert!(first.to_string().ends_with('Z') && last.to_string().ends_with('Z'));
    }
    // A double of a date in this century is rounded to about 119 nanoseconds, more than a text of a date tells.
    #[test]
    fn computes_as_nsdate() {
        for i in 0..2000 {
            let time = 757_382_400.0 + f64::from(i) * 12_345.678_9;
            let date = Date::from_seconds(time);
            assert_eq!(date.as_seconds(), time);
            assert_eq!(Date::from_rfc3339(&date.to_string()), Some(date));
            assert_eq!(date.plus_seconds(0.1), Date::from_seconds(time + 0.1));
        }
    }
}
