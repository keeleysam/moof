/*!
The calls of call_json on NSRegularExpression and the comparison of strings (spec/foundation/wire.md, "Regular expressions and strings").

A string in them can have half of a surrogate pair, which is written as an escape such as \ud83d, in a request and in a response.
*/

use std::fmt::{self, Display, Write};

use serde::de::{Error, Visitor};
use serde::{Deserialize, Deserializer};

use crate::foundation::json_api::{error_json, read_value, Members, Text};
use crate::foundation::range::{AskedRange, FoundationError, NSRange};
use crate::foundation::regular_expression::{escaped, replacement, NSMatchingOptions, NSRegularExpression, NSRegularExpressionOptions, OPERATORS, TEMPLATE_OPERATORS};
use crate::foundation::string_comparison::{compare_utf16, NSStringCompareOptions};

pub(crate) const OPS: [&str; 7] = ["regex_info", "regex_matches", "regex_count", "regex_replace", "regex_replacement", "regex_escape", "string_compare"];

/// Units is a string of a request or a response in UTF-16.
struct Units(Vec<u16>);

impl<'de> Deserialize<'de> for Units {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Units, D::Error> {
        struct Bytes;
        impl Visitor<'_> for Bytes {
            type Value = Units;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a string")
            }

            // serde_json gives a string this way with half of a pair as the three bytes that UTF-8 would have for it
            fn visit_bytes<E: Error>(self, bytes: &[u8]) -> Result<Units, E> {
                if let Ok(text) = std::str::from_utf8(bytes) {
                    return Ok(Units(text.encode_utf16().collect()));
                }
                let mut units = Vec::with_capacity(bytes.len());
                for chunk in bytes.utf8_chunks() {
                    units.extend(chunk.valid().encode_utf16());
                    // such a half is three chunks of a byte, of which the first is 0xed
                    match *chunk.invalid() {
                        [0xed] => units.push(0xd000),
                        [byte] => {
                            let last = units.last_mut().ok_or_else(|| E::custom("invalid UTF-8"))?;
                            *last = if *last == 0xd000 { 0xd000 | u16::from(byte & 0x3f) << 6 } else { *last | u16::from(byte & 0x3f) };
                        }
                        _ => {}
                    }
                }
                Ok(Units(units))
            }
        }
        deserializer.deserialize_bytes(Bytes)
    }
}

impl Display for Units {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Ok(text) = String::from_utf16(&self.0) {
            return Text(&text).fmt(f);
        }
        let write = |f: &mut fmt::Formatter, text: &mut String| {
            let quoted = Text(text).to_string();
            text.clear();
            f.write_str(&quoted[1..quoted.len() - 1])
        };
        let mut text = String::new();
        f.write_char('"')?;
        for c in char::decode_utf16(self.0.iter().copied()) {
            match c {
                Ok(c) => text.push(c),
                Err(half) => {
                    write(f, &mut text)?;
                    write!(f, "\\u{:04x}", half.unpaired_surrogate())?;
                }
            }
        }
        write(f, &mut text)?;
        f.write_char('"')
    }
}

/// Failure is why a call has no answer: a request that can't be read, or what the class or this library refuses.
enum Failure {
    Request(String),
    Refused(FoundationError),
}

impl From<String> for Failure {
    fn from(detail: String) -> Failure {
        Failure::Request(detail)
    }
}

impl From<FoundationError> for Failure {
    fn from(e: FoundationError) -> Failure {
        Failure::Refused(e)
    }
}

// member reads a member of a request, if it is there and isn't null.
fn member<'a, T: Deserialize<'a>>(m: &Members<'a>, name: &str) -> Result<Option<T>, String> {
    m.get(name).filter(|part| part.text != "null").map(|part| read_value(name, part, 1)).transpose()
}

fn string(m: &Members, name: &str) -> Result<Vec<u16>, String> {
    member::<Units>(m, name)?.map(|units| units.0).ok_or_else(|| format!("{name} must be a string"))
}

fn number(m: &Members, name: &str) -> Result<Option<u64>, String> {
    member(m, name)
}

fn read_range(m: &Members) -> Result<Option<AskedRange>, String> {
    Ok(member::<[i128; 2]>(m, "range")?.map(|[location, length]| AskedRange { location, length }))
}

fn read_regex(m: &Members) -> Result<NSRegularExpression, Failure> {
    let options = NSRegularExpressionOptions(number(m, "options")?.unwrap_or(0));
    Ok(NSRegularExpression::with_units(&string(m, "pattern")?, options)?)
}

// pairs writes the ranges of a match as a flat list of locations and lengths.
fn pairs(out: &mut String, ranges: &[NSRange]) {
    out.push('[');
    for (i, range) in ranges.iter().enumerate() {
        let comma = if i > 0 { "," } else { "" };
        let _ = match *range {
            NSRange::NOT_FOUND => write!(out, "{comma}-1,0"),
            NSRange { location, length } => write!(out, "{comma}{location},{length}"),
        };
    }
    out.push(']');
}

