//! The values a predicate reads and computes, with the same distinctions as NSNumber: whole numbers are integers (7, a JSON 501) and numbers written as reals stay reals (7.0, 1.5E-3), so 7 / 2 is 3 and 7.0 / 2 is 3.5.

use crate::foundation::date::Date;
pub use crate::foundation::decimal::Decimal;
use crate::foundation::error::WireError;
use crate::foundation::gofmt;
use crate::foundation::set::{Apart, Set};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value as J;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A value a predicate reads or computes.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    String(String),
    Date(Date),
    Data(Vec<u8>),
    Array(Vec<Value>),
    Dictionary(BTreeMap<String, Value>),
    Set(Set),
    /// an object that only the caller can read, which a request in the wire form can have in its object and variables
    Opaque(Arc<Opaque>),
    /// what the words first, last and size are to NSPredicate on their own. Only evaluating has one: no object, variable or result does.
    #[doc(hidden)]
    Symbol(Symbol),
    /// an NSDecimalNumber, which CAST, `@sum` and `@avg` make. It compares and computes as its double and keeps its digits as a string. Only evaluating has one: a value that leaves it has the double.
    #[doc(hidden)]
    Decimal(Box<Decimal>),
    /// the number that `charValue` gives. It is the type that NSNumber has for a boolean too, so what takes no boolean doesn't take it. Only evaluating has one: a value that leaves it is an integer.
    #[doc(hidden)]
    Char(i8),
}

/// Opaque is an object that only the caller can read, as spec/foundation/wire.md has it. It is equal to one with the same id alone.
#[derive(Clone, Debug)]
pub struct Opaque {
    // the name of its type, for messages
    pub(crate) name: String,
    pub(crate) id: i64,
    // all that the request has of it
    members: BTreeMap<String, Value>,
}

/// Symbol is FIRST, LAST or SIZE, with the letters that it is written in. NSPredicate has an object for each that is equal only to itself.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct Symbol(pub(crate) String);

impl Symbol {
    /// name is what NSPredicate calls it.
    pub(crate) fn name(&self) -> String {
        self.0.to_ascii_uppercase()
    }
}

impl PartialEq for Symbol {
    fn eq(&self, other: &Symbol) -> bool {
        self.0.eq_ignore_ascii_case(&other.0)
    }
}

impl Value {
    /// from_wire reads a value's JSON as spec/foundation/wire.md encodes it, for a constant: one that can be anywhere, so not an opaque value.
    pub fn from_wire(j: &J) -> Result<Value, WireError> {
        Value::read(j, false)
    }

    // given_from_wire is from_wire for an object or a variable, where a value can be opaque.
    pub(crate) fn given_from_wire(j: &J) -> Result<Value, WireError> {
        Value::read(j, true)
    }

    fn read(j: &J, opaque: bool) -> Result<Value, WireError> {
        let bad = |what: &str| Err(WireError { message: format!("{what}: {j}") });
        Ok(match j {
            J::Null => Value::Null,
            J::Bool(b) => Value::Bool(*b),
            J::Number(n) => match n.as_i64() {
                Some(i) => Value::Int(i),
                _ => return bad("a number must be a signed 64-bit integer, with a real written as {\"real\": \"1.5\"}"),
            },
            J::String(s) => Value::String(s.clone()),
            J::Array(a) => Value::Array(Value::read_items(a, opaque)?),
            J::Object(o) => {
                let (Some((tag, v)), 1) = (o.iter().next(), o.len()) else {
                    return bad("an object must have exactly one key");
                };
                match (tag.as_str(), v) {
                    ("real", J::String(s)) => match read_real(s) {
                        Some(f) => Value::Real(f),
                        None => return bad("not a real"),
                    },
                    ("date", J::String(s)) => match gofmt::parse_rfc3339(s) {
                        Ok(d) => Value::Date(d),
                        Err(e) => return bad(&e.describe("date")),
                    },
                    ("data", J::String(s)) => match STANDARD.decode(s) {
                        Ok(b) => Value::Data(b),
                        Err(_) => return bad("not base64"),
                    },
                    ("dictionary", J::Object(m)) => Value::Dictionary(Value::read_members(m, opaque)?),
                    ("set", J::Array(a)) => Value::Set(Set::of(Value::read_items(a, opaque)?)),
                    ("opaque", _) if !opaque => return bad("an opaque value outside of an object and variables"),
                    ("opaque", J::Object(m)) => match Opaque::of_members(Value::read_members(m, true)?) {
                        Some(o) => Value::Opaque(Arc::new(o)),
                        None => return bad("not an opaque value"),
                    },
                    _ => return bad("not a real, date, data, dictionary or set"),
                }
            }
        })
    }

