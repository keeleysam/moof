//! The JSON entry point every language binding wraps: a request as JSON text in, a response as JSON text out. The shapes are in spec/foundation/wire.md.

use std::borrow::Cow;
use std::fmt::{self, Display, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::Value as J;

use crate::foundation::apple_text;
use crate::foundation::cache::{self, Id};
use crate::foundation::date::Date;
use crate::foundation::encoding::{hex, refused, Unique};
use crate::foundation::error::WireError;
use crate::foundation::eval::system_now;
use crate::foundation::eval::Bound;
use crate::foundation::messages::render;
use crate::foundation::parser::parse_with;
use crate::foundation::plain::{self, Compiled, Plain};
use crate::foundation::release::{latest_stable, resolve_release, Channel};
use crate::foundation::strings_json::{self, OPS};
use crate::foundation::value::{cut, members};
use crate::foundation::view;
use crate::foundation::{
    kept, parse_predicate_with_arguments, releases, CompiledExpression, EvaluationInputs, NSPredicate, PredicateArgument, PredicateCompileError, PredicateOptions, PredicateParseError,
    PredicateResult, ReleaseRequest, Value, Variables, Warning,
};

/// REQUEST_LEVELS is how deep a request's JSON can nest: serde_json reads no further.
pub(crate) const REQUEST_LEVELS: usize = 127;

// The parts of a response are written straight into it: a batch is one string that each result is added to.

/// Text is a string as a JSON string literal.
pub(crate) struct Text<'a>(pub &'a str);

impl Display for Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&serde_json::to_string(self.0).expect("a string is JSON"))
    }
}

struct Warnings<'a>(&'a [Warning]);

impl Display for Warnings<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_char('[')?;
        for (i, w) in self.0.iter().enumerate() {
            let comma = if i > 0 { "," } else { "" };
            write!(f, r#"{comma}{{"code":{},"message":{}}}"#, Text(w.code), Text(&w.message))?;
        }
        f.write_char(']')
    }
}

/// TextWarnings are the warnings about the text of a view that the view itself doesn't show, as a member after others, if there are any.
struct TextWarnings(Vec<Warning>);

impl Display for TextWarnings {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.0.is_empty() {
            return Ok(());
        }
        write!(f, r#","text_warnings":{}"#, Warnings(&self.0))
    }
}

