//! The properties of Foundation's own values that a key path can read on them, such as the length of a string: what KVC's valueForKey: answers for an NSString, NSNumber, NSDate or NSData.

use crate::foundation::gofmt::{date_description, describe_real};
use crate::foundation::value::Value;
use crate::uregex::Set;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::sync::OnceLock;

/// property is a value's property by name, or None when values of its kind have no such property. The keys of a dictionary aren't properties, and a collection has the properties of its items.
#[inline(never)]
pub(crate) fn property(value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::String(s) => string(s, name),
        Value::Bool(_) | Value::Int(_) | Value::Char(_) | Value::Real(_) | Value::Decimal(_) => number(value, name),
        Value::Date(d) => match name {
            "timeIntervalSinceReferenceDate" => Some(Value::Real(d.as_seconds())),
            "timeIntervalSince1970" => Some(Value::Real(d.as_seconds() + 978_307_200.0)),
            "description" => Some(Value::String(date_description(*d, false))),
            _ => None,
        },
        Value::Data(b) => match name {
            "length" => Some(Value::Int(b.len() as i64)),
            "description" => Some(Value::String(data_description(b))),
            "base64Encoding" => Some(Value::String(STANDARD.encode(b))),
            _ => None,
        },
        Value::Symbol(s) => (name == "description").then(|| Value::String(s.name())),
        Value::Null | Value::Array(_) | Value::Dictionary(_) | Value::Set(_) | Value::Opaque(_) => None,
    }
}

// since_10_5 says whether a property of text or a number isn't there on Mac OS X 10.4.
pub(crate) fn since_10_5(value: &Value, name: &str) -> bool {
    match value {
        Value::String(_) => matches!(name, "boolValue" | "integerValue" | "longLongValue"),
        Value::Bool(_) | Value::Int(_) | Value::Char(_) | Value::Real(_) | Value::Decimal(_) => matches!(name, "integerValue" | "unsignedIntegerValue"),
        _ => false,
    }
}

/// since is the release that a property came with, by Apple's headers, where that is after 10.5.
pub(crate) fn since(name: &str) -> [u32; 3] {
    match name {
        "base64Encoding" => [10, 6, 0],
        "stringByRemovingPercentEncoding" => [10, 9, 0],
        _ => [0; 3],
    }
}

fn string(s: &str, name: &str) -> Option<Value> {
    Some(match name {
        "length" => Value::Int(s.encode_utf16().count() as i64),
        "uppercaseString" => Value::String(uppercase(s)),
        "lowercaseString" => Value::String(lowercase(s)),
        "capitalizedString" => Value::String(capitalized(s)),
        "intValue" => Value::Int(leading_integer(s).clamp(i32::MIN.into(), i32::MAX.into())),
        "integerValue" | "longLongValue" => Value::Int(leading_integer(s)),
        "floatValue" => Value::Real((leading_real(s) as f32).into()),
        "doubleValue" => Value::Real(leading_real(s)),
        "boolValue" => Value::Bool(leading_bool(s)),
        "description" => Value::String(s.into()),
        "stringByRemovingPercentEncoding" => without_percents(s).map_or(Value::Null, Value::String),
        _ => return path(s, name),
    })
}

// path is a property that text has as the path of a file. None of them looks at the files.
#[inline(never)]
fn path(s: &str, name: &str) -> Option<Value> {
    Some(match name {
        "lastPathComponent" => Value::String(last_component(s).into()),
        "pathExtension" => Value::String(extension(s, false).into()),
        "stringByDeletingLastPathComponent" => Value::String(match s.trim_end_matches('/').rsplit_once('/') {
            Some(("", _)) => "/".into(),
            Some((before, _)) => single_slashes(before),
            None => if s.starts_with('/') { "/" } else { "" }.into(),
        }),
        "stringByDeletingPathExtension" => Value::String(without_extension(s, extension(s, false))),
        "pathComponents" => {
            let between = s.split('/').filter(|part| !part.is_empty());
            let first = s.starts_with('/').then_some("/");
            let last = (s.len() > 1 && s.ends_with('/')).then_some("/");
            Value::Array(first.into_iter().chain(between).chain(last).map(|part| Value::String(part.into())).collect())
        }
        // KVC finds isAbsolutePath for the key absolutePath
        "isAbsolutePath" | "absolutePath" => Value::Bool(s.starts_with(['/', '~'])),
        _ => return None,
    })
}