    fn read_items(a: &[J], opaque: bool) -> Result<Vec<Value>, WireError> {
        // at its own size: collecting results grows a vector past it, and remembered predicates hold these
        let mut items = Vec::with_capacity(a.len());
        for item in a {
            items.push(Value::read(item, opaque)?);
        }
        Ok(items)
    }

    fn read_members(m: &serde_json::Map<String, J>, opaque: bool) -> Result<BTreeMap<String, Value>, WireError> {
        Ok(members(m.iter().map(|(k, v)| Ok((k.clone(), Value::read(v, opaque)?))).collect::<Result<_, WireError>>()?))
    }

    /// to_wire writes a value's JSON as spec/foundation/wire.md encodes it.
    pub fn to_wire(&self) -> J {
        match self {
            Value::Null => J::Null,
            Value::Bool(b) => J::Bool(*b),
            Value::Int(i) => J::from(*i),
            Value::Real(f) => tagged("real", J::String(gofmt::format_real(*f))),
            Value::String(s) => J::String(s.clone()),
            Value::Date(d) => tagged("date", J::String(gofmt::rfc3339(*d, true))),
            Value::Data(b) => tagged("data", J::String(STANDARD.encode(b))),
            Value::Array(a) => J::Array(a.iter().map(Value::to_wire).collect()),
            Value::Set(s) => tagged("set", J::Array(s.all().iter().map(Value::to_wire).collect())),
            Value::Dictionary(m) => tagged("dictionary", object(m.iter().map(|(k, v)| (k.clone(), v.to_wire())))),
            // as much of it as the caller needs to know it again
            Value::Opaque(o) => {
                let mut members = serde_json::Map::new();
                for member in ["name", "id", "instance"] {
                    if let Some(v) = o.members.get(member) {
                        members.insert(member.into(), v.to_wire());
                    }
                }
                tagged("opaque", J::Object(members))
            }
            // these two only an observer is given
            Value::Symbol(s) => J::String(s.name()),
            Value::Decimal(d) => Value::Real(d.double).to_wire(),
            Value::Char(c) => J::from(*c),
        }
    }

    // plain is a value as one outside of evaluating has it, with a real for each decimal and the items that a set has on the release.
    pub(crate) fn plain(self, apart: Apart) -> Value {
        match self {
            Value::Decimal(d) => Value::Real(d.double),
            Value::Char(c) => Value::Int(c.into()),
            Value::Array(items) => Value::Array(items.into_iter().map(|v| v.plain(apart)).collect()),
            Value::Dictionary(items) => Value::Dictionary(members(items.into_iter().map(|(k, v)| (k, v.plain(apart))).collect())),
            Value::Set(s) => Value::Set(Set::of(s.into_items(apart).into_iter().map(|v| v.plain(apart)).collect())),
            v => v,
        }
    }

    // symbol is the first symbol in a value.
    pub(crate) fn symbol(&self) -> Option<&Symbol> {
        match self {
            Value::Symbol(s) => Some(s),
            Value::Array(items) => items.iter().find_map(Value::symbol),
            _ => None,
        }
    }

    // has_text says whether the wire format can write the value, as it can but for some dates.
    pub(crate) fn has_text(&self) -> bool {
        match self {
            Value::Date(d) => d.has_text(),
            Value::Array(items) => items.iter().all(Value::has_text),
            Value::Dictionary(items) => items.values().all(Value::has_text),
            Value::Set(s) => s.all().iter().all(Value::has_text),
            _ => true,
        }
    }

