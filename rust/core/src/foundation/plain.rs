/*!
A reader for the requests that evaluate, as bindings write them, in one pass over the text and with few steps: under a WebAssembly runtime that can stop a call, each turn of a loop costs far more than the work in it.

It reads the plain ones only, and gives None for anything else: what isn't JSON or isn't a value, a number that isn't a short integer, a predicate that isn't given by its id, an unknown member. The general reader in json_api.rs then reads the request from the start, and says what is wrong if something is. So whatever this gives must be what the general reader would.
*/

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::foundation::cache::Id;
use crate::foundation::json_api::{read_id, read_seed, REQUEST_LEVELS};
use crate::foundation::parser::PredicateArgument;
use crate::foundation::set::Set;
use crate::foundation::value::{read_tagged, Value};
use crate::foundation::{gofmt, EvaluationInputs, ReleaseRequest, Variables};

/// LONGEST_BATCH is the longest text whose objects are read before the first is evaluated, as they are here. It is above the 1 MiB that bindings send at once, and bounds the memory the values take together.
const LONGEST_BATCH: usize = 2 << 20;

/// Plain is the members a plain request has.
#[derive(Default)]
pub(crate) struct Plain<'a> {
    pub format: Option<Cow<'a, str>>,
    pub arguments: Vec<PredicateArgument>,
    pub release: ReleaseRequest,
    pub compiled: Option<Compiled>,
    pub object: Option<Value>,
    pub objects: Option<Vec<Value>>,
    pub variables: Variables,
    pub kept: Option<i64>,
    pub inputs: EvaluationInputs,
}

/// Compiled is the id, or the ids, that a request has for its predicates.
pub(crate) enum Compiled {
    One(Id),
    Many(Vec<Id>),
}

/// read reads a request, if it is plain.
pub(crate) fn read(text: &str) -> Option<Plain<'_>> {
    let mut r = Reader { text, at: 0 };
    let mut plain = Plain::default();
    r.members(|r, name| {
        // a name written twice keeps the last
        match &*name {
            "format" => plain.format = Some(r.string()?),
            "arguments" => plain.arguments = r.list(Reader::argument)?,
            "release" => plain.release = ReleaseRequest::Named(r.string()?.into_owned()),
            "compiled" if r.peek()? == b'[' => plain.compiled = Some(Compiled::Many(r.list(Reader::id)?)),
            "compiled" => plain.compiled = Some(Compiled::One(r.id()?)),
            "object" => plain.object = Some(r.value(1)?),
            "objects" if text.len() <= LONGEST_BATCH => plain.objects = Some(r.list(|r| r.value(2))?),
            "variables" => plain.variables = r.dictionary(2)?,
            "kept" => match r.value(1)? {
                Value::Int(number) => plain.kept = Some(number),
                _ => return None,
            },
            "now" => plain.inputs.now = Some(gofmt::parse_rfc3339(&r.string()?).ok()?),
            "random" => plain.inputs.random = Some(read_seed(&r.string()?)?),
            _ => return None,
        }
        Some(())
    })?;
    r.space();
    (r.at == text.len()).then_some(plain)
}

