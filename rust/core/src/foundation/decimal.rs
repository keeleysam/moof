//! NSDecimalNumber: what CAST to one, `@sum` and `@avg` compute with.

use std::cmp::Ordering;

/// Decimal is an NSDecimalNumber: up to 128 bits of digits, without zeros at their end, and the power of ten they are of. Or it is NaN, with which its exceptions don't end every computation.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct Decimal {
    /// its doubleValue, by which NSPredicate compares and computes. It isn't always the double nearest to the number, as it is rounded again for each power of ten: that of 1e127 is 1.0000000000000006e127.
    pub(crate) double: f64,
    /// its description, which has all of its digits
    pub(crate) text: String,
}

/// Digits is the number of a Decimal, to compute with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Digits {
    negative: bool,
    number: u128,
    power: i32,
}

const POWERS: std::ops::RangeInclusive<i32> = -128..=127;

impl PartialEq for Decimal {
    fn eq(&self, other: &Decimal) -> bool {
        self.text == other.text
    }
}

impl Decimal {
    pub(crate) fn nan() -> Decimal {
        Decimal { double: f64::NAN, text: "NaN".into() }
    }

    // whole is what is written with these digits alone, or None where there is anything else.
    pub(crate) fn whole(digits: &str) -> Option<Decimal> {
        let is_whole = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        is_whole.then(|| Digits::read(false, digits, 0))?.map(Decimal::from)
    }

    pub(crate) fn is_nan(&self) -> bool {
        self.double.is_nan()
    }

    // digits is the number to compute with, or None for NaN.
    pub(crate) fn digits(&self) -> Option<Digits> {
        let (whole, fraction) = self.text.split_once('.').unwrap_or((&self.text, ""));
        let digits = whole.trim_start_matches('-').to_string() + fraction;
        (!self.is_nan()).then(|| Digits::read(self.double < 0.0, &digits, -(fraction.len() as i64)))?
    }

    /// as_i64 is its longLongValue, for which only the low 64 bits of its digits count, so that 1.66666666666666666666 is 0. That of NaN is anything on a Mac, and 0 here.
    pub(crate) fn as_i64(&self) -> i64 {
        self.low_bits(|low, power| match power {
            ..0 => 10i64.checked_pow(power.unsigned_abs()).map_or(0, |by| low as i64 / by) as u64,
            _ => low.wrapping_mul(10u64.wrapping_pow(power as u32)),
        }) as i64
    }

    /// as_u64 is its unsignedLongLongValue, which is made as as_i64 is.
    pub(crate) fn as_u64(&self) -> u64 {
        self.low_bits(|low, power| match power {
            ..0 => 10u64.checked_pow(power.unsigned_abs()).map_or(0, |by| low / by),
            _ => low.wrapping_mul(10u64.wrapping_pow(power as u32)),
        })
    }

    fn low_bits(&self, of: impl Fn(u64, i32) -> u64) -> u64 {
        let Some(digits) = self.digits() else {
            return 0;
        };
        let whole = of(digits.number as u64, digits.power);
        if digits.negative {
            whole.wrapping_neg()
        } else {
            whole
        }
    }

    /// order is the order of two by their digits, where NaN is before any number.
    pub(crate) fn order(&self, other: &Decimal) -> Ordering {
        if self.is_nan() || other.is_nan() {
            return other.is_nan().cmp(&self.is_nan());
        }
        if self.double < 0.0 && other.double < 0.0 {
            // the minus signs are alike, so this is the order without them
            return other.further(self);
        }
        if self.double.min(other.double) < 0.0 {
            return self.double.total_cmp(&other.double);
        }
        self.further(other)
    }

    // further is the order of two of one sign by how far they are from 0. Of two with as many digits before the point, the text has it.
    fn further(&self, other: &Decimal) -> Ordering {
        let point = |d: &Decimal| d.text.bytes().position(|b| b == b'.').unwrap_or(d.text.len());
        point(self).cmp(&point(other)).then_with(|| self.text.cmp(&other.text))
    }
}

impl From<Digits> for Decimal {
    fn from(of: Digits) -> Decimal {
        let Digits { negative, number, power } = of;
        let mut double = (0..8).rev().fold(0.0, |f, i| f * 65536.0 + f64::from((number >> (16 * i)) as u16));
        let mut text = number.to_string();
        if number != 0 {
            for _ in 0..power {
                double *= 10.0;
                text.push('0');
            }
            for _ in power..0 {
                double /= 10.0;
            }
            if power < 0 {
                let after = -power as usize;
                while text.len() <= after {
                    text.insert(0, '0');
                }
                text.insert(text.len() - after, '.');
            }
            // there is no -0
            if negative {
                double = -double;
                text.insert(0, '-');
            }
        }
        Decimal { double, text }
    }
}

impl From<i128> for Digits {
    fn from(whole: i128) -> Digits {
        Digits {
            negative: whole < 0,
            number: whole.unsigned_abs(),
            power: 0,
        }
        .compact()
    }
}

impl Digits {
    pub(crate) const ZERO: Digits = Digits { negative: false, number: 0, power: 0 };