    /// type_name is how messages name the kind of a value.
    pub(crate) fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "nil",
            Value::String(_) => "string",
            Value::Int(_) | Value::Char(_) | Value::Real(_) | Value::Decimal(_) => "number",
            Value::Date(_) => "date",
            Value::Bool(_) => "boolean",
            Value::Data(_) => "data",
            Value::Array(_) => "collection",
            Value::Dictionary(_) => "dictionary",
            Value::Set(_) => "set",
            Value::Opaque(_) => "object",
            Value::Symbol(_) => "symbol",
        }
    }

    pub(crate) fn is_nil(&self) -> bool {
        matches!(self, Value::Null)
    }
}

impl PartialEq for Opaque {
    fn eq(&self, other: &Opaque) -> bool {
        self.id == other.id
    }
}

impl Opaque {
    // of_members is one with these members, which are values themselves, or None where they aren't those of one.
    fn of_members(members: BTreeMap<String, Value>) -> Option<Opaque> {
        let known = |(member, v): (&String, &Value)| {
            matches!(
                (member.as_str(), v),
                ("name" | "order", Value::String(_)) | ("id" | "instance", Value::Int(_)) | ("keys", Value::Dictionary(_))
            )
        };
        match (members.get("name"), members.get("id")) {
            (Some(Value::String(name)), Some(Value::Int(id))) if members.iter().all(known) => Some(Opaque { name: name.clone(), id: *id, members }),
            _ => None,
        }
    }

    // order is a text for where it is among those of the same type, if they have an order: that of these texts' bytes.
    pub(crate) fn order(&self) -> Option<&Value> {
        self.members.get("order")
    }

    // key is the value of a key that the caller knows.
    pub(crate) fn key(&self, name: &str) -> Option<&Value> {
        match self.members.get("keys") {
            Some(Value::Dictionary(keys)) => keys.get(name),
            _ => None,
        }
    }
}

/// num returns a number's value and whether it is whole, or None for a value that isn't a number. Booleans are the numbers 1 and 0, as NSNumber treats them.
pub(crate) fn num(v: &Value) -> Option<(f64, bool)> {
    match v {
        Value::Int(i) => Some((*i as f64, true)),
        Value::Char(c) => Some((f64::from(*c), true)),
        Value::Real(f) => Some((*f, false)),
        Value::Decimal(d) => Some((d.double, false)),
        Value::Bool(b) => Some((if *b { 1.0 } else { 0.0 }, true)),
        _ => None,
    }
}

/// parse_number reads a number: an integer if it has no dot or exponent, and a real otherwise.
pub(crate) fn parse_number(s: &str) -> Option<Value> {
    let b = s.as_bytes();
    if b.len() > 2 && b[0] == b'0' {
        match b[1] {
            // hexadecimal, read as an unsigned 64-bit number: past i64 it is a real, and past 64 bits NSPredicate reads 0
            b'x' | b'X' => {
                return Some(match u64::from_str_radix(&s[2..], 16) {
                    Err(_) => Value::Int(0),
                    Ok(u) if u > i64::MAX as u64 => Value::Real(u as f64),
                    Ok(u) => Value::Int(u as i64),
                });
            }
            // NSPredicate parses 0o17 and 0b101 but reads every such literal as the real 0
            b'o' | b'O' | b'b' | b'B' => return Some(Value::Real(0.0)),
            _ => {}
        }
    }
    let is_real = s.contains(['.', 'e', 'E']);
    if !is_real {
        if let Some(i) = gofmt::parse_int(s) {
            return Some(Value::Int(i));
        }
        // past 64 bits it is an NSDecimalNumber
        if s.parse::<u64>().is_err() {
            return Some(Value::Real(Decimal::whole(s).map_or(f64::NAN, |d| d.double)));
        }
    }
    gofmt::parse_float(s).map(Value::Real)
}

// go_json writes v as Go's encoding/json does, or fails on NaN and infinities as json.Marshal does.
fn go_json(v: &Value, out: &mut String) -> Result<(), ()> {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Real(f) => {
            if !f.is_finite() {
                return Err(());
            }
            out.push_str(&gofmt::format_json_float(*f));
        }
        Value::String(s) => gofmt::json_string(out, s),
        Value::Date(d) => gofmt::json_string(out, &gofmt::rfc3339(*d, true)),
        // encoding/json writes a []byte in base64
        Value::Data(b) => gofmt::json_string(out, &STANDARD.encode(b)),
        Value::Symbol(s) => out.push_str(&s.name()),
        Value::Decimal(d) => out.push_str(&d.text),
        Value::Char(c) => out.push_str(&c.to_string()),
        Value::Array(a) => go_list(a, out)?,
        Value::Set(s) => go_list(s.all(), out)?,
        Value::Dictionary(m) => {
            out.push('{');
            for (i, (k, e)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                gofmt::json_string(out, k);
                out.push(':');
                go_json(e, out)?;
            }
            out.push('}');
        }
        Value::Opaque(o) => gofmt::json_string(out, &o.name),
    }
    Ok(())
}