/// value reads the JSON of a value that has outer levels of arrays and objects around it in its request, if it is plain.
pub(crate) fn value(text: &str, outer: usize) -> Option<Value> {
    let mut r = Reader { text, at: 0 };
    let value = r.value(outer)?;
    r.space();
    (r.at == text.len()).then_some(value)
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn space(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.byte() {
            self.at += 1;
        }
    }

    fn byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    // peek is the first byte of what is next.
    fn peek(&mut self) -> Option<u8> {
        // most often there is no space, and then no loop is begun
        if self.byte()? <= b' ' {
            self.space();
        }
        self.byte()
    }

    // token passes the next byte.
    fn token(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.at += 1;
        Some(b)
    }

    fn pass(&mut self, token: u8) -> Option<()> {
        (self.token()? == token).then_some(())
    }

    // items reads what is between two brackets with item, which reads one.
    fn items(&mut self, open: u8, close: u8, mut item: impl FnMut(&mut Self) -> Option<()>) -> Option<()> {
        self.pass(open)?;
        if self.peek()? == close {
            self.at += 1;
            return Some(());
        }
        loop {
            item(self)?;
            match self.token()? {
                b',' => {}
                b if b == close => return Some(()),
                _ => return None,
            }
        }
    }

    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let mut list = Vec::new();
        self.items(b'[', b']', |r| {
            list.push(item(r)?);
            Some(())
        })?;
        Some(list)
    }

    // members reads an object with member, which is told a name and reads its value.
    fn members(&mut self, mut member: impl FnMut(&mut Self, Cow<'a, str>) -> Option<()>) -> Option<()> {
        self.items(b'{', b'}', |r| {
            let name = r.string()?;
            r.pass(b':')?;
            member(r, name)
        })
    }

    // one reads an object with one member.
    fn one<T>(&mut self, member: impl FnOnce(&mut Self, &str) -> Option<T>) -> Option<T> {
        self.pass(b'{')?;
        let name = self.string()?;
        self.pass(b':')?;
        let value = member(self, &name)?;
        self.pass(b'}')?;
        Some(value)
    }

    fn string(&mut self) -> Option<Cow<'a, str>> {
        self.pass(b'"')?;
        let start = self.at;
        self.at = self.special(start)?;
        if self.byte()? == b'"' {
            self.at += 1;
            return Some(Cow::Borrowed(&self.text[start..self.at - 1]));
        }
        loop {
            match self.byte()? {
                b'"' => break,
                b'\\' => self.at = self.special(self.at + 2)?,
                // a control character
                _ => return None,
            }
        }
        self.at += 1;
        serde_json::from_str(&self.text[start - 1..self.at]).ok().map(Cow::Owned)
    }

    // special is where the next quote, backslash or control character is, from at. It looks at eight bytes at a time.
    fn special(&self, mut at: usize) -> Option<usize> {
        let mut found = special_of(self.text.as_bytes().get(at..)?);
        while found == 8 {
            at += 8;
            found = special_of(self.text.as_bytes().get(at..)?);
        }
        Some(at + found)
    }

    fn word(&mut self, word: &str, value: Value) -> Option<Value> {
        let found = self.text.as_bytes()[self.at..].starts_with(word.as_bytes());
        self.at += word.len();
        found.then_some(value)
    }

    // integer reads one of at most 18 digits, which an i64 holds. What follows it is for the caller to refuse.
    fn integer(&mut self) -> Option<Value> {
        let bytes = self.text.as_bytes();
        let negative = bytes[self.at] == b'-';
        self.at += usize::from(negative);
        let start = self.at;
        let mut n = 0;
        while let Some(digit) = bytes.get(self.at).map(|b| b.wrapping_sub(b'0')).filter(|d| *d < 10) {
            if self.at - start == 18 {
                return None;
            }
            n = n * 10 + i64::from(digit);
            self.at += 1;
        }
        // no digit, a zero before others, or -0, which isn't an integer
        if self.at == start || (bytes[start] == b'0' && (negative || self.at > start + 1)) {
            return None;
        }
        Some(Value::Int(if negative { -n } else { n }))
    }

    // value reads a value with outer levels of arrays and objects around it.
    fn value(&mut self, outer: usize) -> Option<Value> {
        match self.peek()? {
            b'"' => self.string().map(|s| Value::String(s.into_owned())),
            b'{' => self.one(|r, tag| match tag {
                "dictionary" => r.dictionary(outer + 2).map(Value::Dictionary),
                "set" if outer + 1 < REQUEST_LEVELS => r.list(|r| r.value(outer + 2)).map(|items| Value::Set(Set::of(items))),
                _ if outer < REQUEST_LEVELS => read_tagged(tag, &r.string()?),
                _ => None,
            }),
            b'[' if outer < REQUEST_LEVELS => self.list(|r| r.value(outer + 1)).map(Value::Array),
            b'n' => self.word("null", Value::Null),
            b't' => self.word("true", Value::Bool(true)),
            b'f' => self.word("false", Value::Bool(false)),
            b'-' | b'0'..=b'9' => self.integer(),
            _ => None,
        }
    }

    // dictionary reads values by name, in an object that is at this level.
    fn dictionary(&mut self, level: usize) -> Option<BTreeMap<String, Value>> {
        if level > REQUEST_LEVELS {
            return None;
        }
        let mut members = BTreeMap::new();
        self.members(|r, name| {
            members.insert(name.into_owned(), r.value(level)?);
            Some(())
        })?;
        Some(members)
    }

    fn argument(&mut self) -> Option<PredicateArgument> {
        self.one(|r, kind| match kind {
            "keypath" => r.string().map(|s| PredicateArgument::KeyPath(s.into_owned())),
            "value" => r.value(3).map(PredicateArgument::Value),
            _ => None,
        })
    }

    fn id(&mut self) -> Option<Id> {
        self.one(|r, name| if name == "id" { read_id(&r.string()?) } else { None })
    }
}

