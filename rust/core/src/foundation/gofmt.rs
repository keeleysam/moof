/*
Go's formatting and number parsing, which the messages, the canonical format and the JSON encoding are defined by (spec/README.md and spec/foundation/wire.md): strconv.Quote and QuoteRune, strconv.FormatFloat with 'g' and the shortest precision, encoding/json's numbers and strings, strconv.ParseFloat and ParseInt, and time's RFC 3339 and String forms.
*/

use crate::foundation::date::Date;
use std::sync::OnceLock;

/// is_print is Go's unicode.IsPrint: letters, marks, numbers, punctuation, symbols and the ASCII space.
pub fn is_print(c: char) -> bool {
    if c == ' ' {
        return true;
    }
    if c.is_ascii() {
        return c.is_ascii_graphic();
    }
    static PRINTABLE: OnceLock<crate::uregex::Set> = OnceLock::new();
    let printable = PRINTABLE.get_or_init(|| {
        let mut all = crate::uregex::Set::new();
        for category in ["L", "M", "N", "P", "S"] {
            all.union(&crate::uregex::property(category).unwrap());
        }
        all
    });
    printable.contains(c.into())
}

fn escape_rune(out: &mut String, c: char, quote: char) {
    if c == quote || c == '\\' {
        out.push('\\');
        out.push(c);
        return;
    }
    if is_print(c) {
        out.push(c);
        return;
    }
    match c {
        '\u{7}' => out.push_str("\\a"),
        '\u{8}' => out.push_str("\\b"),
        '\u{c}' => out.push_str("\\f"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\u{b}' => out.push_str("\\v"),
        _ => {
            let n = c as u32;
            if n < 0x20 || n == 0x7f {
                out.push_str(&format!("\\x{n:02x}"));
            } else if n < 0x10000 {
                out.push_str(&format!("\\u{n:04x}"));
            } else {
                out.push_str(&format!("\\U{n:08x}"));
            }
        }
    }
}

/// quote is Go's strconv.Quote.
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        escape_rune(&mut out, c, '"');
    }
    out.push('"');
    out
}

/// quote_rune is Go's strconv.QuoteRune.
pub fn quote_rune(c: char) -> String {
    let mut out = String::from("'");
    escape_rune(&mut out, c, '\'');
    out.push('\'');
    out
}

/// The shortest decimal digits of a finite, non-negative f64 and its decimal point position: value = 0.DIGITS × 10^dp.
fn shortest(f: f64) -> (String, i32) {
    if f == 0.0 {
        return ("0".to_string(), 1);
    }
    let e = format!("{:e}", f);
    let (mant, exp) = e.split_once('e').unwrap();
    let mut digits: String = mant.chars().filter(|c| *c != '.').collect();
    let exp: i32 = exp.parse().unwrap();
    /*
    When the value lies exactly halfway between two shortest forms, as 900719925474099.25 does between ...099.2 and ...099.3, Go's strconv takes the one with the even last digit and Rust's formatter can take the other.

    That only happens when the exact decimal value has one digit more than the shortest form and it is a 5, so the exact value is looked at only for long forms.
    */
    if digits.len() >= 15 {
        let x = format!("{:.60e}", f);
        let (xm, xe) = x.split_once('e').unwrap();
        let xd: String = xm.chars().filter(|c| *c != '.').collect();
        let xd = xd.trim_end_matches('0');
        if xe.parse::<i32>().unwrap() == exp && xd.len() == digits.len() + 1 && xd.ends_with('5') {
            let lower = &xd[..digits.len()];
            let upper = increment(lower);
            let even = if (lower.as_bytes()[lower.len() - 1] - b'0').is_multiple_of(2) {
                lower.to_string()
            } else {
                upper.clone()
            };
            // the even one, if it has the same length and reads back as the same value
            if even.len() == digits.len() && format!("{}.{}e{}", &even[..1], &even[1..], exp).parse::<f64>() == Ok(f) {
                digits = even;
            }
        }
    }
    (digits, exp + 1)
}

// increment adds one to the last digit of a string of digits.
fn increment(d: &str) -> String {
    let mut b = d.as_bytes().to_vec();
    let mut i = b.len();
    while i > 0 {
        i -= 1;
        if b[i] == b'9' {
            b[i] = b'0';
        } else {
            b[i] += 1;
            return String::from_utf8(b).unwrap();
        }
    }
    format!("1{}", String::from_utf8(b).unwrap())
}