// without_extension is a path without the extension that it has, and the dot before it.
fn without_extension(s: &str, extension: &str) -> String {
    let mut path = single_slashes(s);
    if !extension.is_empty() {
        path.truncate(path.len() - extension.len() - 1);
    }
    path
}

/// old_path is a property that a path has up to 10.11, and name is pathExtension or stringByDeletingPathExtension. A dot at the end is an extension to take away there, but isn't if it is all of the last component.
#[inline(never)]
pub(crate) fn old_path(s: &str, name: &str) -> String {
    let extension = extension(s, true);
    if name == "pathExtension" {
        return extension.into();
    }
    match last_component(s) {
        "." => single_slashes(s),
        last if last.ends_with('.') => {
            let mut path = single_slashes(s);
            path.pop();
            path
        }
        _ => without_extension(s, extension),
    }
}

// last_component is what a path has after its last slash, but for slashes at its end.
fn last_component(s: &str) -> &str {
    let path = s.trim_end_matches('/');
    if path.is_empty() && !s.is_empty() {
        return "/";
    }
    path.rsplit('/').next().unwrap_or_default()
}

// extension is what the last component of a path has after its last dot. There is none for .b, ..b and ...b, but one for ....b, and none with a space or a character for the direction of text in it.
//
// old is for up to 10.11, where a space could be in one.
fn extension(s: &str, old: bool) -> &str {
    let is_none = |c: char| !old && c == ' ' || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    match last_component(s).rsplit_once('.') {
        Some((name, extension)) if !matches!(name, "" | "." | "..") && !extension.contains(is_none) => extension,
        _ => "",
    }
}

// single_slashes is a path with one slash for several, and without those at its end.
fn single_slashes(s: &str) -> String {
    let path = s.split('/').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/");
    if s.starts_with('/') {
        format!("/{path}")
    } else {
        path
    }
}

// without_percents is text with the bytes that are written as %41 in it, or None where they aren't UTF-8 or there is another %.
fn without_percents(s: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(s.len());
    let mut parts = s.split('%');
    bytes.extend(parts.next().unwrap_or_default().bytes());
    for part in parts {
        let digit = |at: usize| part.as_bytes().get(at).and_then(|b| char::from(*b).to_digit(16));
        bytes.push((digit(0)? * 16 + digit(1)?) as u8);
        bytes.extend(&part.as_bytes()[2..]);
    }
    String::from_utf8(bytes).ok()
}

fn number(value: &Value, name: &str) -> Option<Value> {
    let (whole, real) = match value {
        Value::Bool(b) => (i64::from(*b), f64::from(u8::from(*b))),
        Value::Int(i) => (*i, *i as f64),
        Value::Char(c) => (i64::from(*c), f64::from(*c)),
        Value::Decimal(d) => (d.as_i64(), d.double),
        // a real outside the range of 64 bits is the nearest number in it, and nan is 0
        _ => crate::foundation::value::num(value).map(|(f, _)| (f as i64, f))?,
    };
    if let Value::Decimal(d) = value {
        // these are made of the nearest number that an int has, and two of them are wider than their names
        let nearest = d.double as i32;
        match name {
            "charValue" => return Some(Value::Char(nearest as i8)),
            "shortValue" | "unsignedCharValue" => return Some(Value::Int((nearest as i16).into())),
            "intValue" | "unsignedShortValue" => return Some(Value::Int(nearest.into())),
            "unsignedIntValue" => return Some(Value::Int((d.double as u32).into())),
            _ => {}
        }
    }
    Some(match name {
        // a number too big for a type keeps its low bits
        "charValue" => Value::Char(whole as i8),
        "unsignedCharValue" => Value::Int((whole as u8).into()),
        "shortValue" => Value::Int((whole as i16).into()),
        "unsignedShortValue" => Value::Int((whole as u16).into()),
        "intValue" => Value::Int((whole as i32).into()),
        "unsignedIntValue" => Value::Int((whole as u32).into()),
        "longValue" | "longLongValue" | "integerValue" => Value::Int(whole),
        "unsignedLongValue" | "unsignedLongLongValue" | "unsignedIntegerValue" => {
            let n = match value {
                Value::Real(f) => low_64_bits(*f),
                Value::Decimal(d) => d.as_u64(),
                _ => whole as u64,
            };
            // a number above the signed range is a real here
            i64::try_from(n).map_or(Value::Real(n as f64), Value::Int)
        }
        "floatValue" => Value::Real((real as f32).into()),
        "doubleValue" => Value::Real(real),
        "boolValue" => Value::Bool(real != 0.0),
        "stringValue" | "description" => Value::String(match value {
            Value::Real(f) => describe_real(*f),
            Value::Decimal(d) => d.text.clone(),
            _ => whole.to_string(),
        }),
        _ => return None,
    })
}