// special_of is where the first quote, backslash or control character of the first eight bytes is, or 8. Past the end of the text there are zeros, which are control characters.
fn special_of(text: &[u8]) -> usize {
    const ONES: u64 = u64::MAX / 255;
    let eight = match text.first_chunk() {
        Some(eight) => *eight,
        None => {
            let mut eight = [0; 8];
            eight[..text.len()].copy_from_slice(text);
            eight
        }
    };
    let x = u64::from_le_bytes(eight);
    // the high bit of each byte that is below n. The lowest one set is right, whatever a borrow does to those above it.
    let below = |x: u64, n: u64| x.wrapping_sub(ONES * n) & !x & (ONES << 7);
    let found = below(x, 0x20) | below(x ^ (ONES * u64::from(b'"')), 1) | below(x ^ (ONES * u64::from(b'\\')), 1);
    found.trailing_zeros() as usize / 8
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value as J};

    // A value is read to the same one from_wire makes of it, or left for from_wire to read or refuse.
    #[test]
    fn values_are_what_from_wire_makes() {
        let read = [
            "null",
            " true ",
            "false",
            "0",
            "-7",
            "999999999999999999",
            r#""""#,
            r#""a\u00e9\ud83d\ude00\"\\""#,
            r#""long enough for more than eight bytes, é and then \n""#,
            r#"[1,[],[[null]], "x" ]"#,
            r#"{"real":"-0"}"#,
            r#"{"real":"NaN"}"#,
            r#"{"r\u0065al":"1.5"}"#,
            r#"{"date":"2026-12-20T00:00:00Z"}"#,
            r#"{"data":"AAEC\/w=="}"#,
            r#"{"dictionary":{}}"#,
            r#"{"dictionary":{"b":{"dictionary":{"c":[{"real":"1"}]}},"a":1,"b":2}}"#,
        ];
        let left = [
            // these are values
            "9223372036854775807",
            "-9223372036854775808",
            r#"{"real":"x","real":"1"}"#,
            r#"{"dictionary":{"a":1.5,"a":1}}"#,
            // and these aren't
            "",
            "9223372036854775808",
            "1.5",
            "-0",
            "-",
            "01",
            "1e3",
            "1 2",
            "nul",
            "truer",
            "[1",
            "[1,]",
            "[,1]",
            "{}",
            r#"{"real":1}"#,
            r#"{"real":"x"}"#,
            r#"{"real":"1","date":"2026-12-20T00:00:00Z"}"#,
            r#"{"date":"2026-12-20"}"#,
            r#"{"data":"?"}"#,
            r#"{"dictionary":[]}"#,
            r#"{"dictionary":null}"#,
            r#"{"dictionary":{"a":1.5}}"#,
            r#"{"dictionary":{"a" 1}}"#,
            r#"{"other":"x"}"#,
            r#""\ud800""#,
            r#""\é""#,
            r#""\"#,
            r#""open"#,
            "\"a\nb\"",
        ];
        for text in read {
            let general = Value::from_wire(&serde_json::from_str(text).unwrap()).unwrap();
            assert_eq!(format!("{:?}", value(text, 1)), format!("{:?}", Some(general)), "{text}");
        }
        for text in left {
            assert!(value(text, 1).is_none(), "{text}");
        }
    }

    // What bindings send is plain, so it takes the short way. A request that isn't still has its answer from the general reader.
    #[test]
    fn requests_of_bindings_are_plain() {
        let id = "0123456789abcdef".repeat(4);
        let object = r#"{"dictionary":{"a":1,"tags":["x","y\n"],"when":{"date":"2001-01-01T00:00:00.5Z"}}}"#;
        let rest = r#""variables":{"x":{"real":"1.5"}},"now":"2026-12-20T00:00:00.123456789Z","random":"18446744073709551615""#;
        for (request, plain) in [
            (format!(r#"{{"compiled":{{"id":"{id}"}},"object":{object},{rest}}}"#), true),
            (format!(r#"{{"compiled":{{"id":"{id}"}},"objects":[{object},1,null],{rest}}}"#), true),
            (format!(r#"{{"compiled":[{{"id":"{id}"}},{{"id":"{id}"}}],"object":{object},{rest}}}"#), true),
            (
                format!(r#"{{"format":"a == %@","arguments":[{{"value":1}},{{"keypath":"a.b"}}],"object":{object},"release":"27",{rest}}}"#),
                true,
            ),
            (format!(r#"{{"compiled":{{"id":"{}"}},"object":1}}"#, id.to_uppercase()), false),
            (format!(r#"{{"compiled":{{"id":"{id}","rules":1}},"object":1}}"#), false),
            (format!(r#"{{"compiled":{{"id":"{id}"}},"object":1,"remember":true}}"#), false),
            (format!(r#"{{"compiled":{{"id":"{id}"}},"object":1}} x"#), false),
            (format!(r#"{{"compiled":{{"id":"{id}"}},"random":"+7"}}"#), false),
            (format!(r#"{{"compiled":{{"id":"{id}"}},"random":"18446744073709551616"}}"#), false),
            (r#"{"format":"a","arguments":[{"value":1,"keypath":"a"}]}"#.into(), false),
            ("[]".into(), false),
        ] {
            assert_eq!(read(&request).is_some(), plain, "{request}");
        }
    }

    /*
    Both readers give the same answer. Each request is sent as it is, which this one reads, and again with a member that nothing has a use for, which leaves it to the general reader. now is always given, so that the clock can't make them differ.
    */
    #[test]
    fn both_readers_answer_the_same() {
        let made = |format: &str, release: &str| {
            let response = crate::call_json("compile", &json!({"format": format, "release": release}).to_string());
            let response: J = serde_json::from_str(&response).unwrap();
            response["derived"]["id"].as_str().unwrap_or_else(|| panic!("{response}")).to_string()
        };
        let a = format!(r#"{{"id":"{}"}}"#, made("a == $v", "99"));
        let b = format!(r#"{{"id":"{}"}}"#, made("b.c > 1", "27"));
        let unknown = format!(r#"{{"id":"{}"}}"#, "0".repeat(64));
        let object = r#"{"dictionary":{"a":1,"b":{"dictionary":{"c":"x\u00e9\n"}}}}"#;
        let now = r#""now":"2026-12-20T00:00:00Z""#;
        let r = format!(r#"{{"id":"{}"}}"#, made("random() < 0.6", "27"));
        let seed = r#""random":"18446744073709551614""#;
        let v = r#""variables":{"v":1}"#;
        let format = r#""format":"a == %@ AND now() > %@","arguments":[{"value":1},{"value":{"date":"2001-01-01T00:00:00Z"}}]"#;
        for (op, members) in [
            ("evaluate", format!(r#""compiled":{a},"object":{object},{v},{now}"#)),
            // reordered, and spaced
            ("evaluate", format!(r#" {now} , {v} , "object" : {object} , "compiled" : {a} "#)),
            ("evaluate", format!(r#""compiled":{b},"object":{object},{now}"#)),
            ("evaluate", format!(r#""compiled":{a},{now}"#)),
            ("evaluate", format!(r#""compiled":{unknown},"object":1,{now}"#)),
            // a name written twice
            (
                "evaluate",
                format!(r#""compiled":{b},"compiled":{a},"object":0,"object":{object},"variables":{{"v":2}},{v},{now},{now}"#),
            ),
            ("evaluate", format!(r#""compiled":{a},"object":{{"dictionary":{{"a":2,"a":1}}}},"variables":{{"v":2,"v":1}},{now}"#)),
            ("evaluate", format!(r#""compiled":{a},"objects":[1],"format":"b","object":{object},{v},{now}"#)),
            ("evaluate_many", format!(r#""compiled":{a},"objects":[{object},1,null,{object}],{v},{now}"#)),
            ("evaluate_many", format!(r#"{now},"objects":[],{v},"compiled":{a}"#)),
            ("evaluate_many", format!(r#""compiled":{a},"objects":[0],"objects":[{object}],"object":2,{v},{now}"#)),
            ("evaluate_many", format!(r#""compiled":{unknown},"objects":[{object}],{now}"#)),
            ("evaluate_all", format!(r#""compiled":[{a},{unknown},{b}],"object":{object},{v},{now}"#)),
            ("evaluate_all", format!(r#"{v},"object":{object},"compiled":[],{now}"#)),
            ("evaluate_all", format!(r#""compiled":[{b}],"compiled":[{a},{a}],"object":{object},{v},{now}"#)),
            // seeds of each item
            ("evaluate", format!(r#""compiled":{r},{now},{seed}"#)),
            ("evaluate", format!(r#""compiled":{r},{now},{seed},"random":"7""#)),
            ("evaluate_many", format!(r#""compiled":{r},"objects":[1,2,3,4,5,6,7,8],{now},{seed}"#)),
            ("evaluate_all", format!(r#""compiled":[{r},{r},{unknown},{r},{r}],{now},{seed}"#)),
            ("evaluate_predicate_json", format!(r#""format":"random() < 0.6",{now},{seed}"#)),
            ("evaluate_predicate_json", format!(r#"{format},"object":{object},"release":"99",{now}"#)),
            ("evaluate_predicate_json", format!(r#"{now},"object":{object},"variables":{{}},{format}"#)),
            (
                "evaluate_predicate_json",
                format!(r#""format":"b","format":"a == $v","object":{object},"release":"no","release":"27",{v},{now}"#),
            ),
            ("evaluate_predicate_json", format!(r#""format":"a ==","object":{object},{now}"#)),
        ] {
            let request = format!("{{{members}}}");
            let other = format!(r#"{{{members},"zz":0}}"#);
            assert!(read(&request).is_some() && read(&other).is_none(), "{request}");
            let answer = |request: &str| match op {
                "evaluate_predicate_json" => crate::foundation::evaluate_predicate_json(request),
                _ => crate::call_json(op, request),
            };
            let plain = answer(&request);
            assert!(!plain.contains("request-invalid"), "{op} {request}: {plain}");
            assert_eq!(plain, answer(&other), "{op} {request}");
        }
    }

    // Nesting is refused here where it is in the general reader, and not before.
    #[test]
    fn nesting_has_the_limit_of_a_request() {
        let arrays = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        let dictionaries = |n: usize| format!("{}1{}", r#"{"dictionary":{"a":"#.repeat(n), "}}".repeat(n));
        let object = |object: String| read(&format!(r#"{{"object":{object}}}"#)).is_some();
        assert_eq!([126, 127].map(|n| object(arrays(n))), [true, false]);
        assert_eq!([63, 64].map(|n| object(dictionaries(n))), [true, false]);
        // the innermost of these is a tagged value, one level more
        let tagged = |n: usize| object(format!("{}{}{}", "[".repeat(n), r#"{"real":"1"}"#, "]".repeat(n)));
        assert_eq!([125, 126].map(tagged), [true, false]);
        let variable = |v: String| read(&format!(r#"{{"variables":{{"x":{v}}}}}"#)).is_some();
        assert_eq!([125, 126].map(|n| variable(arrays(n))), [true, false]);
        assert_eq!([62, 63].map(|n| variable(dictionaries(n))), [true, false]);
        for (n, readable) in [(126, true), (127, false)] {
            assert_eq!(serde_json::from_str::<J>(&json!({ "object": 1 }).to_string().replace('1', &arrays(n))).is_ok(), readable);
        }
    }
}