fn fmt_e(neg: bool, digits: &str, dp: i32) -> String {
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&digits[..1]);
    if digits.len() > 1 {
        out.push('.');
        out.push_str(&digits[1..]);
    }
    let exp = if digits == "0" { 0 } else { dp - 1 };
    out.push('e');
    out.push(if exp < 0 { '-' } else { '+' });
    let a = exp.unsigned_abs();
    if a < 10 {
        out.push('0');
    }
    out.push_str(&a.to_string());
    out
}

fn fmt_f(neg: bool, digits: &str, dp: i32) -> String {
    let d = digits.as_bytes();
    let nd = d.len() as i32;
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if dp > 0 {
        let m = dp.min(nd);
        out.push_str(&digits[..m as usize]);
        for _ in m..dp {
            out.push('0');
        }
    } else {
        out.push('0');
    }
    let prec = (nd - dp).max(0);
    if prec > 0 {
        out.push('.');
        for i in 0..prec {
            let j = dp + i;
            out.push(if j < 0 || j >= nd { '0' } else { d[j as usize] as char });
        }
    }
    out
}

/// format_g is Go's strconv.FormatFloat(f, 'g', -1, 64), which is also how fmt.Sprint writes a float64.
pub fn format_g(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "+Inf".into() } else { "-Inf".into() };
    }
    let neg = f.is_sign_negative();
    let (digits, dp) = shortest(f.abs());
    let exp = dp - 1;
    // the shortest form uses %e when the exponent is below -4 or at least 6, as in strconv
    if !(-4..6).contains(&exp) {
        return fmt_e(neg, &digits, dp);
    }
    fmt_f(neg, &digits, dp)
}

/// describe_real is NSNumber's description of a real: printf's %.16g (Go's strconv.FormatFloat(f, 'g', 16, 64)), with inf and nan.
pub fn describe_real(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let neg = f.is_sign_negative();
    if f == 0.0 {
        return if neg { "-0".into() } else { "0".into() };
    }
    // 16 significant digits, correctly rounded, without trailing zeros
    let e = format!("{:.15e}", f.abs());
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let digits = mant.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let dp = exp + 1;
    if !(-4..16).contains(&exp) {
        return fmt_e(neg, digits, dp);
    }
    fmt_f(neg, digits, dp)
}

/// format_json_float is how encoding/json writes a finite float64: 'f' from 1e-6 up to 1e21, 'e' outside, with e-07 shortened to e-7.
pub fn format_json_float(f: f64) -> String {
    let neg = f.is_sign_negative();
    let a = f.abs();
    let (digits, dp) = shortest(a);
    if a != 0.0 && !(1e-6..1e21).contains(&a) {
        let mut s = fmt_e(neg, &digits, dp);
        let b = s.as_bytes();
        let n = b.len();
        if n >= 4 && b[n - 4] == b'e' && b[n - 3] == b'-' && b[n - 2] == b'0' {
            s.remove(n - 2);
        }
        return s;
    }
    fmt_f(neg, &digits, dp)
}

/// format_real writes a real for the conformance JSON and the text output: as encoding/json does, with NaN, +Inf and -Inf by name.
pub fn format_real(f: f64) -> String {
    if f.is_nan() || f.is_infinite() {
        return format_g(f);
    }
    format_json_float(f)
}

/// json_string writes a string as encoding/json does, escaping HTML characters too.
pub fn json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' | '>' | '&' => out.push_str(&format!("\\u{:04x}", c as u32)),
            '\u{2028}' | '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// parse_int is Go's strconv.ParseInt(s, 10, 64).
pub fn parse_int(s: &str) -> Option<i64> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

// underscore_ok is Go's rule for underscores in a number: only between digits, or between a base prefix and a digit.
fn underscore_ok(s: &str) -> bool {
    let b = s.strip_prefix(['+', '-']).unwrap_or(s).as_bytes();
    let mut saw = b'^';
    let mut i = 0;
    let mut hex = false;
    if b.len() >= 2 && b[0] == b'0' && matches!(b[1].to_ascii_lowercase(), b'b' | b'o' | b'x') {
        i = 2;
        saw = b'0';
        hex = b[1].eq_ignore_ascii_case(&b'x');
    }
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() || hex && c.is_ascii_hexdigit() {
            saw = b'0';
        } else if c == b'_' {
            if saw != b'0' {
                return false;
            }
            saw = b'_';
        } else {
            if saw == b'_' {
                return false;
            }
            saw = b'!';
        }
        i += 1;
    }
    saw != b'_'
}