/// old_integer is a property of a number that is an integer, on 10.4. An unsigned one is the signed one of the same size there, and a long has 32 bits.
pub(crate) fn old_integer(value: &Value, name: &str) -> Option<Value> {
    let (whole, int) = match value {
        Value::Int(i) => (*i, *i as i32),
        // a processor from Intel has the lowest number for what is out of range
        Value::Real(f) => {
            let whole = if *f < 9_223_372_036_854_775_808.0 { *f as i64 } else { i64::MIN };
            (whole, i32::try_from(whole).unwrap_or(i32::MIN))
        }
        _ => return None,
    };
    Some(match name {
        "charValue" => Value::Char(int as i8),
        "shortValue" | "unsignedShortValue" => Value::Int((int as i16).into()),
        "intValue" => Value::Int(int.into()),
        "unsignedCharValue" => Value::Int((int as i8).into()),
        "unsignedIntValue" | "longValue" | "unsignedLongValue" => Value::Int((whole as i32).into()),
        "longLongValue" | "unsignedLongLongValue" => Value::Int(whole),
        _ => return None,
    })
}

/// low_64_bits is a real as Foundation makes an unsigned 64-bit number of it: the low half of a 128-bit number whose high half is the real divided by 2^64, rounded down.
fn low_64_bits(f: f64) -> u64 {
    const HALF: f64 = 18_446_744_073_709_551_616.0;
    if f.is_nan() {
        return 0;
    }
    if f.abs() >= HALF * HALF / 2.0 {
        return if f > 0.0 { u64::MAX } else { 0 };
    }
    (f - (f / HALF).floor() * HALF) as u64
}

/// unspaced is a string without the spaces and tabs it begins with. A line break isn't a space here, and U+200B is one, as it was in Unicode 3.
fn unspaced(s: &str) -> &str {
    s.trim_start_matches(|c: char| matches!(c, '\t' | '\u{200b}') || (c.is_whitespace() && !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}')))
}

/// digit is the value of a decimal digit of any script in the basic plane.
fn digit(c: char) -> Option<u8> {
    static SET: OnceLock<Set> = OnceLock::new();
    if c.is_ascii() || c > '\u{ffff}' {
        return c.to_digit(10).map(|d| d as u8);
    }
    let c = u32::from(c);
    let ranges = SET.get_or_init(|| crate::uregex::property("Nd").unwrap_or_default()).ranges();
    // the digits of a script are together, from 0 to 9
    ranges.iter().find(|(first, last)| (*first..=*last).contains(&c)).map(|(first, _)| ((c - first) % 10) as u8)
}

/// signed is whether a string begins with a minus sign, and what comes after its sign.
fn signed(s: &str) -> (bool, &str) {
    match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    }
}

/// leading_integer reads the whole number a string begins with: 12 for " 12.5abc", 0 for "abc", and the nearest number in range for one that is too big.
fn leading_integer(s: &str) -> i64 {
    let (negative, digits) = signed(unspaced(s));
    let mut n: i64 = 0;
    for d in unspaced(digits).chars().map_while(digit).map(i64::from) {
        n = n.saturating_mul(10);
        n = if negative { n.saturating_sub(d) } else { n.saturating_add(d) };
    }
    n
}

