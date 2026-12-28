/*!
The description of a value, which is what CAST gives as a string: (1, 2) over several lines for a list, and {k = v; } for a dictionary.

An NSDictionary puts keys in order if they are strings, and all are here. So only the order of a set isn't known.
*/

use crate::foundation::apple_text::rounded;
use crate::foundation::behavior as b;
use crate::foundation::date::Date;
use crate::foundation::error::PredicateEvaluationError;
use crate::foundation::gofmt;
use crate::foundation::properties::{data_description, old_data_description};
use crate::foundation::set::{in_order, Apart};
use crate::foundation::string_comparison::{self, NSComparisonResult, NSStringCompareOptions};
use crate::foundation::value::Value;
use std::cmp::Ordering;

type R<T> = Result<T, PredicateEvaluationError>;

/// ONE_LINE is how many characters a list or a dictionary has at most on 10.4 to be on one line, with its brackets.
const ONE_LINE: usize = 79;

/// describe gives what CAST to NSString does for a value that isn't nil. The one of a collection can have as many bytes as there is room for: that of a list with the description of a list in it has every backslash twice, so a short format can ask for one that doesn't fit in any memory.
pub(crate) fn describe(value: &Value, version: [u32; 3], room: u64) -> R<String> {
    let mut out = String::new();
    match value {
        Value::Array(_) | Value::Set(_) | Value::Dictionary(_) if b::DESCRIPTION_ON_ONE_LINE.on(version) => old_collection(value, version, 0, room, &mut out)?,
        Value::Array(_) | Value::Set(_) | Value::Dictionary(_) => collection(value, version, 0, room, &mut out)?,
        _ => return scalar(value, version),
    }
    Ok(out)
}

/// of_date is the description of a date, which has the nearest millisecond, so that .9995 is the next second. This one is in UTC, as they are from 10.7.
pub(crate) fn of_date(date: Date, version: [u32; 3]) -> String {
    // what isn't a number has no digits to round, and no text
    let date = if date.is_nan() { date } else { rounded(date) };
    let text = gofmt::date_description(date, b::GREGORIAN_ONLY.on(version));
    if !b::YEARS_BEFORE_1.on(version) || !text.starts_with(['-', '0']) {
        return text;
    }
    let (sign, digits) = text.split_at(usize::from(text.starts_with('-')));
    let (year, rest) = digits.split_at(digits.find('-').unwrap_or(0));
    match year.parse::<u64>() {
        Ok(0) => format!("0001{rest}"),
        Ok(year) if !sign.is_empty() => format!("{:04}{rest}", year + 1),
        _ => text,
    }
}

/// of_data is the description of data.
pub(crate) fn of_data(bytes: &[u8], version: [u32; 3]) -> String {
    if b::DATA_DESCRIPTION.on(version) {
        old_data_description(bytes, b::SPACE_AFTER_DATA.on(version))
    } else {
        data_description(bytes)
    }
}

// scalar is describe for anything but a collection.
fn scalar(value: &Value, version: [u32; 3]) -> R<String> {
    Ok(match value {
        Value::Null => "<null>".into(),
        Value::Bool(b) => String::from(if *b { "1" } else { "0" }),
        Value::Int(i) => i.to_string(),
        Value::Char(c) => c.to_string(),
        Value::Real(f) => gofmt::describe_real(*f),
        Value::Decimal(d) => d.text.clone(),
        Value::String(s) => s.clone(),
        Value::Symbol(s) => s.name(),
        // which is in the time zone of the Mac up to 10.6
        Value::Date(d) if b::DATE_DESCRIPTION.on(version) => of_date(*d, version).replace(" +0000", " GMT"),
        Value::Date(d) => of_date(*d, version),
        Value::Data(bytes) => of_data(bytes, version),
        Value::Opaque(o) => match o.key("description") {
            Some(Value::String(text)) => text.clone(),
            _ => return Err(PredicateEvaluationError::new("cast-impossible", vec![("value", o.name.clone()), ("target", "NSString".into())])),
        },
        Value::Array(_) | Value::Set(_) | Value::Dictionary(_) => unreachable!("a collection"),
    })
}

// collection writes a list, a dictionary or a set from 10.5 on. It is depth levels deep, and what is in it one more. A collection that is indented begins with that too, though it comes after the spaces for the item or the key.
fn collection(value: &Value, version: [u32; 3], depth: usize, room: u64, out: &mut String) -> R<()> {
    let indent = |out: &mut String, depth: usize| out.extend(std::iter::repeat_n("    ", depth));
    indent(out, depth);
    let (open, close, items) = opened(value, version)?;
    out.push_str(open);
    out.push('\n');
    let count = items.len();
    for (at, (key, item)) in items.into_iter().enumerate() {
        indent(out, depth + 1);
        if let Some(key) = key {
            quoted(key, out);
            out.push_str(" = ");
        }
        match item {
            Value::Array(_) | Value::Dictionary(_) => collection(item, version, depth + 1, room, out)?,
            // a set knows how to indent one that is directly in it, which a list and a dictionary don't
            Value::Set(_) if matches!(value, Value::Set(_)) || b::INDENTED_SETS.on(version) => collection(item, version, depth + 1, room, out)?,
            Value::Set(_) => {
                let mut text = String::new();
                collection(item, version, 0, room, &mut text)?;
                other(item, &text, version, out);
            }
            // a set has no quotes around what isn't a string
            _ if matches!(value, Value::Set(_)) && !matches!(item, Value::String(_)) => out.push_str(&scalar(item, version)?),
            _ => other(item, &scalar(item, version)?, version, out),
        }
        out.push_str(match key {
            Some(_) => ";\n",
            None if at + 1 < count => ",\n",
            None => "\n",
        });
        fits(out, room)?;
    }
    indent(out, depth);
    out.push_str(close);
    Ok(())
}