/// parse_float is Go's strconv.ParseFloat(s, 64), where a value out of range is ±Inf (Go returns it with an error).
pub fn parse_float(s: &str) -> Option<f64> {
    let (neg, rest) = match s.as_bytes().first() {
        Some(b'+') => (false, &s[1..]),
        Some(b'-') => (true, &s[1..]),
        _ => (false, s),
    };
    let sign = if neg { -1.0 } else { 1.0 };
    let lower = rest.to_ascii_lowercase();
    if lower == "inf" || lower == "infinity" {
        return Some(sign * f64::INFINITY);
    }
    if lower == "nan" && rest.len() == s.len() {
        return Some(f64::NAN);
    }
    if s.contains('_') && !underscore_ok(s) {
        return None;
    }
    let body: String = rest.chars().filter(|c| *c != '_').collect();
    if body.len() >= 2 && body.as_bytes()[0] == b'0' && (body.as_bytes()[1] | 0x20) == b'x' {
        return parse_hex_float(&body[2..]).map(|f| sign * f);
    }
    let b = body.as_bytes();
    let mut i = 0;
    let mut digits = 0;
    let mut int = String::new();
    let mut frac = String::new();
    while i < b.len() && b[i].is_ascii_digit() {
        int.push(b[i] as char);
        i += 1;
        digits += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            frac.push(b[i] as char);
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    let mut exp = String::new();
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            exp.push(b[i] as char);
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            exp.push(b[i] as char);
            i += 1;
        }
        if i == start {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    let text = format!(
        "{}{}.{}e{}",
        if neg { "-" } else { "" },
        if int.is_empty() { "0" } else { &int },
        if frac.is_empty() { "0" } else { &frac },
        if exp.is_empty() { "0" } else { &exp }
    );
    text.parse().ok()
}

// parse_hex_float reads the part after 0x of a Go hexadecimal float: hex digits with an optional point, then a mandatory p exponent.
fn parse_hex_float(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut mant: u64 = 0;
    let mut exp: i64 = 0;
    let mut digits = 0;
    let mut seen_dot = false;
    let mut sticky = false;
    while i < b.len() {
        let c = b[i];
        if c == b'.' && !seen_dot {
            seen_dot = true;
        } else if c.is_ascii_hexdigit() {
            let v = (c as char).to_digit(16).unwrap() as u64;
            digits += 1;
            if mant >> 60 == 0 {
                mant = mant << 4 | v;
                if seen_dot {
                    exp -= 4;
                }
            } else {
                sticky |= v != 0;
                if !seen_dot {
                    exp += 4;
                }
            }
        } else {
            break;
        }
        i += 1;
    }
    if digits == 0 || i >= b.len() || (b[i] | 0x20) != b'p' {
        return None;
    }
    i += 1;
    let mut eneg = false;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        eneg = b[i] == b'-';
        i += 1;
    }
    let start = i;
    let mut e: i64 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        e = (e * 10 + (b[i] - b'0') as i64).min(100_000);
        i += 1;
    }
    if i == start || i != b.len() {
        return None;
    }
    if sticky {
        mant |= 1;
    }
    let exp = exp + if eneg { -e } else { e };
    let mut f = mant as f64;
    let mut k = exp;
    while k > 0 {
        let step = k.min(1000);
        f *= 2f64.powi(step as i32);
        k -= step;
    }
    while k < 0 {
        let step = (-k).min(1000);
        f /= 2f64.powi(step as i32);
        k += step;
    }
    Some(f)
}

const NS: i64 = 1_000_000_000;
// Seconds from the Unix epoch to NSDate's reference date.
const REFERENCE_UNIX: i64 = 978_307_200;
// The dates a text can write: 0000-01-01T00:00:00Z to the last nanosecond of 9999.
pub(crate) const FIRST: Date = Date::new(-63_145_526_400, 0);
pub(crate) const LAST: Date = Date::new(252_423_993_599, NS - 1);

// civil turns days since 1970-01-01 into (year, month, day).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let (m, d) = month_and_day(doe - (365 * yoe + yoe / 4 - yoe / 100));
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// julian is civil in the Julian calendar, which has every fourth year a leap year.
fn julian(days: i64) -> (i64, u32, u32) {
    let z = days + 719_470;
    let cycle = z.rem_euclid(1461);
    let year = (cycle - cycle / 1460) / 365;
    let y = year + z.div_euclid(1461) * 4;
    let (m, d) = month_and_day(cycle - 365 * year);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// month_and_day turns days since the first of March into a month and a day of it.
fn month_and_day(doy: i64) -> (u32, u32) {
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (m, d)
}

// days_from_civil is the inverse of civil.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn parts(date: Date) -> (i64, u32, u32, i64, i64, i64, i64) {
    let secs = date.seconds() + REFERENCE_UNIX;
    let nanos = i64::from(date.nanoseconds());
    let (y, mo, d) = civil(secs.div_euclid(86_400));
    let sod = secs.rem_euclid(86_400);
    (y, mo, d, sod / 3600, sod / 60 % 60, sod % 60, nanos)
}