/// leading_real reads the decimal number a string begins with, or 0. Unlike a whole number, it has no space after its sign.
pub(crate) fn leading_real(s: &str) -> f64 {
    let (negative, rest) = signed(unspaced(s));
    let mut chars = rest.chars().peekable();
    let mut number = String::from(if negative { "-" } else { "" });
    let digits = |chars: &mut std::iter::Peekable<std::str::Chars>, number: &mut String| {
        let before = number.len();
        while let Some(d) = chars.peek().copied().and_then(digit) {
            number.push(char::from(b'0' + d));
            chars.next();
        }
        number.len() - before
    };
    let mut count = digits(&mut chars, &mut number);
    if chars.next_if_eq(&'.').is_some() {
        number.push('.');
        count += digits(&mut chars, &mut number);
    }
    if count == 0 {
        return 0.0;
    }
    if chars.next_if(|c| matches!(c, 'e' | 'E')).is_some() {
        let before = number.len();
        number.push('e');
        number.extend(chars.next_if(|c| matches!(c, '-' | '+')));
        if digits(&mut chars, &mut number) == 0 {
            number.truncate(before);
        }
    }
    number.parse().unwrap_or(0.0)
}

/// leading_bool is true for a string that begins with Y, y, T or t, or with a number of ASCII digits that isn't 0.
fn leading_bool(s: &str) -> bool {
    let s = unspaced(s);
    s.starts_with(['Y', 'y', 'T', 't']) || signed(s).1.trim_start_matches('0').starts_with(|c| matches!(c, '1'..='9'))
}

/// uppercase is NSString's uppercaseString: full case mapping, so "ß" is "SS".
pub(crate) fn uppercase(s: &str) -> String {
    s.to_uppercase()
}

/// lowercase is NSString's lowercaseString. It is full case mapping, with a rule of its own for a sigma at the end of a word.
pub(crate) fn lowercase(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (at, c) in s.char_indices() {
        push_lowercase(&mut out, s, at, c);
    }
    out
}

fn push_lowercase(out: &mut String, s: &str, at: usize, c: char) {
    if c == 'Σ' && ends_word(&s[..at], &s[at + c.len_utf8()..]) {
        out.push('ς');
    } else {
        out.extend(c.to_lowercase());
    }
}

/// ends_word is whether Foundation takes a sigma between two texts for the last letter of a word. It does as well when only characters that case ignores come before it, but not when nothing does.
fn ends_word(before: &str, after: &str) -> bool {
    let cased = |c: Option<char>| c.map(is_cased);
    !before.is_empty() && cased(before.chars().rev().find(|c| !is_case_ignorable(*c))) != Some(false) && cased(after.chars().find(|c| !is_case_ignorable(*c))) != Some(true)
}

/// capitalized is NSString's capitalizedString: the first letter of each word in title case and the others in lower case. A word begins after a character that is neither a letter with case nor one that case ignores, such as an apostrophe.
fn capitalized(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for (at, c) in s.char_indices() {
        if inside {
            push_lowercase(&mut out, s, at, c);
        } else {
            push_titlecase(&mut out, c);
        }
        if !is_case_ignorable(c) {
            inside = is_cased(c);
        }
    }
    out
}

/// push_titlecase adds a character in title case: its upper case, with only the first letter of several in upper case.
fn push_titlecase(out: &mut String, c: char) {
    match c {
        'Ǆ'..='ǆ' => out.push('ǅ'),
        'Ǉ'..='ǉ' => out.push('ǈ'),
        'Ǌ'..='ǌ' => out.push('ǋ'),
        'Ǳ'..='ǳ' => out.push('ǲ'),
        // Georgian has no title case, though it has capitals
        'ა'..='ჿ' => out.push(c),
        'ŉ' => out.push_str("ʼN"),
        'ᾀ'..='ᾯ' => out.extend(char::from_u32(u32::from(c) | 8)),
        'ᾳ' | 'ᾼ' => out.push('ᾼ'),
        'ῃ' | 'ῌ' => out.push('ῌ'),
        'ῳ' | 'ῼ' => out.push('ῼ'),
        _ => {
            let mut upper = c.to_uppercase();
            out.extend(upper.next());
            for u in upper {
                match u {
                    // an iota written below stays there
                    'Ι' => out.push('\u{345}'),
                    u => out.extend(u.to_lowercase()),
                }
            }
        }
    }
}