pub(crate) fn error_json(code: &str, message: &str, phase: Option<&str>, position: Option<usize>) -> String {
    let mut s = format!(r#"{{"code":{},"message":{}"#, Text(code), Text(message));
    if let Some(p) = phase {
        s += &format!(r#","phase":{}"#, Text(p));
    }
    if let Some(p) = position {
        s += &format!(r#","position":{p}"#);
    }
    s + "}"
}

// entry_error is an error response of the entry point itself, with phase for evaluate_predicate_json; the parse entry point has no phase.
fn entry_error(code: &str, detail: &str, phase: Option<&str>) -> String {
    let e = error_json(code, &render(code, &[("detail", detail.to_string())]), phase, None);
    if phase.is_some() {
        format!(r#"{{"error":{e},"warnings":[]}}"#)
    } else {
        format!(r#"{{"error":{e}}}"#)
    }
}

// A request that could not be read: request-invalid, with the phase request.
fn request_error(message: &str, with_phase: bool) -> String {
    entry_error("request-invalid", message, with_phase.then_some("request"))
}

/// RESPONSE is room for a response without warnings.
const RESPONSE: usize = 80;

const INTERNAL: &str = "an internal error in this library stopped the call; please report it with the request";

// A panic caught at the entry point is a bug in this library rather than a bad request: internal-error, with the phase internal.
fn internal_error(with_phase: bool) -> String {
    entry_error("internal-error", INTERNAL, with_phase.then_some("internal"))
}

struct Request {
    format: String,
    arguments: Vec<PredicateArgument>,
    body: J,
}

fn read_request(request: &str) -> Result<Request, String> {
    let body: J = serde_json::from_str(request).map_err(|e| format!("the request is not valid JSON: {e}"))?;
    let obj = body.as_object().ok_or("the request is not a JSON object")?;
    let format = obj.get("format").and_then(|f| f.as_str()).ok_or("format must be a string")?.to_string();
    let mut arguments = Vec::new();
    match obj.get("arguments") {
        None | Some(J::Null) => {}
        Some(J::Array(items)) => {
            for item in items {
                let o = item.as_object().filter(|o| o.len() == 1).ok_or("each argument must be {\"keypath\": string} or {\"value\": wire}")?;
                if let Some(k) = o.get("keypath") {
                    arguments.push(PredicateArgument::KeyPath(k.as_str().ok_or("an argument keypath must be a string")?.to_string()));
                } else if let Some(v) = o.get("value") {
                    arguments.push(PredicateArgument::Value(Value::from_wire(v).map_err(|e| format!("argument value: {e}"))?));
                } else {
                    return Err("each argument must be {\"keypath\": string} or {\"value\": wire}".into());
                }
            }
        }
        Some(_) => return Err("arguments must be an array".into()),
    }
    Ok(Request { format, arguments, body })
}

fn parse_error(e: &PredicateParseError) -> String {
    error_json(e.code, &e.message, None, Some(e.position))
}

fn guarded(f: impl FnOnce() -> String, fallback: impl FnOnce() -> String) -> String {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| fallback())
}

/// parse_predicate_json checks that a format parses: `{"ok":true,"warnings"}` or `{"error":{"code","message","position"}}`.
pub fn parse_predicate_json(request: &str) -> String {
    guarded(
        || match read_request(request) {
            Err(m) => request_error(&m, false),
            Ok(r) => match parse_predicate_with_arguments(&r.format, &r.arguments) {
                Ok(p) => format!(r#"{{"ok":true,"warnings":{}}}"#, Warnings(&p.warnings())),
                Err(e) => format!(r#"{{"error":{}}}"#, parse_error(&e)),
            },
        },
        || internal_error(false),
    )
}

fn read_object(object: Option<&J>) -> Result<Value, String> {
    match object {
        None => Ok(Value::Null),
        Some(o) => Value::given_from_wire(o).map_err(|e| format!("object: {e}")),
    }
}

fn read_variables(variables: Option<&J>) -> Result<Variables, String> {
    read_variables_with(variables, Value::given_from_wire)
}

fn read_variables_with(variables: Option<&J>, read: fn(&J) -> Result<Value, WireError>) -> Result<Variables, String> {
    match variables {
        None | Some(J::Null) => Ok(Variables::new()),
        Some(J::Object(m)) => {
            let read = |(k, v): (&String, &J)| Ok((k.clone(), read(v).map_err(|e| format!("variable {k}: {e}"))?));
            Ok(members(m.iter().map(read).collect::<Result<_, String>>()?))
        }
        Some(_) => Err("variables must be an object".into()),
    }
}

fn kept_number(kept: Option<&J>) -> Result<Option<i64>, String> {
    match kept {
        None | Some(J::Null) => Ok(None),
        Some(number) => number.as_i64().map(Some).ok_or_else(|| "kept must be an integer".into()),
    }
}

// read_kept finds the variables that a request names by their number.
fn read_kept(kept: Option<&J>) -> Result<Option<Arc<Variables>>, String> {
    let Some(number) = kept_number(kept)? else { return Ok(None) };
    kept::find(number).map(Some).ok_or_else(|| format!("no variables are kept as {number}"))
}

fn read_release(release: Option<&J>) -> Result<ReleaseRequest, String> {
    match release {
        None | Some(J::Null) => Ok(ReleaseRequest::LatestStable),
        Some(J::String(s)) => Ok(ReleaseRequest::Named(s.clone())),
        Some(_) => Err("release must be a string".into()),
    }
}

fn read_remember(remember: Option<&J>) -> Result<bool, String> {
    match remember {
        None | Some(J::Null) => Ok(false),
        Some(J::Bool(b)) => Ok(*b),
        Some(_) => Err("remember must be a boolean".into()),
    }
}

fn read_now(now: Option<&J>) -> Result<Option<Date>, String> {
    match now {
        None | Some(J::Null) => Ok(None),
        Some(J::String(s)) => crate::foundation::gofmt::parse_rfc3339(s).map(Some).map_err(|e| format!("now is {}", e.describe("time"))),
        Some(_) => Err("now must be a string".into()),
    }
}

// read_seed is the number that a text of decimal digits is, if it is one of 64 bits.
pub(crate) fn read_seed(digits: &str) -> Option<u64> {
    digits.parse().ok().filter(|_| !digits.starts_with('+'))
}

fn read_random(random: Option<&J>) -> Result<Option<u64>, String> {
    match random {
        None | Some(J::Null) => Ok(None),
        Some(J::String(s)) => read_seed(s).map(Some).ok_or(()),
        Some(_) => Err(()),
    }
    .map_err(|()| "random must be a string with a whole number from 0 to 18446744073709551615".into())
}

// read_evaluation reads a request of evaluate_predicate_json.
fn read_evaluation(request: &str) -> Result<Plain<'_>, String> {
    if let Some(plain) = plain::read(request).filter(|p| p.format.is_some()) {
        return Ok(plain);
    }
    let r = read_request(request)?;
    let obj = r.body.as_object().expect("an object");
    Ok(Plain {
        format: Some(r.format.into()),
        arguments: r.arguments,
        object: Some(read_object(obj.get("object"))?),
        variables: read_variables(obj.get("variables"))?,
        release: read_release(obj.get("release"))?,
        inputs: EvaluationInputs {
            now: read_now(obj.get("now"))?,
            random: read_random(obj.get("random"))?,
        },
        ..Plain::default()
    })
}

fn evaluate(request: &str) -> Result<String, String> {
    let r = read_evaluation(request).map_err(|m| request_error(&m, true))?;
    let (release, release_warnings) = match resolve_release(&r.release) {
        Ok(x) => x,
        Err(e) => {
            return Ok(format!(r#"{{"error":{},"warnings":[]}}"#, error_json(e.code, &e.message, Some("release"), None)));
        }
    };
    let name = release.name();
    let predicate = match parse_with(r.format.as_deref().unwrap_or_default(), &r.arguments, false, release) {
        Ok(p) => p,
        Err(e) => {
            let e = error_json(e.code, &e.message, Some("parse"), Some(e.position));
            return Ok(format!(r#"{{"error":{e},"warnings":{},"release":{}}}"#, Warnings(&release_warnings), Text(&name)));
        }
    };
    let options = PredicateOptions {
        release: r.release,
        now: r.inputs.now,
        random: r.inputs.random,
        host: None,
    };
    let mut out = String::with_capacity(RESPONSE);
    respond(&mut out, &predicate.evaluate(&r.object.unwrap_or(Value::Null), &r.variables, &options));
    Ok(out)
}

/// evaluate_predicate_json evaluates a format against an object: `{"result","warnings","release"}` or `{"error","warnings","release"?}`.
pub fn evaluate_predicate_json(request: &str) -> String {
    guarded(|| evaluate(request).unwrap_or_else(|e| e), || internal_error(true))
}

/*
The calls on compiled predicates read their request's parts as text rather than as one value: a predicate given as an object then reaches its decoder as it was written, without being parsed twice, and each object of a batch is read, and fails, on its own.
*/

/// Part is the text of a value in a request, and how many levels its arrays and objects nest.
#[derive(Clone, Copy)]
pub(crate) struct Part<'a> {
    pub text: &'a str,
    levels: usize,
}

/// Scan goes once through a text that is known to be JSON. It doesn't recurse, so no nesting is too deep for it.
struct Scan<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Scan<'a> {
    // skip passes the bytes that are any of these.
    fn skip(&mut self, any: &[u8]) {
        self.at += self.text.as_bytes()[self.at..].iter().take_while(|b| any.contains(b)).count();
    }

    // open goes into an array or an object, if that is what is next.
    fn open(&mut self, bracket: u8) -> bool {
        self.skip(b" \t\r\n:");
        let opens = self.text.as_bytes().get(self.at) == Some(&bracket);
        self.at += usize::from(opens);
        opens
    }

    // next is the next name or value of the array or object it is in, or None past the last.
    fn next(&mut self) -> Option<Part<'a>> {
        // in JSON, what is between two of them says nothing
        self.skip(b" \t\r\n,:");
        let bytes = self.text.as_bytes();
        let start = self.at;
        let (mut depth, mut levels) = (0usize, 0);
        loop {
            match bytes[self.at] {
                b'"' => self.string(),
                b'[' | b'{' => {
                    depth += 1;
                    levels = levels.max(depth);
                    self.at += 1;
                }
                b']' | b'}' if depth == 0 => {
                    self.at += 1;
                    return None;
                }
                b']' | b'}' => {
                    depth -= 1;
                    self.at += 1;
                }
                _ if depth > 0 => self.at += 1,
                // a number or a word
                _ => self.at += bytes[self.at..].iter().take_while(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b)).count(),
            }
            if depth == 0 {
                let text = &self.text[start..self.at];
                return Some(Part { text, levels });
            }
        }
    }

    // string passes a string, from its first quote.
    fn string(&mut self) {
        loop {
            self.at += 1;
            self.at += self.text[self.at..].find('"').expect("a string has an end");
            let escapes = self.text.as_bytes()[..self.at].iter().rev().take_while(|b| **b == b'\\').count();
            if escapes % 2 == 0 {
                self.at += 1;
                return;
            }
        }
    }
}

/// Members are the members of a request, and the items of the one that a batch goes over.
pub(crate) struct Members<'a> {
    parts: Vec<(Cow<'a, str>, Part<'a>)>,
    items: Option<Vec<Part<'a>>>,
}

impl<'a> Members<'a> {
    // read finds the members of a request. The items of the member named batch are found instead of the member, if it is an array.
    pub(crate) fn read(request: &'a str, batch: Option<&str>) -> Result<Members<'a>, String> {
        let invalid = |e: serde_json::Error| format!("the request is not valid JSON: {e}");
        // IgnoredAny is read without recursion, and without serde_json's limit on nesting
        serde_json::from_str::<IgnoredAny>(request).map_err(invalid)?;
        let mut scan = Scan { text: request, at: 0 };
        if !scan.open(b'{') {
            return Err("the request is not a JSON object".into());
        }
        let mut members = Members { parts: Vec::new(), items: None };
        while let Some(Part { text: name, .. }) = scan.next() {
            let name = if name.contains('\\') {
                Cow::Owned(serde_json::from_str(name).map_err(invalid)?)
            } else {
                Cow::Borrowed(&name[1..name.len() - 1])
            };
            if batch != Some(&*name) {
                members.parts.push((name, scan.next().expect("a member has a value")));
            } else if scan.open(b'[') {
                members.items = Some(std::iter::from_fn(|| scan.next()).collect());
            } else {
                scan.next();
                members.items = None;
            }
        }
        Ok(members)
    }

    // get is a member by its name. One written twice is the last, as in a request of parse_predicate_json.
    pub(crate) fn get(&self, name: &str) -> Option<Part<'a>> {
        self.parts.iter().rev().find(|(n, _)| n == name).map(|(_, part)| *part)
    }

    // value is a member as a value, if it is there.
    fn value(&self, name: &str) -> Result<Option<J>, String> {
        self.get(name).map(|part| read_value(name, part, 1)).transpose()
    }

    // items is the items of the member the batch goes over, which must be an array.
    fn items(&self, name: &str) -> Result<&[Part<'a>], String> {
        self.items.as_deref().ok_or_else(|| format!("{name} must be an array"))
    }

    // given is the member that is a compiled predicate, not yet read.
    fn given(&self, name: &str) -> Result<Given<'a>, String> {
        Given::of(name, self.get(name))
    }
}

// read_value reads the JSON of a part of a request that has outer levels of the request around it, within the nesting a request has.
pub(crate) fn read_value<'a, T: Deserialize<'a>>(name: &str, part: Part<'a>, outer: usize) -> Result<T, String> {
    if part.levels + outer > REQUEST_LEVELS {
        return Err(format!("{name} nests more than {} JSON levels", REQUEST_LEVELS - outer));
    }
    serde_json::from_str(part.text).map_err(|e| format!("{name}: {e}"))
}

/// Given is a compiled predicate as a request has it: its encoding, as a JSON string or as the object itself, or the id of one that is remembered.
enum Given<'a> {
    Text(String),
    Object(Part<'a>),
    Id(Id),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdObject {
    id: J,
}

const BAD_ID: &str = "the id of a compiled predicate must be {\"id\": 64 lower-case hex digits}, with no other member";

impl<'a> Given<'a> {
    fn of(name: &str, part: Option<Part<'a>>) -> Result<Given<'a>, String> {
        match part {
            Some(p) if p.text.starts_with('{') => match serde_json::from_str::<IdObject>(p.text) {
                Ok(IdObject { id }) => id.as_str().and_then(read_id).map(Given::Id).ok_or_else(|| BAD_ID.into()),
                Err(_) => Ok(Given::Object(p)),
            },
            Some(p) if p.text.starts_with('"') => serde_json::from_str(p.text).map(Given::Text).map_err(|e| format!("{name}: {e}")),
            _ => Err(format!("{name} must be a compiled predicate, as a string or an object")),
        }
    }

    // predicate finds the predicate or reads it, without comparing it to its source, and with remember keeps what it reads.
    fn predicate(&self, remember: bool) -> Result<Arc<NSPredicate>, PredicateCompileError> {
        let read = match self {
            Given::Id(id) => return cache::find(id).ok_or_else(|| refused("compiled-not-cached", &[("id", hex(id))])),
            Given::Text(text) => NSPredicate::decode_structure(text)?,
            Given::Object(part) => NSPredicate::decode_nested(part.text, part.levels).map_err(|e| {
                // an encoding has no id beside its version, so this was to be an id
                let is_id = e.code == "compiled-invalid" && Members::read(part.text, None).is_ok_and(|m| m.get("id").is_some());
                if is_id {
                    refused("request-invalid", &[("detail", BAD_ID.into())])
                } else {
                    e
                }
            })?,
        };
        let predicate = Arc::new(read);
        if remember {
            let (id, length) = predicate.content_id();
            cache::keep(id, length, predicate.clone());
        }
        Ok(predicate)
    }

    // checked is the predicate as decode gives it. A remembered one may never have been compared to its source.
    fn checked(&self) -> Result<Arc<NSPredicate>, PredicateCompileError> {
        let p = self.predicate(false)?;
        p.check_source()?;
        Ok(p)
    }
}

// read_id reads an id as it is written, in lower case alone, so that each has one form.
pub(crate) fn read_id(s: &str) -> Option<Id> {
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let byte = |pair: [u8; 2]| Some(digit(pair[0])? << 4 | digit(pair[1])?);
    let digits: &[u8; 64] = s.as_bytes().try_into().ok()?;
    let mut id = Id::default();
    // four bytes in each turn: where a runtime can stop a call, the turns are what costs
    for (four, eight) in id.chunks_exact_mut(4).zip(digits.chunks_exact(8)) {
        let [a, b, c, d, e, f, g, h] = *eight else { return None };
        four.copy_from_slice(&[byte([a, b])?, byte([c, d])?, byte([e, f])?, byte([g, h])?]);
    }
    Some(id)
}

fn compile_error(e: &PredicateCompileError) -> String {
    let error = error_json(e.code, &e.message, Some(e.phase), e.position);
    format!(r#"{{"error":{error},"warnings":{}}}"#, Warnings(&e.warnings))
}

// made is the response for a predicate that a call makes, which is remembered. It is refused where its encoding is one that decode wouldn't read.
fn made(predicate: Result<Arc<NSPredicate>, PredicateCompileError>) -> String {
    match predicate.and_then(|p| Ok((p.written_within_limit()?, p))) {
        Ok((written, p)) => {
            let response = format!(
                r#"{{"compiled":{},"release":{},"warnings":{},"derived":{}}}"#,
                Text(&written.text),
                Text(&p.release().name()),
                Warnings(p.warnings()),
                written.derived
            );
            cache::keep(written.id, written.length, p.as_read());
            response
        }
        Err(e) => compile_error(&e),
    }
}

// read_object_part reads an object, or nil where there is none. The levels of a request around it are those of the request object, for one of many objects too.
fn read_object_part(object: Option<Part>) -> Result<Value, String> {
    let Some(object) = object else { return Ok(Value::Null) };
    match plain::value(object.text, 1) {
        Some(value) => Ok(value),
        None => read_object(Some(&read_value("object", object, 1)?)),
    }
}

fn read_inputs(m: &Members) -> Result<EvaluationInputs, String> {
    Ok(EvaluationInputs {
        now: read_now(m.value("now")?.as_ref())?,
        random: read_random(m.value("random")?.as_ref())?,
    })
}

// evaluate_part evaluates for one object, given as its part of the request, or nil where there is none, and adds the response to out.
fn evaluate_part(out: &mut String, predicate: &NSPredicate, object: Option<Part>, variables: Bound, inputs: EvaluationInputs) {
    match read_object_part(object) {
        Ok(object) => respond(out, &predicate.evaluate_bound(&object, variables, inputs)),
        Err(m) => out.push_str(&request_error(&m, true)),
    }
}

// respond adds the response of an evaluation to out. The usual one is put together without a formatter, which would be a good part of a short evaluation.
fn respond(out: &mut String, evaluation: &PredicateResult) {
    let PredicateResult { outcome, warnings, release } = evaluation;
    match outcome {
        Ok(true) => out.push_str(r#"{"result":true"#),
        Ok(false) => out.push_str(r#"{"result":false"#),
        Err(e) => {
            out.push_str(r#"{"error":"#);
            out.push_str(&error_json(e.code, &e.message, Some("evaluate"), None));
        }
    }
    out.push_str(r#","warnings":"#);
    if warnings.is_empty() {
        out.push_str("[]");
    } else {
        write!(out, "{}", Warnings(warnings)).expect("a string takes any text");
    }
    // a release's version and build have nothing to escape
    out.push_str(r#","release":""#);
    out.push_str(release.macos);
    out.push('-');
    out.push_str(release.build);
    out.push_str(r#""}"#);
}

// evaluate_plain answers an evaluating call whose request is a plain one.
#[inline(never)]
fn evaluate_plain(op: &str, request: Plain, clock: &dyn Fn() -> Option<Date>) -> Option<String> {
    let Plain {
        compiled,
        object,
        objects,
        variables,
        kept,
        mut inputs,
        ..
    } = request;
    // one that isn't there is for the other reader to refuse
    let kept = match kept {
        Some(number) => Some(kept::find(number)?),
        None => None,
    };
    let variables = Bound {
        own: &variables,
        kept: kept.as_deref(),
    };
    let object = object.unwrap_or(Value::Null);
    let find = |id| Given::Id(id).predicate(false);
    Some(match (op, compiled?, objects) {
        ("evaluate", Compiled::One(id), _) => match find(id) {
            Ok(p) => {
                let mut out = String::with_capacity(RESPONSE);
                respond(&mut out, &p.evaluate_bound(&object, variables, inputs));
                out
            }
            Err(e) => compile_error(&e),
        },
        ("evaluate_many", Compiled::One(id), Some(objects)) => {
            inputs.now = inputs.now.or_else(clock);
            match find(id) {
                Ok(p) => results(&objects, |out, i, object| respond(out, &p.evaluate_bound(object, variables, inputs.item(i)))),
                Err(e) => compile_error(&e),
            }
        }
        ("evaluate_all", Compiled::Many(ids), _) => {
            inputs.now = inputs.now.or_else(clock);
            results(&ids, |out, i, id| match find(*id) {
                Ok(p) => respond(out, &p.evaluate_bound(&object, variables, inputs.item(i))),
                Err(e) => out.push_str(&compile_error(&e)),
            })
        }
        _ => return None,
    })
}

// results is the response of a batch, to which one adds each item's own, by its number, with a panic over one caught for that one alone.
fn results<T>(items: &[T], one: impl Fn(&mut String, usize, &T)) -> String {
    let mut out = String::with_capacity(RESPONSE * (items.len() + 1));
    out.push_str(r#"{"results":["#);
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let start = out.len();
        if catch_unwind(AssertUnwindSafe(|| one(&mut out, i, item))).is_err() {
            out.truncate(start);
            out.push_str(&internal_error(true));
        }
    }
    out + "]}"
}

// Each of these answers an operation of call_json. They aren't inlined into dispatch, which every call goes through (see eval_expr).

#[inline(never)]
fn view_of(request: &str) -> Result<String, String> {
    let m = Members::read(request, None)?;
    Ok(match m.given("compiled")?.predicate(false) {
        Ok(p) => format!(r#"{{"view":{}{}}}"#, view::encode(&p.view()), TextWarnings(p.text_differences())),
        Err(e) => compile_error(&e),
    })
}

#[inline(never)]
fn compile_view(request: &str) -> Result<String, String> {
    let m = Members::read(request, None)?;
    let given = m.get("view").ok_or("view must be the view of a predicate")?;
    let release = read_release(m.value("release")?.as_ref())?;
    Ok(made(view::decode(given.text, given.levels).and_then(|v| NSPredicate::from_view(&v, &release)).map(Arc::new)))
}

#[inline(never)]
fn predicate_format(request: &str) -> Result<String, String> {
    let m = Members::read(request, None)?;
    let written = match m.get("view") {
        Some(view) => {
            let release = read_release(m.value("release")?.as_ref())?;
            apple_text::of_text(view.text, view.levels, &release)
        }
        None => m.given("compiled")?.predicate(false).and_then(|p| p.text_for_call()),
    };
    Ok(match written {
        Ok(w) => format!(r#"{{"format":{},"warnings":{}}}"#, Text(&w.text), Warnings(&w.warnings)),
        Err(e) => compile_error(&e),
    })
}

#[inline(never)]
fn expression(request: &str) -> Result<String, String> {
    let r = read_request(request)?;
    let release = read_release(r.body.get("release"))?;
    Ok(match CompiledExpression::compile(&r.format, &r.arguments, &release) {
        Ok(e) => format!(
            r#"{{"view":{},"warnings":{},"release":{}{}}}"#,
            view::encode_expression(&e.view()),
            Warnings(e.warnings()),
            Text(&e.release().name()),
            TextWarnings(e.text_differences())
        ),
        Err(e) => compile_error(&e),
    })
}

#[inline(never)]
fn expression_value(request: &str) -> Result<String, String> {
    let m = Members::read(request, None)?;
    let given = m.get("view").ok_or("view must be the view of an expression")?;
    let release = read_release(m.value("release")?.as_ref())?;
    let object = read_object_part(m.get("object"))?;
    let variables = read_variables(m.value("variables")?.as_ref())?;
    let kept = read_kept(m.value("kept")?.as_ref())?;
    let variables = Bound {
        own: &variables,
        kept: kept.as_deref(),
    };
    let inputs = read_inputs(&m)?;
    let expression = match view::decode_expression(given.text, given.levels).and_then(|v| CompiledExpression::from_view(&v, &release)) {
        Ok(e) => e,
        Err(e) => return Ok(compile_error(&e)),
    };
    let (value, warnings) = expression.value_and_warnings(&object, variables, inputs);
    let outcome = match value {
        // an NSNull and a nil are both null, and this tells which it is
        Ok((true, _)) => r#""value":null,"null":"NSNull""#.to_string(),
        Ok((false, v)) => format!(r#""value":{}"#, v.to_wire()),
        Err(e) => format!(r#""error":{}"#, error_json(e.code, &e.message, Some("evaluate"), None)),
    };
    Ok(format!(r#"{{{outcome},"warnings":{},"release":{}}}"#, Warnings(&warnings), Text(&expression.release().name())))
}

#[inline(never)]
fn with_release(request: &str) -> Result<String, String> {
    let m = Members::read(request, None)?;
    let given = m.given("compiled")?;
    let release = read_release(m.value("release")?.as_ref())?;
    Ok(made(given.checked().and_then(|p| p.moved(&release)).map(Arc::new)))
}

#[inline(never)]
fn with_substitution_variables(request: &str) -> Result<String, String> {
    let m = Members::read(request, None)?;
    let given = m.given("compiled")?;
    // the values are written into the predicate, so a name given twice is refused, as in an encoding
    let variables = m.get("variables").map(|v| read_value::<Unique>("variables", v, 1)).transpose()?;
    let variables = read_variables_with(variables.as_ref().map(|u| &u.0), Value::from_wire)?;
    Ok(made(given.checked().and_then(|p| p.substituted(&variables)).map(Arc::new)))
}

#[inline(never)]
fn evaluate_call(op: &str, request: &str, clock: &dyn Fn() -> Option<Date>) -> Result<String, String> {
    if let Some(response) = plain::read(request).and_then(|r| evaluate_plain(op, r, clock)) {
        return Ok(response);
    }
    let batch = match op {
        "evaluate_many" => Some("objects"),
        "evaluate_all" => Some("compiled"),
        _ => None,
    };
    let m = Members::read(request, batch)?;
    let variables = read_variables(m.value("variables")?.as_ref())?;
    let kept = read_kept(m.value("kept")?.as_ref())?;
    let variables = Bound {
        own: &variables,
        kept: kept.as_deref(),
    };
    let mut inputs = read_inputs(&m)?;
    let remember = read_remember(m.value("remember")?.as_ref())?;
    // one clock for the whole batch
    if batch.is_some() {
        inputs.now = inputs.now.or_else(clock);
    }
    if op == "evaluate_all" {
        let predicates = m.items("compiled")?;
        // the object is every predicate's, so it is read once, and failing is the request's failure
        let object = read_object_part(m.get("object"))?;
        return Ok(results(predicates, |out, i, p| match Given::of("compiled", Some(*p)).map(|p| p.predicate(remember)) {
            // the place of a predicate that isn't asked for
            _ if p.text == "null" => out.push_str("null"),
            Ok(Ok(p)) => respond(out, &p.evaluate_bound(&object, variables, inputs.item(i))),
            Ok(Err(e)) => out.push_str(&compile_error(&e)),
            Err(m) => out.push_str(&request_error(&m, true)),
        }));
    }
    let given = m.given("compiled")?;
    let objects = if op == "evaluate_many" { Some(m.items("objects")?) } else { None };
    let p = match given.predicate(remember) {
        Ok(p) => p,
        Err(e) => return Ok(compile_error(&e)),
    };
    Ok(match objects {
        Some(objects) => results(objects, |out, i, o| evaluate_part(out, &p, Some(*o), variables, inputs.item(i))),
        None => {
            let mut out = String::with_capacity(RESPONSE);
            evaluate_part(&mut out, &p, m.get("object"), variables, inputs);
            out
        }
    })
}

#[inline(never)]
fn is_equal(request: &str) -> Result<String, String> {
    let m = Members::read(request, None)?;
    let (a, b) = (m.given("a")?, m.given("b")?);
    let read = |p: &Given| p.predicate(false).map_err(|e| error_json(e.code, &e.message, Some(e.phase), e.position));
    let equal = read(&a).and_then(|a| Ok(a.is_equal(&*read(&b)?)));
    Ok(match equal {
        Ok(equal) => format!(r#"{{"result":{equal}}}"#),
        Err(e) => format!(r#"{{"error":{e}}}"#),
    })
}

#[inline(never)]
fn compile(op: &str, request: &str) -> Result<String, String> {
    let r = read_request(request)?;
    let release = read_release(r.body.get("release"))?;
    let compile = if op == "compile" { NSPredicate::predicate_with_format } else { NSPredicate::from_canonical };
    Ok(made(compile(&r.format, &r.arguments, &release).map(Arc::new)))
}

// dispatch answers a call, or says why its request can't be read. A batch without now asks clock for it.
fn dispatch(op: &str, request: &str, clock: impl Fn() -> Option<Date>) -> Result<String, String> {
    match op {
        "compile" | "compile_canonical" => compile(op, request),
        "decode" => {
            let m = Members::read(request, None)?;
            Ok(made(m.given("compiled")?.checked()))
        }
        "view" => view_of(request),
        "compile_view" => compile_view(request),
        "predicate_format" => predicate_format(request),
        "expression" => expression(request),
        "expression_value" => expression_value(request),
        "with_release" => with_release(request),
        "with_substitution_variables" => with_substitution_variables(request),
        "evaluate" | "evaluate_many" | "evaluate_all" => evaluate_call(op, request, &clock),
        "keep_variables" => {
            let m = Members::read(request, None)?;
            let variables = read_variables(m.value("variables")?.as_ref())?;
            Ok(format!(r#"{{"kept":{}}}"#, kept::keep(variables)))
        }
        "forget_variables" => {
            let m = Members::read(request, None)?;
            let number = kept_number(m.value("kept")?.as_ref())?.ok_or("kept must be the number of variables that are kept")?;
            Ok(format!(r#"{{"result":{}}}"#, kept::forget(number)))
        }
        "is_equal" => is_equal(request),
        _ if OPS.contains(&op) => strings_json::call(op, request),
        _ => Err(format!("there is no op {:?}", cut(op, 40))),
    }
}

// answered is what work gives, or the response for what is wrong with the request, or for a panic.
pub(crate) fn answered(op: &str, work: impl FnOnce() -> Result<String, String>) -> String {
    // the responses of these have no warnings, their errors included
    let bare = op == "is_equal" || OPS.contains(&op);
    let failure = |code: &str, detail: &str, phase: &str| {
        let response = entry_error(code, detail, Some(phase));
        match response.strip_suffix(r#","warnings":[]}"#) {
            Some(response) if bare => format!("{response}}}"),
            _ => response,
        }
    };
    guarded(
        || work().unwrap_or_else(|m| failure("request-invalid", &m, "request")),
        || failure("internal-error", INTERNAL, "internal"),
    )
}

/// call makes a call of this module and always returns JSON.
#[inline(never)]
pub(crate) fn call(op: &str, request: &str) -> String {
    answered(op, || dispatch(op, request, system_now))
}

/// releases_json lists the recorded releases, oldest first, with the default marked.
pub fn releases_json() -> String {
    let default = latest_stable();
    let items: Vec<String> = releases()
        .iter()
        .map(|r| {
            let channel = match r.channel {
                Channel::Stable => "stable",
                Channel::ReleaseCandidate => "rc",
                Channel::Beta => "beta",
            };
            format!(
                r#"{{"name":{},"macos":{},"build":{},"channel":{},"sdk":{},"deployment_target":{},"arch":{},"default":{}}}"#,
                Text(&r.name()),
                Text(r.macos),
                Text(r.build),
                Text(channel),
                Text(r.sdk),
                Text(r.deployment_target),
                Text(r.arch),
                *r == default
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // A panic caught at the entry point is this library's fault, not the caller's, so it has its own code and phase.
    #[test]
    fn a_caught_panic_is_an_internal_error() {
        let evaluate = guarded(|| panic!("a bug"), || internal_error(true));
        assert_eq!(
            evaluate,
            r#"{"error":{"code":"internal-error","message":"an internal error in this library stopped the call; please report it with the request","phase":"internal"},"warnings":[]}"#
        );
        let parse = guarded(|| panic!("a bug"), || internal_error(false));
        assert_eq!(
            parse,
            r#"{"error":{"code":"internal-error","message":"an internal error in this library stopped the call; please report it with the request"}}"#
        );
    }

    // A panic over one item of a batch is that item's error, and the others still have their results.
    #[test]
    fn a_panic_in_a_batch_is_one_items_error() {
        let response = results(&[1, 2, 3], |out, _, n| {
            write!(out, r#"{{"result":{n}"#).unwrap();
            assert_ne!(*n, 2, "a bug");
            out.push('}');
        });
        assert_eq!(response, format!(r#"{{"results":[{{"result":1}},{},{{"result":3}}]}}"#, internal_error(true)));
    }

    // A panic outside a batch's items is the call's own error, in the shape of the op's other errors.
    #[test]
    fn a_panic_in_a_call_is_its_error() {
        let error = r#"{"code":"internal-error","message":"an internal error in this library stopped the call; please report it with the request","phase":"internal"}"#;
        for op in ["compile", "evaluate", "evaluate_many"] {
            assert_eq!(answered(op, || panic!("a bug")), format!(r#"{{"error":{error},"warnings":[]}}"#), "{op}");
        }
        assert_eq!(answered("is_equal", || panic!("a bug")), format!(r#"{{"error":{error}}}"#));
    }

    // Members are the text between the quotes, commas and brackets that belong to them, whatever a string holds.
    #[test]
    fn members_are_found_in_the_text() {
        type Case = (&'static str, &'static [(&'static str, &'static str, usize)], Option<&'static [&'static str]>);
        let cases: &[Case] = &[
            (r#"{}"#, &[], None),
            (" \t\r\n{ \n} ", &[], None),
            (r#"{"a":"x\"y","b":1}"#, &[("a", r#""x\"y""#, 0), ("b", "1", 0)], None),
            // a string that ends in backslashes, which escape each other and not the quote
            (
                r#"{"a":"\\","b":"\\\\","c":"\\\"","d":2}"#,
                &[("a", r#""\\""#, 0), ("b", r#""\\\\""#, 0), ("c", r#""\\\"""#, 0), ("d", "2", 0)],
                None,
            ),
            (r#"{"a":"]}[{,:","b":["}",{"]":"["}]}"#, &[("a", r#""]}[{,:""#, 0), ("b", r#"["}",{"]":"["}]"#, 2)], None),
            (
                " {\n\t\"a\" :\r [ 1 , 2 ] , \"b\"\t: -1.5e+3 , \"c\":true,\"d\": null } ",
                &[("a", "[ 1 , 2 ]", 1), ("b", "-1.5e+3", 0), ("c", "true", 0), ("d", "null", 0)],
                None,
            ),
            (
                r#"{"a":[],"b":{},"c":"","d":[[],{}],"items":[]}"#,
                &[("a", "[]", 1), ("b", "{}", 1), ("c", r#""""#, 0), ("d", "[[],{}]", 2)],
                Some(&[]),
            ),
            // names are as they read, and one written twice is there twice, the last counting
            (r#"{"a\u0062":1,"ab":2,"\"":3}"#, &[("ab", "1", 0), ("ab", "2", 0), ("\"", "3", 0)], None),
            (r#"{"items":[1,"]",[2,{"a":[]}]],"z":0}"#, &[("z", "0", 0)], Some(&["1", r#""]""#, r#"[2,{"a":[]}]"#])),
            (r#"{"items":[1],"\u0069tems":[ 2 , 3 ]}"#, &[], Some(&["2", "3"])),
            // the last isn't an array, so there are no items, and it isn't among the members either
            (r#"{"items":[1],"items":{"a":[1]},"z":0}"#, &[("z", "0", 0)], None),
            (r#"{"items":"[1]"}"#, &[], None),
        ];
        for (request, parts, items) in cases {
            let m = Members::read(request, Some("items")).unwrap_or_else(|e| panic!("{request}: {e}"));
            let found: Vec<(&str, &str, usize)> = m.parts.iter().map(|(name, p)| (&**name, p.text, p.levels)).collect();
            assert_eq!(found, *parts, "{request}");
            let found = m.items.as_ref().map(|items| items.iter().map(|p| p.text).collect::<Vec<_>>());
            assert_eq!(found.as_deref(), *items, "{request}");
            for (name, ..) in *parts {
                let last = parts.iter().rev().find(|p| p.0 == *name).unwrap();
                assert_eq!(m.get(name).map(|p| p.text), Some(last.1), "{request}: {name}");
            }
        }
    }

    // A batch without now reads the clock once, so now() is the same everywhere in it. This clock goes on a day each time it is read.
    #[test]
    fn a_batch_has_one_clock() {
        let day = |n: i64| Date::from_nanoseconds(n * 86_400 * 1_000_000_000);
        let made: J = serde_json::from_str(&call("compile", r#"{"format":"now() == $day"}"#)).unwrap();
        let p = &made["compiled"];
        let variables = json!({"day": Value::Date(day(1)).to_wire()});
        for (op, request) in [
            ("evaluate_many", json!({"compiled": p, "objects": [1, 2, 3], "variables": variables})),
            ("evaluate_all", json!({"compiled": [p, p, p], "variables": variables})),
        ] {
            let reads = std::cell::Cell::new(0);
            let clock = || {
                reads.set(reads.get() + 1);
                Some(day(reads.get()))
            };
            let response: J = serde_json::from_str(&dispatch(op, &request.to_string(), clock).unwrap()).unwrap();
            let results = response["results"].as_array().unwrap();
            assert_eq!(results.len(), 3, "{op}");
            for r in results {
                assert_eq!(r["result"], true, "{op}: {r}");
            }
        }
    }
}