// old_collection writes one as 10.4 does, on one line if that isn't too long. Each one in it decides that for itself.
fn old_collection(value: &Value, version: [u32; 3], depth: usize, room: u64, out: &mut String) -> R<()> {
    if let Some(line) = one_line(value, version)? {
        out.push_str(&line);
        return Ok(());
    }
    let (open, close, items) = opened(value, version)?;
    let count = items.len();
    out.push_str(open);
    for (at, (key, item)) in items.into_iter().enumerate() {
        out.push('\n');
        out.extend(std::iter::repeat_n("    ", depth + 1));
        if let Some(key) = key {
            quoted(key, out);
            out.push_str(" = ");
        }
        match item {
            Value::Array(_) | Value::Set(_) | Value::Dictionary(_) => old_collection(item, version, depth + 1, room, out)?,
            _ => other(item, &scalar(item, version)?, version, out),
        }
        out.push_str(match key {
            Some(_) => "; ",
            None if at + 1 < count => ", ",
            None => "",
        });
        fits(out, room)?;
    }
    out.push('\n');
    out.extend(std::iter::repeat_n("    ", depth));
    out.push_str(close);
    Ok(())
}

// one_line is a collection on one line, or None if that is too long.
fn one_line(value: &Value, version: [u32; 3]) -> R<Option<String>> {
    if let Value::Set(_) = value {
        return Err(PredicateEvaluationError::new("cast-description", Vec::new()));
    }
    let (open, close, items) = opened(value, version)?;
    let count = items.len();
    let mut out = String::from(open);
    for (at, (key, item)) in items.into_iter().enumerate() {
        if let Some(key) = key {
            quoted(key, &mut out);
            out.push_str(" = ");
        }
        match item {
            Value::Array(_) | Value::Set(_) | Value::Dictionary(_) => match one_line(item, version)? {
                Some(line) => out.push_str(&line),
                None => return Ok(None),
            },
            _ => other(item, &scalar(item, version)?, version, &mut out),
        }
        out.push_str(match key {
            Some(_) => "; ",
            None if at + 1 < count => ", ",
            None => "",
        });
        if out.chars().count() + close.len() > ONE_LINE {
            return Ok(None);
        }
    }
    out.push_str(close);
    Ok(Some(out))
}

type Items<'a> = Vec<(Option<&'a str>, &'a Value)>;

// opened is what a collection begins and ends with, and its items, with the keys of a dictionary.
fn opened(value: &Value, version: [u32; 3]) -> R<(&'static str, &'static str, Items<'_>)> {
    Ok(match value {
        Value::Dictionary(members) => {
            let items: Vec<(&String, &Value)> = members.iter().collect();
            let places = in_order(items.len(), &|a, b| compared(items[a].0, items[b].0));
            ("{", "}", places.into_iter().map(|at| (Some(items[at as usize].0.as_str()), items[at as usize].1)).collect())
        }
        Value::Set(set) => {
            let items = set.items(Apart::of(version));
            if items.len() > 1 {
                return Err(PredicateEvaluationError::new("cast-description", Vec::new()));
            }
            ("{(", ")}", items.iter().map(|item| (None, item)).collect())
        }
        Value::Array(items) => ("(", ")", items.iter().map(|item| (None, item)).collect()),
        _ => unreachable!("not a collection"),
    })
}

fn compared(a: &str, b: &str) -> Ordering {
    match string_comparison::compare(a, b, NSStringCompareOptions(0), None) {
        Ok(NSComparisonResult::OrderedAscending) => Ordering::Less,
        Ok(NSComparisonResult::OrderedDescending) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

// other writes an item that isn't a list or a dictionary. Data never has quotes, and up to 10.6 only a string can.
fn other(item: &Value, text: &str, version: [u32; 3], out: &mut String) {
    if matches!(item, Value::Data(_)) || !matches!(item, Value::String(_)) && b::QUOTED_DESCRIPTIONS.on(version) {
        out.push_str(text);
    } else {
        quoted(text, out);
    }
}

// quoted writes a text as a property list has it: in quotes if anything but a letter or a digit of ASCII is in it.
fn quoted(text: &str, out: &mut String) {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return out.push_str(text);
    }
    out.push('"');
    for c in text.chars() {
        let letter = match c {
            '\0' => continue,
            '\u{7}' => 'a',
            '\u{8}' => 'b',
            '\t' => 't',
            '\n' => 'n',
            '\u{b}' => 'v',
            '\u{c}' => 'f',
            '"' | '\\' => c,
            '\0'..='\u{7f}' => {
                out.push(c);
                continue;
            }
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\U{unit:04x}"));
                }
                continue;
            }
        };
        out.extend(['\\', letter]);
    }
    out.push('"');
}

fn fits(out: &str, room: u64) -> R<()> {
    if out.len() as u64 > room {
        return Err(PredicateEvaluationError::new("description-too-large", Vec::new()));
    }
    Ok(())
}