/// rfc3339 is Go's t.UTC().Format(time.RFC3339), or RFC3339Nano with nano, for a date.
pub fn rfc3339(date: Date, nano: bool) -> String {
    let (y, mo, d, h, mi, s, n) = parts(date);
    let mut out = format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}");
    if nano && n != 0 {
        let f = format!("{n:09}");
        out.push('.');
        out.push_str(f.trim_end_matches('0'));
    }
    out.push('Z');
    out
}

/// time_string is Go's String of a UTC time, as fmt.Sprint writes a date in a collection.
pub fn time_string(date: Date) -> String {
    let (y, mo, d, h, mi, s, n) = parts(date);
    let mut out = format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}");
    if n != 0 {
        let f = format!("{n:09}");
        out.push('.');
        out.push_str(f.trim_end_matches('0'));
    }
    out.push_str(" +0000 UTC");
    out
}

// The day the Gregorian calendar begins with for Foundation, 1582-10-15, in days since 1970-01-01.
const GREGORIAN: i64 = -141_427;

// The first and last dates that NSDate has a description for, in seconds from the reference date.
const DESCRIBED: std::ops::RangeInclusive<i64> = -184_304_880_835_200..=183_881_190_614_400;

/// date_description is NSDate's description, such as 2001-01-01 00:00:00 +0000, which is empty millions of years away. A date before 1582-10-15 is in the Julian calendar, unless gregorian says that the release has only the other one.
pub fn date_description(date: Date, gregorian: bool) -> String {
    if !DESCRIBED.contains(&date.seconds()) || date.is_nan() {
        return String::new();
    }
    let (mut y, mut mo, mut d, h, mi, s, _) = parts(date);
    let days = (date.seconds() + REFERENCE_UNIX).div_euclid(86_400);
    if days < GREGORIAN && !gregorian {
        (y, mo, d) = julian(days);
    }
    let sign = if y < 0 { "-" } else { "" };
    format!("{sign}{:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} +0000", y.abs())
}

/// DateError is why a text gives no date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateError {
    /// it isn't an RFC 3339 time
    Malformed,
    /// its offset takes it out of the years 0000 to 9999
    OutOfRange,
}

impl DateError {
    /// describe says what is wrong with a text that should be an RFC 3339 `what`.
    pub fn describe(self, what: &str) -> String {
        match self {
            DateError::Malformed => format!("not an RFC 3339 {what}"),
            DateError::OutOfRange => format!("outside the dates this library can hold, {} to {}", rfc3339(FIRST, true), rfc3339(LAST, true)),
        }
    }
}

/// parse_rfc3339 reads an RFC 3339 time, such as 2026-01-01T00:00:00Z or 2026-01-01T01:00:00.5+01:00, into a date.
pub fn parse_rfc3339(s: &str) -> Result<Date, DateError> {
    let (seconds, nanos) = split_rfc3339(s).ok_or(DateError::Malformed)?;
    let date = Date::new(seconds, nanos);
    (FIRST..=LAST).contains(&date).then_some(date).ok_or(DateError::OutOfRange)
}