/// is_cased is whether a character is a letter in upper, lower or title case.
fn is_cased(c: char) -> bool {
    static SET: OnceLock<Set> = OnceLock::new();
    if c.is_ascii() {
        return c.is_ascii_alphabetic();
    }
    SET.get_or_init(|| crate::uregex::property("LC").unwrap_or_default()).contains(c.into())
}

/// is_case_ignorable is whether Foundation looks past a character to see where a word begins and ends: marks, format characters, modifiers and apostrophes.
fn is_case_ignorable(c: char) -> bool {
    static SET: OnceLock<Set> = OnceLock::new();
    if c.is_ascii() {
        return matches!(c, '\'' | '^' | '`');
    }
    let all = || {
        let mut all = Set::new();
        for name in ["Mn", "Me", "Cf", "Lm", "Sk"] {
            all.union(&crate::uregex::property(name).unwrap_or_default());
        }
        all.add('’'.into());
        all
    };
    SET.get_or_init(all).contains(c.into())
}

/// old_data_description is the description of data up to 10.14: <61626364 65>. With space, a whole word at the end has one after it, as on 10.4.
pub(crate) fn old_data_description(b: &[u8], space: bool) -> String {
    let words: Vec<String> = b.chunks(4).map(|word| word.iter().map(|x| format!("{x:02x}")).collect()).collect();
    let end = if space && !b.is_empty() && b.len().is_multiple_of(4) { " " } else { "" };
    format!("<{}{end}>", words.join(" "))
}

