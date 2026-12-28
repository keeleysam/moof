//! spec/foundation/nspredicate/examples against this library: what parses, and what each source expects an evaluation to give, less spec/foundation/nspredicate/example-differences.yml.

mod common;

use serde_yaml::Value as Y;
use std::collections::BTreeMap;

use moof::foundation::{parse_predicate_with_arguments, PredicateArgument, PredicateOptions, PredicateParseResult, Value, Variables};

struct Entry {
    id: String,
    predicate: String,
    valid: bool,
    args: Vec<PredicateArgument>,
    object: Option<Value>,
    variables: Variables,
    expect: Option<bool>,
}

// plain reads a value an example has as plain YAML: a mapping is a dictionary and a float a real.
fn plain(y: &Y) -> Value {
    match y {
        Y::Null => Value::Null,
        Y::Bool(b) => Value::Bool(*b),
        Y::Number(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => Value::Real(n.as_f64().unwrap()),
        },
        Y::String(s) => Value::String(s.clone()),
        Y::Sequence(a) => Value::Array(a.iter().map(plain).collect()),
        Y::Mapping(m) => Value::Dictionary(m.iter().map(|(k, v)| (k.as_str().expect("a string key").to_string(), plain(v))).collect()),
        Y::Tagged(t) => plain(&t.value),
    }
}

// specifiers returns the letter of each format specifier outside quotes, in order: K for %K, @ for %@.
fn specifiers(predicate: &str) -> Vec<char> {
    let mut out = Vec::new();
    let (mut quote, mut chars) = (None, predicate.chars());
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(_), '\\') => {
                chars.next();
            }
            (Some(q), _) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '%') => match chars.next() {
                Some('%') | None => {}
                Some(x) => out.push(x),
            },
            _ => {}
        }
    }
    out
}

// argument reads an argument of an example for the specifier spec: a string for %K is the key path, as NSPredicate takes it.
fn argument(a: &Y, spec: Option<char>) -> PredicateArgument {
    let v = &a["value"];
    match a["type"].as_str().unwrap() {
        "keypath" => PredicateArgument::KeyPath(v.as_str().unwrap().to_string()),
        "string" if spec == Some('K') => PredicateArgument::KeyPath(v.as_str().unwrap().to_string()),
        "real" => PredicateArgument::Value(Value::Real(v.as_f64().unwrap())),
        "date" => {
            let s = v.as_str().unwrap();
            let s = if s.len() == 10 { format!("{s}T00:00:00Z") } else { s.to_string() };
            PredicateArgument::Value(Value::from_wire(&serde_json::json!({ "date": s })).unwrap())
        }
        _ => PredicateArgument::Value(plain(v)),
    }
}

fn examples() -> Vec<Entry> {
    let mut paths: Vec<_> = std::fs::read_dir(common::repo("spec/foundation/nspredicate/examples"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml"))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        let y: Y = serde_yaml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        for e in y["entries"].as_sequence().expect("entries") {
            let predicate = common::str_of(e, "predicate");
            let specs = specifiers(&predicate);
            out.push(Entry {
                id: common::str_of(e, "id"),
                args: e
                    .get("args")
                    .and_then(Y::as_sequence)
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(i, a)| argument(a, specs.get(i).copied()))
                    .collect(),
                predicate,
                valid: e.get("valid").and_then(Y::as_bool) == Some(true),
                object: e.get("object").map(plain),
                variables: e
                    .get("variables")
                    .and_then(Y::as_mapping)
                    .into_iter()
                    .flatten()
                    .map(|(k, v)| (k.as_str().unwrap().to_string(), plain(v)))
                    .collect(),
                expect: e.get("expect").and_then(Y::as_bool),
            });
        }
    }
    assert!(out.len() > 1500, "only {} examples", out.len());
    out
}

// known returns the ids of spec/foundation/nspredicate/example-differences.yml's list (parse or expect), with their reasons.
fn known(list: &str) -> BTreeMap<String, String> {
    let y = common::yaml("spec/foundation/nspredicate/example-differences.yml");
    y[list].as_sequence().into_iter().flatten().map(|e| (common::str_of(e, "id"), common::str_of(e, "reason"))).collect()
}

fn parsed(e: &Entry) -> Result<PredicateParseResult, String> {
    parse_predicate_with_arguments(&e.predicate, &e.args).map_err(|err| format!("{}: {err}", err.code))
}

// check fails on every difference that isn't listed and every listed one that is gone.
fn check(list: &str, differences: BTreeMap<String, String>) {
    let known = known(list);
    assert!(known.values().all(|r| !r.is_empty()), "every entry of {list} needs a reason");
    let mut bad: Vec<String> = differences.iter().filter(|(id, _)| !known.contains_key(*id)).map(|(id, d)| format!("{id}: {d}")).collect();
    bad.extend(
        known
            .keys()
            .filter(|id| !differences.contains_key(*id))
            .map(|id| format!("{id} is in spec/foundation/nspredicate/example-differences.yml ({list}) but now agrees")),
    );
    assert!(bad.is_empty(), "{} differences ({list}):\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn examples_parse() {
    let differences = examples().iter().filter(|e| e.valid).filter_map(|e| parsed(e).err().map(|err| (e.id.clone(), err))).collect();
    check("parse", differences);
}

#[test]
fn examples_answer_as_expected() {
    let unparsed = known("parse");
    let mut differences = BTreeMap::new();
    for e in examples() {
        let (Some(object), Some(expect)) = (&e.object, e.expect) else { continue };
        if unparsed.contains_key(&e.id) {
            continue;
        }
        let got = match parsed(&e) {
            Ok(p) => match p.evaluate(object, &e.variables, &PredicateOptions::default()).outcome {
                Ok(r) if r == expect => continue,
                Ok(r) => format!("{r}"),
                Err(err) => format!("{}: {}", err.code, err.message),
            },
            Err(err) => err,
        };
        differences.insert(e.id.clone(), format!("expect {expect}, got {got}"));
    }
    check("expect", differences);
}