// split_rfc3339 reads an RFC 3339 time into whole seconds since the reference date and the nanoseconds after them.
fn split_rfc3339(s: &str) -> Option<(i64, i64)> {
    let b = s.as_bytes();
    // digits only: no sign, no space
    let digit = |at: usize| b.get(at).map(|b| i64::from(b.wrapping_sub(b'0'))).filter(|d| *d < 10);
    let two = |at: usize| Some(digit(at)? * 10 + digit(at + 1)?);
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || (b[10] | 0x20) != b't' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let (y, mo, d, h, mi, sec) = (two(0)? * 100 + two(2)?, two(5)?, two(8)?, two(11)?, two(14)?, two(17)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let mut i = 19;
    let mut nanos = 0i64;
    if b[i] == b'.' {
        i += 1;
        let start = i;
        let mut one = NS;
        while let Some(d) = digit(i) {
            // no more than nine digits: one of the tenth would be less than a nanosecond
            if one == 1 {
                return None;
            }
            one /= 10;
            nanos += d * one;
            i += 1;
        }
        if i == start {
            return None;
        }
    }
    let offset = match b.get(i..)? {
        b"Z" | b"z" => 0,
        tz if tz.len() == 6 && (tz[0] == b'+' || tz[0] == b'-') && tz[3] == b':' => {
            let (oh, om) = (two(i + 1)?, two(i + 4)?);
            if oh > 23 || om > 59 {
                return None;
            }
            let v = oh * 3600 + om * 60;
            if tz[0] == b'-' {
                -v
            } else {
                v
            }
        }
        _ => return None,
    };
    let days = days_from_civil(y, mo as u32, d as u32);
    let unix = days * 86_400 + h * 3600 + mi * 60 + sec - offset;
    Some((unix - REFERENCE_UNIX, nanos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_like_go() {
        for (f, g, j) in [
            (1e6, "1e+06", "1000000"),
            (123456.0, "123456", "123456"),
            (1234567.0, "1.234567e+06", "1234567"),
            (1e21, "1e+21", "1e+21"),
            (1e20, "1e+20", "100000000000000000000"),
            (1.5e-7, "1.5e-07", "1.5e-7"),
            (0.0001, "0.0001", "0.0001"),
            (0.00001, "1e-05", "0.00001"),
            (-0.0, "-0", "-0"),
            (3.0, "3", "3"),
            (2.5, "2.5", "2.5"),
            (1e100, "1e+100", "1e+100"),
            (250.75, "250.75", "250.75"),
        ] {
            assert_eq!(format_g(f), g, "g {f}");
            assert_eq!(format_json_float(f), j, "json {f}");
        }
    }

    #[test]
    fn parse_float_like_go() {
        for (s, want) in [
            ("inf", Some(f64::INFINITY)),
            ("+inf", Some(f64::INFINITY)),
            ("-Infinity", Some(f64::NEG_INFINITY)),
            ("0x1p-2", Some(0.25)),
            ("0x10", None),
            ("1_000", Some(1000.0)),
            ("0x1_0p0", Some(16.0)),
            ("5.", Some(5.0)),
            (".5", Some(0.5)),
            ("+5", Some(5.0)),
            ("1e5", Some(1e5)),
            ("infx", None),
            ("1e999", Some(f64::INFINITY)),
            ("1e-999", Some(0.0)),
            ("", None),
            (" 5", None),
            ("+nan", None),
        ] {
            assert_eq!(parse_float(s), want, "{s}");
        }
        assert!(parse_float("NaN").unwrap().is_nan());
    }

    #[test]
    fn quotes_like_go() {
        assert_eq!(quote("a\"\\\x01\x7f\u{a0}\u{200b}é😀\u{feff}\u{ad}"), r#""a\"\\\x01\x7f\u00a0\u200bé😀\ufeff\u00ad""#);
        assert_eq!(quote_rune('\''), r"'\''");
        assert_eq!(quote_rune('é'), "'é'");
        assert_eq!(quote_rune('\u{a0}'), r"'\u00a0'");
    }

    #[test]
    fn dates() {
        assert_eq!(rfc3339(Date::from_nanoseconds(0), false), "2001-01-01T00:00:00Z");
        assert_eq!(rfc3339(Date::from_nanoseconds(1_000_000_500), true), "2001-01-01T00:00:01.0000005Z");
        assert_eq!(time_string(Date::from_nanoseconds(1_500_000_000)), "2001-01-01 00:00:01.5 +0000 UTC");
        let t = parse_rfc3339("2026-12-12T15:25:00Z").unwrap();
        assert_eq!(rfc3339(t, true), "2026-12-12T15:25:00Z");
        assert_eq!(parse_rfc3339("2001-01-01T01:00:00.5+01:00"), Ok(Date::from_nanoseconds(500_000_000)));
        assert_eq!(rfc3339(Date::from_nanoseconds(-1), true), "2000-12-31T23:59:59.999999999Z");
    }

    // As macOS 27.3 writes them.
    #[test]
    fn descriptions_before_the_gregorian_calendar() {
        for (seconds, text) in [
            (-184_304_880_835_201, ""),
            (-184_304_880_835_200, "-5838269-09-20 00:00:00 +0000"),
            (-70_000_000_000, "-0218-10-19 19:33:20 +0000"),
            (-63_145_699_201, "-0001-12-31 23:59:59 +0000"),
            (-63_145_526_400, "0000-01-03 00:00:00 +0000"),
            (-63_114_076_800, "0001-01-01 00:00:00 +0000"),
            (-50_000_000_001, "0416-07-24 07:06:39 +0000"),
            (-13_197_600_001, "1582-10-04 23:59:59 +0000"),
            (-13_197_600_000, "1582-10-15 00:00:00 +0000"),
            (63_113_904_000, "4001-01-01 00:00:00 +0000"),
            (183_881_190_614_400, "5828963-12-20 00:00:00 +0000"),
            (183_881_190_614_401, ""),
        ] {
            assert_eq!(date_description(Date::new(seconds, 0), false), text);
        }
    }
}
