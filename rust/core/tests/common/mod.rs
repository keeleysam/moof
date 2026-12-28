//! What the integration tests share: paths into the repository, its YAML files and the inputs of its fixtures.
#![allow(dead_code)]

use serde_json::Value as J;
use serde_yaml::Value as Y;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use moof::foundation::{Date, PredicateArgument, Value, Variables};

/// repo returns a path relative to the repository root.
pub fn repo(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(rel)
}

pub fn read(rel: &str) -> String {
    std::fs::read_to_string(repo(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

pub fn yaml(rel: &str) -> Y {
    serde_yaml::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

pub fn str_of(y: &Y, k: &str) -> String {
    y.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

/// Input is what a fixture's request evaluates, whatever its release.
pub struct Input {
    pub format: String,
    pub arguments: Vec<PredicateArgument>,
    pub object: Value,
    pub variables: Variables,
}

/// input reads a request, or None for one that isn't a well-formed request, which some fixtures are on purpose.
pub fn input(request: &str) -> Option<Input> {
    input_of(&serde_json::from_str(request).ok()?)
}

pub fn input_of(j: &J) -> Option<Input> {
    let mut arguments = Vec::new();
    for a in j.get("arguments").and_then(J::as_array).into_iter().flatten() {
        arguments.push(match a.get("keypath") {
            Some(k) => PredicateArgument::KeyPath(k.as_str()?.to_string()),
            None => PredicateArgument::Value(Value::from_wire(a.get("value")?).ok()?),
        });
    }
    let mut variables = Variables::new();
    for (k, v) in j.get("variables").and_then(J::as_object).into_iter().flatten() {
        variables.insert(k.clone(), Value::from_wire(v).ok()?);
    }
    Some(Input {
        format: j.get("format")?.as_str()?.to_string(),
        arguments,
        object: Value::from_wire(j.get("object").unwrap_or(&J::Null)).ok()?,
        variables,
    })
}

/// inputs reads the distinct inputs of the fixtures: most recordings ask the same questions of each release.
pub fn inputs() -> Vec<Input> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for name in ["eval", "recordings", "examples", "parse"] {
        let mut unread = 0;
        for line in read(&format!("spec/foundation/nspredicate/fixtures/{name}.ndjson")).lines() {
            let j: J = serde_json::from_str(line).unwrap();
            assert!(matches!(j["call"].as_str(), Some("evaluate" | "parse")), "{name}: {}", j["call"]);
            let request = j["request"].as_str().unwrap();
            // a value has no object that only the caller can read, which is in a request alone
            if request.contains(r#"{"opaque":"#) {
                continue;
            }
            let Some(i) = input(request) else {
                assert!(j["response"].as_str().unwrap().contains("request-invalid"), "{name}: {} isn't read by this test", j["id"]);
                unread += 1;
                continue;
            };
            if seen.insert(format!("{:?}", (&i.format, &i.arguments, &i.object, &i.variables))) {
                out.push(i);
            }
        }
        assert!(unread < 10, "{name}: {unread} requests weren't read");
    }
    out
}

/// now is what now() returns in these tests.
pub fn now() -> Date {
    match Value::from_wire(&serde_json::json!({"date": "2026-12-21T00:00:00Z"})) {
        Ok(Value::Date(d)) => d,
        other => panic!("{other:?}"),
    }
}

// deepest, deepest_trees and too_deep_trees are shared with spec-tool, which writes them into the fixtures.
include!("deepest.rs");

/// recorded reads the questions of spec/foundation/nspredicate/apple-recordings/, a line at a time.
pub fn recorded() -> impl Iterator<Item = String> {
    let there = |dir: &str| std::fs::read_dir(repo(dir)).unwrap().map(|f| f.unwrap().path());
    let files = there("spec/foundation/nspredicate/apple-recordings").chain(there("spec/foundation/nspredicate/apple-recordings/probe"));
    let mut files: Vec<_> = files.filter(|f| f.extension().is_some_and(|e| e == "ndjson")).collect();
    files.sort();
    let lines = files.into_iter().flat_map(|f| BufReader::new(std::fs::File::open(f).unwrap()).lines());
    lines.map(|line| whole_pairs(line.unwrap()))
}

/// answers are the different answers of one kind to a question, each with the places of the releases that gave it. The recording has only where an answer changes, and null where there is none from there on.
pub fn answers(question: &J, kind: &str, releases: &[Recording]) -> Vec<(J, Vec<usize>)> {
    let Some(changes) = question[kind].as_object() else { return Vec::new() };
    let known = releases.iter().filter(|r| changes.contains_key(r.short())).count();
    assert_eq!(known, changes.len(), "{}: {kind} has a release that isn't in releases.json", question["id"]);
    let mut all: Vec<(J, Vec<usize>)> = Vec::new();
    let mut current = None;
    for (at, release) in releases.iter().enumerate() {
        if let Some(answer) = changes.get(release.short()) {
            current = (!answer.is_null()).then(|| {
                all.iter().position(|(a, _)| a == answer).unwrap_or_else(|| {
                    all.push((answer.clone(), Vec::new()));
                    all.len() - 1
                })
            });
        }
        if let Some(answer) = current {
            all[answer].1.push(at);
        }
    }
    all
}

/// Recording is a release that was recorded, by its name, and the release that the library behaves as for it. That is another one for iOS, the macOS release with the same Foundation.
pub struct Recording {
    pub name: String,
    pub release: String,
}

impl Recording {
    /// short is what the recordings and the lists of differences call it, such as 10.9.5 or iOS 17.5.
    pub fn short(&self) -> &str {
        self.name.split('-').next().unwrap()
    }
}

/// recordings are the releases of spec/foundation/nspredicate/apple-recordings/, oldest first.
pub fn recordings() -> Vec<Recording> {
    let all = json_of(&read("spec/foundation/nspredicate/apple-recordings/releases.json"));
    let text = |v: &J| v.as_str().map(str::to_string);
    let one = |r: &J| {
        let name = text(&r["name"]).unwrap();
        let release = text(&r["as"]).unwrap_or_else(|| name.clone());
        Recording { name, release }
    };
    all.as_array().unwrap().iter().map(one).collect()
}

/// place_of is where the release is that a list of differences calls 10.9.5 or iOS 17.5.
pub fn place_of(recordings: &[Recording], name: &str) -> usize {
    recordings.iter().position(|r| r.short() == name).unwrap_or_else(|| panic!("no recording of {name}"))
}

// whole_pairs writes U+FFFD for each escape of half a surrogate pair, which NSPredicate prints as it is and a Rust string can't have.
fn whole_pairs(line: String) -> String {
    let unit = |at: usize| line.get(at..at + 6)?.strip_prefix("\\u").and_then(|hex| u16::from_str_radix(hex, 16).ok());
    let (mut out, mut from, mut at) = (String::new(), 0, 0);
    while let Some(next) = line[at..].find('\\') {
        at += next;
        at += match (unit(at), unit(at + 6)) {
            (Some(0xd800..=0xdbff), Some(0xdc00..=0xdfff)) => 12,
            (Some(0xd800..=0xdfff), _) => {
                out += &line[from..at];
                out += "\\ufffd";
                from = at + 6;
                6
            }
            // the character that is escaped can be a backslash
            _ => 2,
        };
    }
    if from == 0 {
        return line;
    }
    out + &line[from..]
}

/// json_of reads JSON however deep it nests.
pub fn json_of(text: &str) -> J {
    let mut of = serde_json::Deserializer::from_str(text);
    of.disable_recursion_limit();
    <J as serde::Deserialize>::deserialize(&mut of).unwrap()
}

// A request can't have these, which the recorder makes: a 32-bit float, an NSDecimalNumber, and a string with half of a surrogate pair.
const OTHER_VALUES: [&str; 3] = [r#"{"float":"#, r#"{"decimal":"#, r#"{"utf16":"#];

pub fn has_other_values(request: &J) -> bool {
    let request = request.to_string();
    OTHER_VALUES.iter().any(|tag| request.contains(tag))
}

/// constant says whether a recorded constant, whose number is text, is a value.
pub fn constant(recorded: &J, ours: &Value) -> bool {
    let value = &recorded["value"];
    let text = value.as_str().unwrap_or_default();
    let real = |f: f64| text.parse::<f64>().is_ok_and(|v| v == f || v.is_nan() && f.is_nan());
    match (recorded["family"].as_str().unwrap(), ours) {
        ("nil" | "null", Value::Null) => true,
        // boolValue is a number of one byte from 10.7 to 12
        ("boolean" | "number", Value::Bool(b)) if recorded["type"] == "c" => text == if *b { "1" } else { "0" },
        ("number", Value::Int(i)) => recorded["type"] != "d" && recorded["type"] != "f" && text.parse() == Ok(*i),
        // one past 2^63 is whole there
        ("number", Value::Real(f)) => ["d", "f", "Q"].iter().any(|t| recorded["type"] == *t) && real(*f),
        ("string", Value::String(s)) => text == s,
        ("date", Value::Date(d)) => real(d.as_seconds()),
        ("array", Value::Array(a)) => {
            let items = value.as_array().unwrap();
            items.len() == a.len() && items.iter().zip(a).all(|(r, o)| constant(r, o))
        }
        // in the order of its hash table there
        ("set", Value::Set(s)) => {
            let items = value.as_array().unwrap();
            items.len() == s.all().len() && items.iter().all(|r| s.all().iter().any(|o| constant(r, o)))
        }
        ("dictionary", Value::Dictionary(d)) => {
            let items = value.as_object().unwrap();
            items.len() == d.len() && items.iter().all(|(key, r)| d.get(key).is_some_and(|o| constant(r, o)))
        }
        ("data", Value::Data(d)) => text == d.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        _ => false,
    }
}