/// data_description is NSData's description, which leaves out the middle of long data.
pub(crate) fn data_description(b: &[u8]) -> String {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let words = |b: &[u8]| b.chunks(4).map(hex).collect::<Vec<_>>().join(" ");
    let bytes = if b.len() > 24 { format!("{} ... {} ", words(&b[..16]), words(&b[b.len() - 8..])) } else { hex(b) };
    format!("{{length = {}, bytes = 0x{bytes}}}", b.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Value {
        Value::String(s.into())
    }

    /*
    The expected answers here are Foundation's own on macOS 27.3. Every character of Unicode and 28,000 random strings and numbers have been compared with it too.
    */
    #[test]
    fn strings_change_case_as_foundation_does() {
        for (s, upper, lower, capital) in [
            ("o'neil ßa ŉa", "O'NEIL SSA ʼNA", "o'neil ßa ŉa", "O'neil Ssa ʼNa"),
            ("@ǆﬃ ﬃ", "@ǄFFI FFI", "@ǆﬃ ﬃ", "@ǅﬃ Ffi"),
            ("ᾳ ᾲ ა", "ΑΙ ᾺΙ Ა", "ᾳ ᾲ ა", "ᾼ Ὰ\u{345} ა"),
            ("1a_b-c", "1A_B-C", "1a_b-c", "1A_B-C"),
            // a sigma ends a word after a letter, or after nothing but characters that case ignores
            ("ΑΣ ΑΣΑ Σ", "ΑΣ ΑΣΑ Σ", "ας ασα σ", "Ας Ασα Σ"),
            ("\u{ad}Σ", "\u{ad}Σ", "\u{ad}ς", "\u{ad}Σ"),
            ("a.Σ ªΣ", "A.Σ ªΣ", "a.σ ªσ", "A.Σ ªΣ"),
        ] {
            assert_eq!(property(&text(s), "uppercaseString"), Some(text(upper)), "{s}");
            assert_eq!(property(&text(s), "lowercaseString"), Some(text(lower)), "{s}");
            assert_eq!(property(&text(s), "capitalizedString"), Some(text(capital)), "{s}");
        }
    }

    #[test]
    fn strings_begin_with_numbers() {
        for (s, whole, real, truth) in [
            (" 12.5abc", 12, 12.5, true),
            ("\t-7", -7, -7.0, true),
            ("\n5", 0, 0.0, false),
            ("\u{2028}5", 0, 0.0, false),
            ("- 5", -5, 0.0, false),
            ("-+5", 0, 0.0, false),
            (".5", 0, 0.5, false),
            (".", 0, 0.0, false),
            ("5.e2", 5, 500.0, true),
            ("5e+", 5, 5.0, true),
            ("0x10", 0, 0.0, false),
            ("inf", 0, 0.0, false),
            ("1e400", 1, f64::INFINITY, true),
            ("99999999999999999999", i64::MAX, 1e20, true),
            ("-9223372036854775809", i64::MIN, -9_223_372_036_854_775_808.0, true),
            ("5٣.٥", 53, 53.5, true),
            ("１２", 12, 12.0, false),
            ("𝟙", 0, 0.0, false),
            ("Yes", 0, 0.0, true),
            ("00Y", 0, 0.0, false),
            ("+Y", 0, 0.0, false),
            ("", 0, 0.0, false),
        ] {
            assert_eq!(property(&text(s), "longLongValue"), Some(Value::Int(whole)), "{s:?}");
            assert_eq!(property(&text(s), "doubleValue"), Some(Value::Real(real)), "{s:?}");
            assert_eq!(property(&text(s), "boolValue"), Some(Value::Bool(truth)), "{s:?}");
        }
        assert_eq!(property(&text("2147483648"), "intValue"), Some(Value::Int(2_147_483_647)));
        assert_eq!(property(&text("0.1"), "floatValue"), Some(Value::Real(0.1f32.into())));
    }

    #[test]
    fn numbers_narrow_as_foundation_does() {
        let real = |f: f64, name: &str| property(&Value::Real(f), name);
        for (f, int, unsigned_int, long, unsigned_long) in [
            (-114.9, -114, 4_294_967_182, -114, Value::Real(18_446_744_073_709_551_616.0)),
            (-0.5, 0, 0, 0, Value::Real(18_446_744_073_709_551_616.0)),
            (1e20, -1, 4_294_967_295, i64::MAX, Value::Int(7_766_279_631_452_241_920)),
            (-1e300, 0, 0, i64::MIN, Value::Int(0)),
            (f64::NAN, 0, 0, 0, Value::Int(0)),
        ] {
            assert_eq!(real(f, "intValue"), Some(Value::Int(int)), "{f}");
            assert_eq!(real(f, "unsignedIntValue"), Some(Value::Int(unsigned_int)), "{f}");
            assert_eq!(real(f, "longValue"), Some(Value::Int(long)), "{f}");
            assert_eq!(real(f, "unsignedLongValue"), Some(unsigned_long), "{f}");
        }
        assert_eq!(property(&Value::Int(300), "charValue"), Some(Value::Char(44)));
        assert_eq!(property(&Value::Int(-1), "unsignedShortValue"), Some(Value::Int(65_535)));
        assert_eq!(real(f64::NAN, "boolValue"), Some(Value::Bool(true)));
        assert_eq!(property(&Value::Bool(true), "stringValue"), Some(text("1")));
    }

    #[test]
    fn data_is_described_without_its_middle() {
        let described = |n: u8| property(&Value::Data((0..n).collect()), "description");
        assert_eq!(described(0), Some(text("{length = 0, bytes = 0x}")));
        assert_eq!(described(24), Some(text("{length = 24, bytes = 0x000102030405060708090a0b0c0d0e0f1011121314151617}")));
        assert_eq!(described(25), Some(text("{length = 25, bytes = 0x00010203 04050607 08090a0b 0c0d0e0f ... 11121314 15161718 }")));
    }

    #[test]
    fn a_value_has_only_the_properties_of_its_kind() {
        assert_eq!(property(&text("5"), "stringValue"), None);
        assert_eq!(property(&text("5"), "Length"), None);
        assert_eq!(property(&Value::Int(5), "length"), None);
        assert_eq!(property(&Value::Dictionary(Default::default()), "description"), None);
    }
}