    /// read reads digits as NSDecimalNumber does, which leaves out those that don't fit into 128 bits. None is NaN, for a power of ten that doesn't fit into 8.
    pub(crate) fn read(negative: bool, digits: &str, mut power: i64) -> Option<Digits> {
        let mut number = 0u128;
        for (i, digit) in digits.bytes().enumerate() {
            match number.checked_mul(10).and_then(|n| n.checked_add((digit - b'0').into())) {
                Some(n) => number = n,
                None => {
                    power += (digits.len() - i) as i64;
                    break;
                }
            }
        }
        let power = i32::try_from(power).ok().filter(|power| POWERS.contains(power))?;
        Some(Digits { negative, number, power }.compact())
    }

    /// of_real is the decimalValue of a real, which has the 16 digits of its description. None is NaN, and minus infinity is 0.
    pub(crate) fn of_real(real: f64) -> Option<Digits> {
        if real.fract() == 0.0 && real.abs() < 1e15 {
            return Some(Digits::from(real as i128));
        }
        if !real.is_finite() {
            return (real < 0.0).then_some(Digits::ZERO);
        }
        let written = format!("{:.15e}", real.abs());
        let (digits, power) = written.split_once('e')?;
        // a description has no zeros at the end
        let digits = digits.trim_end_matches('0');
        Digits::read(real < 0.0, &digits.replacen('.', "", 1), power.parse::<i64>().ok()? + 2 - digits.len() as i64)
    }

    fn compact(mut self) -> Digits {
        if self.number == 0 {
            return Digits::ZERO;
        }
        while self.number.is_multiple_of(10) && self.power < *POWERS.end() {
            self.number /= 10;
            self.power += 1;
        }
        self
    }

    /**
    align gives two numbers the smaller power of ten of theirs, as NSDecimalNormalize does. Where the digits of the one with the larger power have no room for that, it gets as many zeros as surely fit, and the other loses digits.
    */
    fn align(self, other: Digits) -> (Digits, Digits) {
        if self.power < other.power {
            let (other, one) = other.align(self);
            return (one, other);
        }
        let apart = (self.power - other.power) as u32;
        if let Some(number) = 10u128.checked_pow(apart).and_then(|by| self.number.checked_mul(by)) {
            return (Digits { number, power: other.power, ..self }, other);
        }
        // in units of 16 bits, each of which has room for 4.8 digits
        let length = (128 - self.number.leading_zeros()).div_ceil(16);
        let zeros = (f64::from(8 - length) * 4.816_479_93) as u32;
        let number = 10u128.checked_pow(apart - zeros).map_or(0, |by| other.number / by);
        if number == 0 {
            return (self, Digits { number, power: self.power, ..other });
        }
        let power = self.power - zeros as i32;
        let filled = Digits {
            number: self.number * 10u128.pow(zeros),
            power,
            ..self
        };
        (filled, Digits { number, power, ..other })
    }

    /// plus adds as NSDecimalAdd does, which cuts off the digits that don't fit. None is NaN.
    pub(crate) fn plus(self, other: Digits) -> Option<Digits> {
        if self.number == 0 {
            return Some(other);
        }
        if other.number == 0 {
            return Some(self);
        }
        let (a, b) = self.align(other);
        let mut sum = a;
        if a.negative != b.negative {
            sum.number = a.number.abs_diff(b.number);
            sum.negative = if a.number > b.number { a.negative } else { b.negative };
        } else if let Some(number) = a.number.checked_add(b.number) {
            sum.number = number;
        } else {
            // a tenth of both, with what their last digits carry
            sum.number = a.number / 10 + b.number / 10 + (a.number % 10 + b.number % 10) / 10;
            sum.power += 1;
            if !POWERS.contains(&sum.power) {
                return None;
            }
        }
        Some(sum.compact())
    }

    /// over divides by a count as NSDecimalDivide does, which cuts off the digits that don't fit. None is an overflow or an underflow.
    pub(crate) fn over(self, count: usize) -> Option<Digits> {
        if self.number == 0 {
            return Some(self);
        }
        let by = Digits::from(count as i128);
        let (mut a, mut b) = (self, by);
        if a.power - b.power >= 19 {
            (a, b) = a.align(b);
            if a.number == 0 || b.number == 0 {
                (a, b) = (self, by);
            }
        }
        let (number, cut) = divided(a.number, b.number);
        let power = a.power - b.power - 38 + cut;
        POWERS.contains(&power).then(|| Digits { number, power, ..self }.compact())
    }
}

// divided is a number with 38 zeros after it divided by another one, and how many digits at the end of that don't fit into 128 bits.
fn divided(number: u128, by: u128) -> (u128, i32) {
    // one digit after the other, as on paper
    let (mut whole, mut rest) = (number / by, number % by);
    for done in 0..38 {
        // the rest is less than the count of a list, but for one that was aligned
        let (digit, next) = match rest.checked_mul(10) {
            Some(rest) => (rest / by, rest % by),
            None => tenfold(rest, by),
        };
        match whole.checked_mul(10).and_then(|n| n.checked_add(digit)) {
            Some(n) => (whole, rest) = (n, next),
            None => return (whole, 38 - done),
        }
    }
    (whole, 0)
}

// tenfold is ten times a number divided by a larger one, and what is left, where ten times it has no room.
fn tenfold(rest: u128, by: u128) -> (u128, u128) {
    let (mut digit, mut left) = (0, 0u128);
    for _ in 0..10 {
        // both are less than by
        if left >= by - rest {
            left -= by - rest;
            digit += 1;
        } else {
            left += rest;
        }
    }
    (digit, left)
}