fn go_list(items: &[Value], out: &mut String) -> Result<(), ()> {
    out.push('[');
    for (i, e) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        go_json(e, out)?;
    }
    out.push(']');
    Ok(())
}

// go_sprint is Go's fmt.Sprint of a value, which show falls back to when encoding/json can't write it.
fn go_sprint(v: &Value) -> String {
    match v {
        Value::Null => "<nil>".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Real(f) => gofmt::format_g(*f),
        Value::String(s) => s.clone(),
        Value::Date(d) => gofmt::time_string(*d),
        Value::Data(b) => format!("{b:?}").replace(',', ""),
        Value::Symbol(s) => s.name(),
        Value::Decimal(d) => d.text.clone(),
        Value::Char(c) => c.to_string(),
        Value::Array(a) => go_sprint_list(a),
        Value::Set(s) => go_sprint_list(s.all()),
        Value::Dictionary(m) => format!("map[{}]", m.iter().map(|(k, e)| format!("{k}:{}", go_sprint(e))).collect::<Vec<_>>().join(" ")),
        Value::Opaque(o) => o.name.clone(),
    }
}

fn go_sprint_list(items: &[Value]) -> String {
    format!("[{}]", items.iter().map(go_sprint).collect::<Vec<_>>().join(" "))
}

/// show renders a value compactly for output, cut to max characters (0 for no limit).
pub(crate) fn show(v: &Value, max: usize) -> String {
    let s = match v {
        Value::Date(d) => format!("date {}", gofmt::rfc3339(*d, false)),
        Value::Null => "nil".into(),
        _ => {
            let mut s = String::new();
            match go_json(v, &mut s) {
                Ok(()) => s,
                Err(()) => go_sprint(v),
            }
        }
    };
    cut(&s, max)
}

/// cut shortens s to max characters, ending in "…" (0 for no limit).
pub(crate) fn cut(s: &str, max: usize) -> String {
    if max > 0 && s.chars().count() > max {
        let mut out: String = s.chars().take(max - 1).collect();
        out.push('…');
        return out;
    }
    s.to_string()
}

/// read_tagged reads a value written as text beside a tag, if it is one.
pub(crate) fn read_tagged(tag: &str, text: &str) -> Option<Value> {
    match tag {
        "real" => read_real(text).map(Value::Real),
        "date" => gofmt::parse_rfc3339(text).ok().map(Value::Date),
        "data" => STANDARD.decode(text).ok().map(Value::Data),
        _ => None,
    }
}

pub(crate) fn tagged(tag: &str, v: J) -> J {
    object(std::iter::once((tag.to_string(), v)))
}

/// members is a dictionary of the keys and values. Making one of an iterator has the standard library's sort for each kind of iterator, which is some 3 KB of WebAssembly every time, so they all come here as one type.
#[inline(never)]
pub(crate) fn members(of: Vec<(String, Value)>) -> BTreeMap<String, Value> {
    of.into_iter().collect()
}

/// object is a JSON object of the names and values, made one by one for the same reason.
pub(crate) fn object(of: impl Iterator<Item = (String, J)>) -> J {
    let mut members = serde_json::Map::new();
    of.for_each(|(name, value)| _ = members.insert(name, value));
    J::Object(members)
}

// read_real reads a real's text: decimal text that parses as a 64-bit float, or NaN, +Inf or -Inf.
fn read_real(s: &str) -> Option<f64> {
    match s {
        "NaN" => Some(f64::NAN),
        "+Inf" => Some(f64::INFINITY),
        "-Inf" => Some(f64::NEG_INFINITY),
        _ if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)) => s.parse().ok(),
        _ => None,
    }
}