// read_pairs reads such a list. A group that took no part has a length of 0, so its location doesn't matter.
fn read_pairs(m: &Members) -> Result<Vec<AskedRange>, String> {
    let flat: Vec<i128> = member(m, "match")?.unwrap_or_default();
    let (pairs, rest) = flat.as_chunks::<2>();
    if pairs.is_empty() || !rest.is_empty() {
        return Err("match must be a list with a location and a length for each group".into());
    }
    Ok(pairs.iter().map(|&[location, length]| AskedRange { location, length }).collect())
}

// read_limit reads the most matches that are wanted. A usize can't have every number that a request can, and no string has that many matches.
fn read_limit(m: &Members) -> Result<usize, String> {
    Ok(number(m, "limit")?.and_then(|most| usize::try_from(most).ok()).unwrap_or(usize::MAX))
}

fn answer(op: &str, request: &str) -> Result<String, Failure> {
    let m = Members::read(request, None)?;
    match op {
        "string_compare" => {
            let options = NSStringCompareOptions(number(&m, "options")?.unwrap_or(0));
            let order = compare_utf16(&string(&m, "a")?, &string(&m, "b")?, options, read_range(&m)?)?;
            Ok(format!(r#"{{"result":{}}}"#, order as i8))
        }
        "regex_escape" => {
            let operators = if member(&m, "template")?.unwrap_or(false) { TEMPLATE_OPERATORS } else { OPERATORS };
            Ok(format!(r#"{{"string":{}}}"#, Units(escaped(&string(&m, "string")?, operators))))
        }
        "regex_info" => {
            let regex = read_regex(&m)?;
            let names: Vec<String> = regex.group_names().map(|(name, number)| format!("{}:{number}", Text(name))).collect();
            Ok(format!(r#"{{"groups":{},"names":{{{}}}}}"#, regex.number_of_capture_groups(), names.join(",")))
        }
        _ => search(op, &m),
    }
}

#[inline(never)]
fn search(op: &str, m: &Members) -> Result<String, Failure> {
    let regex = read_regex(m)?;
    let text = string(m, "string")?;
    if op == "regex_replacement" {
        let offset = member(m, "offset")?.unwrap_or(0);
        let string = replacement(&read_pairs(m)?, &text, offset, &string(m, "template")?)?;
        return Ok(format!(r#"{{"string":{}}}"#, Units(string)));
    }
    let options = NSMatchingOptions(number(m, "matchingOptions")?.unwrap_or(0));
    let range = read_range(m)?;
    match op {
        "regex_matches" => {
            let most = read_limit(m)?;
            let mut out = String::from(r#"{"matches":["#);
            let mut comma = "";
            regex.found(&text, options, range, most, |ranges| {
                out.push_str(comma);
                comma = ",";
                pairs(&mut out, ranges);
            })?;
            out.push_str("]}");
            Ok(out)
        }
        "regex_replace" => {
            let (string, count) = regex.replaced(&text, options, range, &string(m, "template")?)?;
            Ok(format!(r#"{{"string":{},"count":{count}}}"#, Units(string)))
        }
        _ => Ok(format!(r#"{{"count":{}}}"#, regex.search(&text, options, range, usize::MAX, |_| Ok(()))?)),
    }
}

/// call answers one of OPS, or says why its request can't be read.
#[inline(never)]
pub(crate) fn call(op: &str, request: &str) -> Result<String, String> {
    match answer(op, request) {
        Ok(response) => Ok(response),
        Err(Failure::Request(detail)) => Err(detail),
        Err(Failure::Refused(e)) => {
            let phase = match e.code {
                "regex-invalid" => "parse",
                "options-unknown" | "range-outside-string" => "request",
                _ => "evaluate",
            };
            let error = error_json(e.code, &e.message, Some(phase), None);
            let values: Vec<String> = e.values.iter().map(|(name, value)| format!("{}:{}", Text(name), Text(value))).collect();
            Ok(format!(r#"{{"error":{},"values":{{{}}}}}}}"#, &error[..error.len() - 1], values.join(",")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read<T>(request: &str, reader: impl Fn(&Members) -> T) -> T {
        reader(&Members::read(request, None).unwrap())
    }

    // A usize has 32 bits in WebAssembly and 64 here, so what is too large for either has to be read as it is.
    #[test]
    fn numbers_that_a_usize_does_not_have_are_read() {
        for location in [-1, 1 << 31, 1 << 32, i64::MAX.into(), u64::MAX.into(), 1 << 64] {
            for length in [-1, 0, 1 << 32, 1 << 64] {
                let asked = AskedRange { location, length };
                assert_eq!(read(&format!(r#"{{"range":[{location},{length}]}}"#), read_range), Ok(Some(asked)));
                assert_eq!(read(&format!(r#"{{"match":[0,1,{location},{length}]}}"#), read_pairs).unwrap()[1], asked);
                let refused = AskedRange::within(Some(asked), 5).unwrap_err();
                assert_eq!((refused.code, &refused.values[0].1), ("range-outside-string", &location.to_string()));
            }
        }
        assert_eq!(read(r#"{"limit":3}"#, read_limit), Ok(3));
        assert_eq!(read(&format!(r#"{{"limit":{}}}"#, u64::MAX), read_limit), Ok(usize::MAX));
    }
}
