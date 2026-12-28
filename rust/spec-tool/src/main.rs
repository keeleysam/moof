//! `spec-tool fixtures [--check]` writes spec/foundation/nspredicate/fixtures/*.ndjson from the spec files, or checks that they are up to date. `spec-tool codes [--check]` does the same for the bindings' constants (codes.rs), `spec-tool types [--check]` for the types of a predicate's view (types.rs), and `spec-tool notices [--check]` for the licenses in each package (notices.rs). `spec-tool questions` and `spec-tool answers` are for comparing with NSPredicate (questions.rs, tools/legacy-recorder).
//!
//! A line is `{"id","call","request","response"}` where `request` and `response` are JSON strings holding the exact request text and response text, so a binding passes the request through verbatim and compares the response string exactly. See spec/foundation/wire.md.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::{json, Value as J};
use serde_yaml::Value as Y;

use moof::call_json;
use moof::foundation::view::{text_and_hash, NSExpression};
use moof::foundation::{evaluate_predicate_json, parse_predicate_json, releases, releases_json, Value};

mod built;
mod codes;
mod foundation;
mod notices;
mod questions;
mod texts;
mod types;

#[allow(dead_code)]
mod nested {
    include!("../../core/tests/common/nested.rs");
}

#[allow(dead_code)]
mod deepest {
    include!("../../core/tests/common/deepest.rs");
}

// every evaluate request carries this, so a response never depends on the clock
const NOW: &str = "2026-12-20T00:00:00Z";

/// RANDOM is what some seeds of random numbers give in a row: random(), randomn:(1000), and how many of 1, 2 and 3 are 1 more than a randomn:(3) each.
const RANDOM: [(&str, &str, i64, i64); 3] = [
    ("0", "0.8833108078688383", 317, 0),
    ("1", "0.5665615750476718", 128, 2),
    ("18446744073709551615", "0.8939429200254381", 571, 2),
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn yaml(rel: &str) -> Y {
    serde_yaml::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Fixtures collects the lines of one file and keeps their ids unique.
#[derive(Default)]
struct Fixtures {
    lines: Vec<String>,
    ids: BTreeSet<String>,
}

impl Fixtures {
    fn add(&mut self, id: String, call: &str, request: &str, response: &str) {
        assert!(self.ids.insert(id.clone()), "duplicate fixture id {id}");
        let line = format!(
            "{{\"id\":{},\"call\":\"{call}\",\"request\":{},\"response\":{}}}\n",
            J::String(id),
            J::String(request.into()),
            J::String(response.into())
        );
        self.lines.push(line);
    }

    fn parse(&mut self, id: String, request: &str) {
        let response = parse_predicate_json(request);
        self.add(id, "parse", request, &response);
    }

    fn evaluate(&mut self, id: String, mut request: J) {
        // a request that isn't an object is one that can't be read, and has nowhere to put the clock
        if request.is_object() {
            request["now"] = json!(NOW);
            // and random numbers are the same each time with a seed
            if request["format"].as_str().is_some_and(|f| f.contains("random")) && request.get("random").is_none() {
                request["random"] = json!("1");
            }
        }
        let request = request.to_string();
        let response = evaluate_predicate_json(&request);
        self.add(id, "evaluate", &request, &response);
    }

    // call adds a line of call_json and returns its response. The line's request holds the op and the exact text of the call's request.
    fn call(&mut self, id: String, op: &str, request: &str) -> String {
        let response = call_json(op, request);
        self.add(id, "call", &json!({"op": op, "request": request}).to_string(), &response);
        response
    }

    /*
    view_call is call for the ops that have a view, in their response or else in their request, whose text begins with it. The line has the hash of its root too, so that a binding can read the view, write it again as it was and compare the hash.

    There is no hash where the view can't be read.
    */
    fn view_call(&mut self, id: String, op: &str, request: &str) -> String {
        let response = self.call(id.clone(), op, request);
        let holder = if response.starts_with(r#"{"view":"#) { &response } else { request };
        let view = serde_json::from_str::<J>(holder).ok().and_then(|h| text_and_hash(&h["view"].to_string()));
        if let Some((text, hash)) = view {
            assert!(holder.starts_with(&format!(r#"{{"view":{text}"#)), "{id}: the view isn't written as the library does");
            let line = self.lines.last_mut().expect("the line of the call");
            line.truncate(line.len() - "}\n".len());
            *line += &format!(",\"hash\":\"{hash:016x}\"}}\n");
        }
        response
    }

    fn text(self) -> String {
        self.lines.concat()
    }

    // with_formats is text with the predicateFormat of what each line is about added to the line, as "format", and the codes of its warnings as "format_warnings" if it has any. A line about no predicate or expression that can be read is as it was.
    fn with_formats(mut self) -> String {
        for line in &mut self.lines {
            let Some((format, warnings)) = format_of(line) else { continue };
            line.truncate(line.len() - "}\n".len());
            *line += &format!(",\"format\":{}", J::String(format));
            if !warnings.is_empty() {
                *line += &format!(",\"format_warnings\":{}", json!(warnings));
            }
            *line += "}\n";
        }
        self.text()
    }
}

/*
format_of is the text of the predicate or expression of a fixture line, and the codes of its warnings, as a binding comes to them.

It is that of the compiled predicate in the response, or else of the one in the request. A line with a view and neither has the text of what the view is of, at the release named next to it. A binding compiles a predicate that it made from parts where that can be done, so such a text has the warnings of the compiled one.
*/
fn format_of(line: &str) -> Option<(String, Vec<String>)> {
    let line: J = serde_json::from_str(line).expect("a line is JSON");
    let json = |text: &J| serde_json::from_str::<J>(text.as_str()?).ok();
    let outer = json(&line["request"]).filter(|_| line["call"] == "call")?;
    let request = json(&outer["request"])?;
    let response = json(&line["response"])?;
    let call = |op: &str, request: J| serde_json::from_str::<J>(&call_json(op, &request.to_string())).expect("an answer is JSON");
    let written = match response["compiled"].as_str().or(request["compiled"].as_str()) {
        // one that was changed after it was made has a view and no text, since a binding can't load it
        Some(compiled) => call("decode", json!({ "compiled": compiled }))["compiled"]
            .as_str()
            .map(|_| call("predicate_format", json!({ "compiled": compiled })))?,
        None => {
            let (view, release) = if response["view"].is_object() {
                (&response["view"], &response["release"])
            } else {
                (&request["view"], &request["release"])
            };
            view.as_object()?;
            let mut about = json!({ "view": view });
            if !release.is_null() {
                about["release"] = release.clone();
            }
            match call("compile_view", about.clone())["compiled"].as_str() {
                Some(compiled) => call("predicate_format", json!({ "compiled": compiled })),
                None => call("predicate_format", about),
            }
        }
    };
    let codes = written["warnings"].as_array().into_iter().flatten().map(|w| w["code"].as_str().expect("a code").to_string());
    Some((written["format"].as_str()?.to_string(), codes.collect()))
}

// spec_wire reads a YAML value of the spec files, which is written in the wire encoding already.
fn spec_wire(y: &Y) -> J {
    serde_json::to_value(y).expect("YAML as JSON")
}

// plain_wire writes a value that an example has as plain YAML in the wire encoding: a mapping is a dictionary and a float a real.
fn plain_wire(y: &Y) -> J {
    match y {
        Y::Null => J::Null,
        Y::Bool(b) => json!(b),
        Y::Number(n) => match n.as_i64() {
            Some(i) => json!(i),
            None => Value::Real(n.as_f64().unwrap()).to_wire(),
        },
        Y::String(s) => json!(s),
        Y::Sequence(a) => J::Array(a.iter().map(plain_wire).collect()),
        Y::Mapping(m) => json!({"dictionary": m.iter().map(|(k, v)| (k.as_str().expect("a string key").to_string(), plain_wire(v))).collect::<serde_json::Map<_, _>>()}),
        Y::Tagged(t) => plain_wire(&t.value),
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

// argument turns an argument of an example into a request argument: a key path for %K, a value for anything else.
fn argument(a: &Y, spec: Option<char>) -> J {
    let v = &a["value"];
    match a["type"].as_str().expect("an argument has a type") {
        "keypath" => json!({"keypath": v.as_str().unwrap()}),
        "string" if spec == Some('K') => json!({"keypath": v.as_str().unwrap()}),
        "real" => json!({"value": Value::Real(v.as_f64().unwrap()).to_wire()}),
        "date" => {
            let s = v.as_str().unwrap();
            let s = if s.len() == 10 { format!("{s}T00:00:00Z") } else { s.to_string() };
            json!({"value": {"date": s}})
        }
        _ => json!({"value": plain_wire(v)}),
    }
}

fn parse_fixtures() -> String {
    let mut f = Fixtures::default();
    let spec = yaml("spec/foundation/nspredicate/parse.yml");
    let formats = spec["parses"].as_sequence().unwrap().iter().chain(spec["fails"].as_sequence().unwrap().iter().map(|e| &e["predicate"]));
    for (i, format) in formats.enumerate() {
        f.parse(format!("parse:{i}"), &json!({"format": format.as_str().expect("a format")}).to_string());
    }
    // A position after a character outside the BMP, and requests that can't be read
    f.parse("parse:emoji".into(), &json!({"format": "\u{1F600} =="}).to_string());
    f.parse("parse:deep-parens".into(), &json!({"format": "(".repeat(100_000)}).to_string());
    for (i, request) in [
        r#"{}"#,
        r#"[]"#,
        r#""x""#,
        r#"{"format":1}"#,
        r#"{"format":"a == 1","arguments":{}}"#,
        r#"{"format":"%K == 1","arguments":[{"x":1}]}"#,
    ]
    .iter()
    .enumerate()
    {
        f.parse(format!("parse:bad-request-{i}"), request);
    }
    f.parse("parse:arguments".into(), r#"{"format":"%K == %@","arguments":[{"keypath":"a"},{"value":{"real":"1.5"}}]}"#);
    // the deepest predicates the parser accepts, which need the most stack of anything accepted, and the ones just past the budget
    for (i, p) in deepest::deepest().iter().enumerate() {
        f.parse(format!("parse:deepest-{i}"), &json!({"format": p}).to_string());
    }
    for (i, p) in deepest::deepest_trees().iter().enumerate() {
        f.parse(format!("parse:deepest-tree-{i}"), &json!({"format": p}).to_string());
    }
    for (i, p) in deepest::too_deep_trees().iter().enumerate() {
        f.parse(format!("parse:too-deep-tree-{i}"), &json!({"format": p}).to_string());
    }
    f.text()
}

fn eval_fixtures() -> String {
    let mut f = Fixtures::default();
    let spec = yaml("spec/foundation/nspredicate/eval.yml");
    for (i, c) in spec["cases"].as_sequence().unwrap().iter().enumerate() {
        let mut request = json!({"format": c["format"].as_str().expect("a format"), "object": spec_wire(&c["object"]), "variables": spec_wire(&c["variables"])});
        if let Some(a) = c.get("arguments") {
            request["arguments"] = spec_wire(a);
        }
        f.evaluate(format!("eval:{i}"), request);
    }
    let day = json!({"date": NOW});
    f.evaluate("eval:now-equal".into(), json!({"format": "$d == now()", "variables": {"d": day}}));
    f.evaluate("eval:now-after".into(), json!({"format": "$d < now()", "variables": {"d": {"date": "2026-12-19T23:59:59Z"}}}));
    f.evaluate(
        "eval:arguments".into(),
        json!({"format": "%K == %@", "arguments": [{"keypath": "a"}, {"value": 1}], "object": {"dictionary": {"a": 1}}}),
    );
    for (i, request) in [
        json!({}),
        json!([]),
        json!({"format": "a == 1", "variables": []}),
        json!({"format": "a == 1", "release": 5}),
        json!({"format": "a == 1", "object": {"real": 1.5}}),
    ]
    .into_iter()
    .enumerate()
    {
        f.evaluate(format!("eval:bad-request-{i}"), request);
    }
    f.evaluate("eval:bad-now".into(), json!({"format": "TRUEPREDICATE", "now": "yesterday"}));
    // The numbers that a seed gives, from the two ends of its range, and what isn't a seed.
    let numbers = "random() BETWEEN $r AND randomn:(1000) == $n AND SUBQUERY({1, 2, 3}, $x, $x == randomn:(3) + 1).@count == $c AND randomn:(1) == 0";
    for (i, (seed, number, below, count)) in RANDOM.into_iter().enumerate() {
        let near = json!([{"real": number}, {"real": number}]);
        f.evaluate(format!("eval:random-{i}"), json!({"format": numbers, "variables": {"r": near, "n": below, "c": count}, "random": seed}));
    }
    for (i, seed) in [json!(1), json!(""), json!("+1"), json!("-1"), json!("18446744073709551616"), json!("1.0"), json!(" 1"), J::Null]
        .into_iter()
        .enumerate()
    {
        f.evaluate(format!("eval:bad-random-{i}"), json!({"format": "TRUEPREDICATE", "random": seed}));
    }
    /*
    The deepest predicates the parser accepts, evaluated. a is 1 at every level, and x is a collection of one item that has a and x in turn, so the nested SUBQUERYs run as deep as the object goes.

    The object is 40 levels deep because a request is read with serde_json's nesting limit of 128, and each level takes three.
    */
    let mut object = json!({"dictionary": {"a": 1}});
    for _ in 0..40 {
        object = json!({"dictionary": {"a": 1, "x": [object]}});
    }
    for (i, p) in deepest::deepest().iter().enumerate() {
        f.evaluate(format!("eval:deepest-{i}"), json!({"format": p, "object": object}));
    }
    for (i, p) in deepest::deepest_trees().iter().enumerate() {
        f.evaluate(format!("eval:deepest-tree-{i}"), json!({"format": p, "object": object}));
    }
    f.text()
}

fn recording_fixtures() -> String {
    let mut f = Fixtures::default();
    let mut paths: Vec<_> = std::fs::read_dir(root().join("spec/foundation/nspredicate/apple-answers"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    for p in paths {
        let j: J = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let name = format!("{}-{}", j["macos"].as_str().unwrap(), j["build"].as_str().unwrap());
        for (i, a) in j["answers"].as_array().unwrap().iter().enumerate() {
            let request = json!({"format": a["format"], "object": null, "variables": a.get("variables").unwrap_or(&json!({})), "release": name});
            f.evaluate(format!("rec:{name}:{i}"), request);
        }
    }
    f.text()
}

fn example_fixtures() -> String {
    let mut f = Fixtures::default();
    let mut paths: Vec<_> = std::fs::read_dir(root().join("spec/foundation/nspredicate/examples"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml"))
        .collect();
    paths.sort();
    for p in paths {
        let y: Y = serde_yaml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        for e in y["entries"].as_sequence().expect("entries") {
            let id = e["id"].as_str().expect("an id");
            let format = e["predicate"].as_str().expect("a predicate");
            let specs = specifiers(format);
            let mut request = json!({"format": format});
            if let Some(args) = e.get("args").and_then(Y::as_sequence) {
                request["arguments"] = J::Array(args.iter().enumerate().map(|(i, a)| argument(a, specs.get(i).copied())).collect());
            }
            if e.get("object").is_some() || e.get("variables").is_some() {
                if let Some(o) = e.get("object") {
                    request["object"] = plain_wire(o);
                }
                if let Some(v) = e.get("variables").and_then(Y::as_mapping) {
                    request["variables"] = J::Object(v.iter().map(|(k, v)| (k.as_str().unwrap().to_string(), plain_wire(v))).collect());
                }
                f.evaluate(format!("examples:{id}"), request);
            } else {
                f.parse(format!("examples:{id}"), &request.to_string());
            }
        }
    }
    f.text()
}

fn release_fixtures() -> String {
    let mut f = Fixtures::default();
    f.add("releases".into(), "releases", "", &releases_json());
    for s in ["27", "10.13", "15.5", "26B131", "bogus", "9.0", "10", "27.3", "", "10.4.5", "27.3.0", "27.2.1.0.0", "27.0.0"] {
        f.evaluate(format!("release:{s}"), json!({"format": "TRUEPREDICATE", "release": s}));
    }
    for r in releases() {
        f.evaluate(format!("release:{}", r.name()), json!({"format": "TRUEPREDICATE", "release": r.name()}));
    }
    f.text()
}

// encoding is the compiled predicate of a response that has one.
fn encoding(response: &str) -> Option<String> {
    let response: J = serde_json::from_str(response).expect("a response is JSON");
    response["compiled"].as_str().map(str::to_string)
}

// compile_one is the encoding of a format, without a line for it.
fn compile_one(format: &str) -> String {
    encoding(&call_json("compile", &json!({"format": format}).to_string())).expect("a predicate")
}

fn compiled_fixtures() -> String {
    let mut f = Fixtures::default();
    let spec = yaml("spec/foundation/nspredicate/eval.yml");
    for (i, c) in spec["cases"].as_sequence().unwrap().iter().enumerate() {
        let mut request = json!({"format": c["format"].as_str().expect("a format")});
        if let Some(a) = c.get("arguments") {
            request["arguments"] = spec_wire(a);
        }
        let made = f.call(format!("compiled:compile:{i}"), "compile", &request.to_string());
        let p = encoding(&made).unwrap_or_else(|| panic!("eval.yml case {i} doesn't compile: {made}"));
        let request = json!({"compiled": p, "object": spec_wire(&c["object"]), "variables": spec_wire(&c["variables"]), "now": NOW, "random": "1"});
        f.call(format!("compiled:evaluate:{i}"), "evaluate", &request.to_string());
    }
    let parse = yaml("spec/foundation/nspredicate/parse.yml");
    for (i, e) in parse["fails"].as_sequence().unwrap().iter().enumerate() {
        let request = json!({"format": e["predicate"].as_str().expect("a format")});
        f.call(format!("compiled:compile-error:{i}"), "compile", &request.to_string());
    }
    // the deepest predicates, which need the most stack of anything accepted, compiled and then read back
    let mut object = json!({"dictionary": {"a": 1}});
    for _ in 0..40 {
        object = json!({"dictionary": {"a": 1, "x": [object]}});
    }
    for (i, p) in deepest::deepest().iter().chain(deepest::deepest_trees().iter()).enumerate() {
        let made = f.call(format!("compiled:deepest:{i}"), "compile", &json!({"format": p}).to_string());
        let request = json!({"compiled": encoding(&made).expect("the deepest predicates compile"), "object": object, "now": NOW});
        f.call(format!("compiled:deepest-evaluate:{i}"), "evaluate", &request.to_string());
    }
    compiled_cases(&mut f);
    f.with_formats()
}

// compiled_cases are a short list of cases for each op, with the requests that only call_json has.
fn compiled_cases(f: &mut Fixtures) {
    let mut n = 0;
    let mut add = |op: &str, request: &str| {
        n += 1;
        f.call(format!("compiled:{op}:case-{n}"), op, request)
    };
    let mut compile = |request: J| {
        let response = add("compile", &request.to_string());
        encoding(&response).unwrap_or_else(|| panic!("{request}: {response}"))
    };
    let one = compile(json!({"format": "a == 1"}));
    let real = compile(json!({"format": "a == 1.0"}));
    let two = compile(json!({"format": "a == 2"}));
    let nan = compile(json!({"format": "a == %@", "arguments": [{"value": {"real": "NaN"}}]}));
    let variables = compile(json!({"format": "a == $v AND b == $w"}));
    let old = compile(json!({"format": "a == 0x1ffffffffffffffff", "release": "10.9"}));
    let new = compile(json!({"format": "uppercase:(a) == 'A'", "release": "99"}));
    let negated = compile(json!({"format": "-$v == 1"}));
    let big = compile(json!({"format": "a == %@ AND b == $v", "arguments": [{"value": 9007199254740993_i64}]}));
    let random = compile(json!({"format": "randomn:(1000) == n"}));
    let dated = compile(json!({"format": "%K == %@ OR d < now()", "arguments": [{"keypath": "a.b"}, {"value": {"data": "AAEC/w=="}}]}));
    let emoji = compile(json!({"format": "a == '\u{1F600}'"}));

    let forged = one.replace(r#""format":"a == 1""#, r#""format":"a == 2""#);
    let newer = one.replacen(r#""version":1"#, r#""version":2"#, 1);
    // a request with the encoding spliced in as an object rather than a string
    let spliced = |encoding: &str| format!(r#"{{"compiled":{encoding}}}"#);
    for request in [
        json!({"compiled": one}).to_string(),
        spliced(&one),
        json!({"compiled": old}).to_string(),
        spliced(&dated),
        json!({"compiled": forged}).to_string(),
        json!({"compiled": newer}).to_string(),
        json!({"compiled": "{}"}).to_string(),
        json!({"compiled": 1}).to_string(),
        "[".into(),
        "[]".into(),
    ] {
        add("decode", &request);
    }
    for request in [
        json!({"format": "a == 1", "release": "99"}),
        json!({"format": "a =="}),
        json!({"format": "a == 1", "release": "9"}),
        json!({"format": "uppercase:(a) == 'A'", "release": "10.4.11"}),
        json!({"format": "a == 1", "release": 1}),
        json!({}),
    ] {
        add("compile_canonical", &request.to_string());
    }
    add("compile", &json!({"format": "\u{1F600} =="}).to_string());
    add("nothing", "{}");

    for (p, release) in [(&one, json!("10.4.11")), (&old, json!("27")), (&old, J::Null), (&new, json!("10.4.11")), (&one, json!("bogus"))] {
        add("with_release", &json!({"compiled": p, "release": release}).to_string());
    }
    add("with_release", &json!({"compiled": forged, "release": "10.9"}).to_string());

    let substituted = add("with_substitution_variables", &json!({"compiled": variables, "variables": {"v": {"date": NOW}}}).to_string());
    let substituted = encoding(&substituted).expect("a substitution");
    add("with_release", &json!({"compiled": substituted, "release": "10.9"}).to_string());
    for request in [
        json!({"compiled": variables, "variables": {"v": 1, "w": [9007199254740993_i64, {"real": "-0"}]}}),
        json!({"compiled": variables}),
        json!({"compiled": negated, "variables": {"v": 2}}),
        json!({"compiled": negated, "variables": {"v": true}}),
        json!({"compiled": big, "variables": {"v": {"dictionary": {"k": {"data": ""}}}}}),
        json!({"compiled": variables, "variables": []}),
    ] {
        add("with_substitution_variables", &request.to_string());
    }
    add("with_substitution_variables", &format!(r#"{{"compiled":{variables},"variables":{{"v":1,"v":2}}}}"#));

    // one object that matches, one that can't be read, one that doesn't match and one that raises
    let objects = json!([{"dictionary": {"a": 1}}, {"real": 1.5}, {"dictionary": {"a": 2}}, "text"]);
    for request in [
        json!({"compiled": one, "objects": objects, "now": NOW}),
        json!({"compiled": one, "objects": [], "now": NOW}),
        json!({"compiled": big, "objects": [{"dictionary": {"a": 9007199254740993_i64, "b": 1}}, {"dictionary": {"a": 9007199254740992_i64, "b": 1}}], "variables": {"v": 1}, "now": NOW}),
        json!({"compiled": old, "objects": [null], "now": NOW}),
        json!({"compiled": forged, "objects": [{"dictionary": {"a": 2}}], "now": NOW}),
        json!({"compiled": "{}", "objects": [1], "now": NOW}),
        json!({"compiled": one, "objects": 1, "now": NOW}),
        // the third item has the numbers that the first of the next request has
        json!({"compiled": random, "objects": [{"dictionary": {"n": 718}}, {"dictionary": {"n": 718}}, {"dictionary": {"n": 718}}], "now": NOW, "random": "18446744073709551615"}),
        json!({"compiled": random, "objects": [{"dictionary": {"n": 718}}], "now": NOW, "random": "1"}),
        json!({"compiled": random, "objects": [null], "now": NOW, "random": 1}),
    ] {
        add("evaluate_many", &request.to_string());
    }
    for request in [
        json!({"compiled": [one, two, "{}", 1, old, new, dated], "object": {"dictionary": {"a": 1, "d": {"date": "2026-12-19T00:00:00Z"}}}, "now": NOW}),
        json!({"compiled": [one, emoji], "object": {"dictionary": {"a": "\u{1F600}"}}, "now": NOW}),
        json!({"compiled": [], "object": 1, "now": NOW}),
        json!({"compiled": [one], "object": {"real": 1}, "now": NOW}),
        json!({"compiled": one, "object": 1, "now": NOW}),
        // the last one is the third item, with or without the first two
        json!({"compiled": [random, random, random], "object": {"dictionary": {"n": 718}}, "now": NOW, "random": "18446744073709551615"}),
        json!({"compiled": [null, null, random], "object": {"dictionary": {"n": 718}}, "now": NOW, "random": "18446744073709551615"}),
    ] {
        add("evaluate_all", &request.to_string());
    }
    for request in [
        json!({"compiled": old, "object": {"dictionary": {"a": 1}}, "now": NOW}).to_string(),
        format!(r#"{{"compiled":{emoji},"object":{{"dictionary":{{"a":"\ud83d\ude00"}}}},"now":"{NOW}"}}"#),
        json!({"compiled": one, "object": {"real": 1.5}, "now": NOW}).to_string(),
        json!({"compiled": one, "variables": 1, "now": NOW}).to_string(),
        json!({"compiled": one, "now": "yesterday"}).to_string(),
        json!({"object": 1, "now": NOW}).to_string(),
    ] {
        add("evaluate", &request);
    }
    // as deep as a value can be in a request, and one past it
    let truth = compile_one("TRUEPREDICATE");
    for depth in [126, 127] {
        let value = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        add("evaluate", &format!(r#"{{"compiled":{truth},"object":{value},"now":"{NOW}"}}"#));
        add("evaluate_many", &format!(r#"{{"compiled":{truth},"objects":[{value}],"now":"{NOW}"}}"#));
    }
    for (a, b) in [(&one, &real), (&one, &two), (&nan, &one), (&old, &old)] {
        add("is_equal", &json!({"a": a, "b": b}).to_string());
    }
    add("is_equal", &format!(r#"{{"a":{one},"b":{real}}}"#));
    add("is_equal", &json!({"a": one, "b": "{}"}).to_string());
    add("is_equal", &json!({"a": one}).to_string());

    // A line doesn't depend on those before it, since a runner may use several instances: so there are ids that nothing has, and remember, but no id that is found.
    let unknown = json!({"id": "0123456789abcdef".repeat(4)});
    let object = json!({"dictionary": {"a": 1}});
    for request in [
        json!({"compiled": unknown, "object": object, "now": NOW}),
        json!({"compiled": one, "object": object, "now": NOW, "remember": true}),
        json!({"compiled": one, "object": object, "now": NOW, "remember": false}),
        json!({"compiled": one, "object": object, "now": NOW, "remember": null}),
        json!({"compiled": one, "object": object, "now": NOW, "remember": 1}),
        json!({"compiled": {"id": 1}, "now": NOW}),
        json!({"compiled": {"id": "0123456789abcdef"}, "now": NOW}),
        json!({"compiled": {"id": "0123456789ABCDEF".repeat(4)}, "now": NOW}),
        json!({"compiled": {"id": unknown["id"], "version": 1}, "now": NOW}),
        json!({"compiled": {"extra": 1, "id": unknown["id"]}, "now": NOW}),
        json!({"compiled": {"version": 2, "id": unknown["id"]}, "now": NOW}),
        json!({"compiled": unknown.to_string(), "now": NOW}),
    ] {
        add("evaluate", &request.to_string());
    }
    for request in [
        json!({"compiled": unknown, "objects": [object, 1], "now": NOW}),
        json!({"compiled": one, "objects": [object, 1], "now": NOW, "remember": true}),
        json!({"compiled": {"id": null}, "objects": [object], "now": NOW}),
    ] {
        add("evaluate_many", &request.to_string());
    }
    for request in [
        json!({"compiled": [one, unknown, {"id": "x"}, two], "object": object, "now": NOW}),
        json!({"compiled": [two, "{}", one], "object": object, "now": NOW, "remember": true}),
    ] {
        add("evaluate_all", &request.to_string());
    }
    for op in ["decode", "with_release", "with_substitution_variables"] {
        add(op, &json!({"compiled": unknown}).to_string());
    }
    add("is_equal", &json!({"a": one, "b": unknown}).to_string());
    add("is_equal", &json!({"a": {"id": 1}, "b": one}).to_string());

    // a predicate for a release that only a newer library could have, and dates before and after those there are
    let release = one.split('"').skip_while(|s| *s != "release").nth(2).expect("a release");
    add("decode", &json!({"compiled": one.replacen(release, "99.1-45A123", 1)}).to_string());
    add("evaluate", &json!({"compiled": one, "now": "9999-12-31T23:59:59-00:01"}).to_string());
    add("evaluate", &json!({"compiled": one, "object": {"date": "0000-01-01T00:00:00Z"}, "now": NOW}).to_string());

    // the number of kept variables isn't the same everywhere, so these have none that is found
    for request in [
        json!({"compiled": one, "object": object, "kept": 0, "now": NOW}),
        json!({"compiled": one, "object": object, "kept": null, "now": NOW}),
        json!({"compiled": one, "kept": "1", "now": NOW}),
    ] {
        add("evaluate", &request.to_string());
    }
    add("evaluate_many", &json!({"compiled": one, "objects": [object], "kept": 0, "now": NOW}).to_string());
    add("evaluate_all", &json!({"compiled": [one], "object": object, "kept": 0, "now": NOW}).to_string());
    for request in [json!({"kept": 0}), json!({"kept": null})] {
        add("forget_variables", &request.to_string());
    }
    add("keep_variables", &json!({"variables": [1]}).to_string());
}

/*
equality_fixtures has pairs of constants which are the same node or aren't, and the hash of each. It is the one file here that has no calls: a binding compares its own nodes (spec/foundation/wire.md, "Equality and hashes of nodes"), so it reads the two values as they are written here, sets in any order and with an item twice included.
*/
fn equality_fixtures() -> String {
    let set = |items: J| json!({ "set": items });
    let real = |text: &str| json!({ "real": text });
    let date = |text: &str| json!({ "date": text });
    let record = |k: J, l: J| json!({"dictionary": {"k": k, "l": l}});
    let large = 1_i64 << 62;
    let equal = [
        ("order", set(json!([1, 2, 3])), set(json!([3, 1, 2]))),
        ("twice", set(json!([1, 2])), set(json!([2, 1, 2, 2]))),
        ("empty", set(json!([])), set(json!([]))),
        (
            "order-of-kinds",
            set(json!([null, true, 7, real("1.5"), "a", {"data": "AQ=="}])),
            set(json!([{"data": "AQ=="}, "a", real("1.5"), 7, true, null])),
        ),
        ("integer-and-boolean", set(json!([1, true])), set(json!([true, 1]))),
        ("integer-and-real", set(json!([1, real("1")])), set(json!([real("1"), 1, 1]))),
        ("three-of-one-value", set(json!([1, true, real("1")])), set(json!([real("1"), 1, true, 1]))),
        ("zeros", set(json!([0, real("0"), real("-0"), false])), set(json!([false, real("-0"), real("0"), 0]))),
        ("nan", set(json!([real("NaN"), 1])), set(json!([1, real("NaN"), real("NaN")]))),
        (
            "large",
            set(json!([9_007_199_254_740_993_i64, 9_007_199_254_740_992_i64, real("9007199254740992")])),
            set(json!([real("9007199254740992"), 9_007_199_254_740_992_i64, 9_007_199_254_740_993_i64])),
        ),
        (
            "date",
            set(json!([date("2026-01-01T00:00:00Z"), date("2026-01-01T00:00:00.5Z")])),
            set(json!([date("2026-01-01T00:00:00.5Z"), date("2026-01-01T00:00:00Z")])),
        ),
        ("set-in-a-set", set(json!([set(json!([1, 2])), 3])), set(json!([3, set(json!([2, 1])), set(json!([1, 2, 2]))]))),
        (
            "deep",
            set(json!([set(json!([set(json!([1, true])), "a"]))])),
            set(json!([set(json!(["a", set(json!([true, 1, true]))]))])),
        ),
        ("set-in-an-array", json!([set(json!([1, 2])), 3]), json!([set(json!([2, 1])), 3])),
        ("set-in-a-dictionary", record(set(json!(["a", "b"])), json!(1)), record(set(json!(["b", "a"])), json!(1))),
        (
            "records",
            set(json!([record(json!(1), json!(2)), record(json!(2), json!(1))])),
            set(json!([record(json!(2), json!(1)), record(json!(1), json!(2))])),
        ),
        ("arrays", set(json!([[1, 2], [2, 1]])), set(json!([[2, 1], [1, 2], [2, 1]]))),
        ("many", set((0..100).collect()), set((0..100).rev().chain(0..100).collect())),
        (
            "date-with-an-offset",
            set(json!([date("2026-01-01T02:00:00.500+02:00"), date("2025-12-31T19:00:00.000-05:00")])),
            set(json!([date("2026-01-01T00:00:00Z"), date("2026-01-01T00:00:00.5Z")])),
        ),
        (
            "order-of-keys",
            set(json!([{"dictionary": {"\u{1f600}": 1, "\u{ffee}": 2, "a": 3}}])),
            set(json!([{"dictionary": {"a": 3, "\u{ffee}": 2, "\u{1f600}": 1}}])),
        ),
        (
            "beginning-of-the-other",
            set(json!([set(json!([1, 2])), set(json!([1, 2, 3]))])),
            set(json!([set(json!([3, 2, 1, 1])), set(json!([2, 1, 2]))])),
        ),
        (
            "large-beginning-of-the-other",
            set(json!([set(json!([large, large + 1])), set(json!([large, large + 1, large + 2]))])),
            set(json!([set(json!([large + 2, large, large + 1])), set(json!([large + 1, large]))])),
        ),
    ];
    let different = [
        ("other-item", set(json!([1, 2, 3])), set(json!([1, 2, 4]))),
        ("fewer", set(json!([1, 2, 3])), set(json!([1, 2]))),
        ("empty-and-nil", set(json!([])), set(json!([null]))),
        ("array", set(json!([1, 2])), json!([1, 2])),
        ("item", set(json!([1])), json!(1)),
        ("boolean", set(json!([1])), set(json!([true]))),
        ("real", set(json!([1])), set(json!([real("1")]))),
        ("one-of-two", set(json!([1, true])), set(json!([1]))),
        ("other-pair", set(json!([1, true])), set(json!([1, real("1")]))),
        ("zero", set(json!([real("0")])), set(json!([real("-0")]))),
        ("large", set(json!([9_007_199_254_740_992_i64])), set(json!([9_007_199_254_740_993_i64]))),
        ("nanosecond", set(json!([date("2026-01-01T00:00:00Z")])), set(json!([date("2026-01-01T00:00:00.000000001Z")]))),
        ("accent", set(json!(["\u{e9}"])), set(json!(["e\u{301}"]))),
        ("in-a-set", set(json!([set(json!([1, 2])), set(json!([3]))])), set(json!([set(json!([1, 3])), set(json!([2]))]))),
        ("in-an-array", set(json!([[1, 2]])), set(json!([[2, 1]]))),
        ("in-a-dictionary", set(json!([record(json!(1), json!(2))])), set(json!([record(json!(2), json!(1))]))),
        ("deep", set(json!([set(json!([1, true]))])), set(json!([set(json!([1])), set(json!([true]))]))),
        (
            "beginning-of-the-other",
            set(json!([set(json!([large, large + 1])), set(json!([large, large + 1, large + 2]))])),
            set(json!([set(json!([large, large + 1]))])),
        ),
    ];
    let line = |(id, a, b): (&str, J, J), equal: bool| {
        let node = |v: &J| NSExpression::ConstantValue(Value::from_wire(v).unwrap_or_else(|e| panic!("{id}: {e:?}")));
        let [x, y] = [node(&a), node(&b)];
        assert_eq!((x == y, x.strict_hash() == y.strict_hash()), (equal, equal), "{id}");
        json!({"id": id, "a": a, "b": b, "equal": equal, "hash_a": format!("{:016x}", x.strict_hash()), "hash_b": format!("{:016x}", y.strict_hash())}).to_string()
    };
    let lines: Vec<_> = equal.map(|pair| line(pair, true)).into_iter().chain(different.map(|pair| line(pair, false))).collect();
    format!("[\n{}\n]\n", lines.join(",\n"))
}

/*
view_fixtures takes predicates apart and puts them together again: every format of eval.yml, and those whose view an old release has otherwise, then the deepest, then views that are refused.

A view is compiled for the release it was read for, so each comes back as the predicate it was. Each has its hash (view_call), and at the end there is one of every kind of node and of every type of constant.
*/
fn view_fixtures() -> String {
    let mut f = Fixtures::default();
    let mut both = |id: &str, request: J| {
        let made = call_json("compile", &request.to_string());
        // an old release doesn't have all of the syntax
        let Some(p) = encoding(&made) else { return };
        let view = f.view_call(format!("view:view:{id}"), "view", &json!({ "compiled": p }).to_string());
        // the warnings about its text can be after it
        let alone = view.split_once(r#","text_warnings":"#).map(|(before, _)| before).or(view.strip_suffix('}'));
        let view = alone.and_then(|v| v.strip_prefix(r#"{"view":"#)).unwrap_or_else(|| panic!("{request}: {view}"));
        let release = if request["release"].is_null() {
            String::new()
        } else {
            format!(r#","release":{}"#, request["release"])
        };
        f.view_call(format!("view:compile_view:{id}"), "compile_view", &format!(r#"{{"view":{view}{release}}}"#));
        // tools/compare-apple asks for the texts of eval.yml, on the newest release
        if !request["release"].is_null() {
            f.view_call(format!("view:predicate_format:{id}"), "predicate_format", &json!({ "compiled": p }).to_string());
        }
    };
    let spec = yaml("spec/foundation/nspredicate/eval.yml");
    let mut seen = std::collections::HashSet::new();
    for (i, c) in spec["cases"].as_sequence().unwrap().iter().enumerate() {
        let mut request = json!({"format": c["format"].as_str().expect("a format")});
        if let Some(a) = c.get("arguments") {
            request["arguments"] = spec_wire(a);
        }
        if seen.insert(request.to_string()) {
            both(&i.to_string(), request);
        }
    }
    let formats = [
        "a BETWEEN {1, 2}",
        "a == 1 AND b == 2 AND c == 3",
        "a IN[c] {'x'}",
        "a CONTAINS[n] 'x'",
        "a[0].b == a.b[FIRST]",
        "a.b.@count == -1",
        "NONE a.b == 1",
        "CAST('1', 'NSNumber') == 1",
        "a == -(1 + 2)",
        "FUNCTION($v, 'uppercaseString') == 'A'",
        "SUBQUERY(a, $x, $x.b == SELF).@count == 1",
        "a == nil",
        "a == YES",
        "a == {}",
    ];
    for release in ["10.4.11", "10.5.8", "10.6.8", "10.9.5", "10.13.6", "14.8.3"] {
        for (i, format) in formats.iter().enumerate() {
            both(&format!("{release}-{i}"), json!({"format": format, "release": release}));
        }
    }
    for (i, p) in deepest::deepest().iter().chain(deepest::deepest_trees().iter()).enumerate() {
        both(&format!("deepest-{i}"), json!({ "format": p }));
    }

    let mut n = 0;
    let add_call = |f: &mut Fixtures, op: &str, request: &str, n: &mut i32| {
        *n += 1;
        f.view_call(format!("view:{op}:case-{n}"), op, request)
    };
    let mut add = |op: &str, request: &str| {
        add_call(&mut f, op, request, &mut n);
    };
    let (this, truth) = (r#"{"evaluated_object":{}}"#, r#"{"constant":{"value":true}}"#);
    let comparison = |of: &str| format!(r#"{{"comparison":{{"left_expression":0,"right_expression":1,{of}}}}}"#);
    let equal = comparison(r#""comparison_predicate_modifier":0,"predicate_operator_type":4,"options":0"#);
    let not = |of: usize| format!(r#"{{"compound":{{"compound_predicate_type":0,"subpredicates":[{of}]}}}}"#);
    let nots = |levels: usize| std::iter::once(truth.to_string()).chain((0..levels).map(not)).collect::<Vec<_>>();
    let view = |nodes: &[&str]| format!(r#"{{"view":{{"nodes":[{}],"root":{}}}}}"#, nodes.join(","), nodes.len() as i64 - 1);
    for request in [
        view(&[truth]),
        view(&[this, this, &equal]),
        view(&[this, r#"{"constant_value":{"constant_value":{"real":"-0"}}}"#, &equal]),
        // itself, a later one, a second parent, no parent, the wrong kind
        view(&[truth, &not(1)]),
        view(&[&not(1), truth]),
        view(&[truth, r#"{"compound":{"compound_predicate_type":1,"subpredicates":[0,0]}}"#]),
        view(&[truth, truth]),
        view(&[this, &not(0)]),
        view(&[this, truth, &equal]),
        view(&[this]),
        view(&[]),
        // a kind, a field and a number that don't exist
        view(&[r#"{"block":{}}"#]),
        view(&[r#"{"constant":{}}"#]),
        view(&[r#"{"constant":{"value":true,"extra":1}}"#]),
        view(&[this, this, &comparison(r#""comparison_predicate_modifier":0,"predicate_operator_type":12,"options":0"#)]),
        view(&[this, this, &comparison(r#""comparison_predicate_modifier":3,"predicate_operator_type":4,"options":0"#)]),
        view(&[this, this, &comparison(r#""comparison_predicate_modifier":0,"predicate_operator_type":4,"options":4096"#)]),
        // what no format of this library's makes, half a surrogate pair, and too many levels
        view(&[r#"{"any_key":{}}"#, this, &equal]),
        view(&[this, r#"{"constant_value":{"constant_value":"\ud800"}}"#, &equal]),
        view(&nots(257).iter().map(String::as_str).collect::<Vec<_>>()),
        r#"{"view":[]}"#.to_string(),
        "{}".to_string(),
        format!(r#"{{"view":{{"nodes":[{truth}],"root":0}},"release":"99"}}"#),
        format!(r#"{{"view":{{"nodes":[{truth}],"root":0}},"release":1}}"#),
    ] {
        add("compile_view", &request);
    }
    for c in yaml("spec/foundation/nspredicate/built.yml")["cases"].as_sequence().expect("cases") {
        add("compile_view", &with_view(&nested::flat(&spec_wire(&c["view"])), c, &["release"], ""));
    }
    for c in yaml("spec/foundation/nspredicate/expressions.yml")["cases"].as_sequence().expect("cases") {
        let mut request = json!({"format": spec_wire(&c["format"])});
        for name in ["arguments", "release"] {
            if let Some(field) = c.get(name) {
                request[name] = spec_wire(field);
            }
        }
        let made = call_json("expression", &request.to_string());
        add("expression", &request.to_string());
        let made: J = serde_json::from_str(&made).expect("an answer is JSON");
        if made["view"].is_null() {
            continue;
        }
        let random = if made["view"].to_string().contains(r#""random"#) { r#","random":"1""# } else { "" };
        let now = format!(r#","now":"{NOW}"{random}"#);
        add("expression_value", &with_view(&made["view"], c, &["object", "variables", "release"], &now));
    }
    for request in [
        "{}".to_string(),
        r#"{"view":1}"#.to_string(),
        view(&[truth]),
        view(&[this, this]),
        view(&[r#"{"function":{"function":"no:","operand":null,"arguments":[]}}"#]),
        format!(r#"{{"view":{{"nodes":[{this}],"root":0}},"variables":[]}}"#),
        r#"{"view":{"nodes":[{"function":{"function":"random","operand":null,"arguments":[]}}],"root":0},"random":"1"}"#.to_string(),
        format!(r#"{{"view":{{"nodes":[{this}],"root":0}},"random":"one"}}"#),
        format!(r#"{{"view":{{"nodes":[{this}],"root":0}},"release":"99","object":{{"real":"nan"}}}}"#),
    ] {
        add("expression_value", &request);
    }
    add("expression", r#"{"format":1}"#);
    for compiled in [json!("{}"), json!(1), json!({"id": "0123456789abcdef".repeat(4)})] {
        add("view", &json!({ "compiled": compiled }).to_string());
    }

    for value in [
        "null",
        "true",
        "false",
        "0",
        "-1",
        "9223372036854775807",
        "-9223372036854775808",
        "9007199254740993",
        "1234567890123456",
        r#"{"real":"1"}"#,
        r#"{"real":"-0"}"#,
        r#"{"real":"0"}"#,
        r#"{"real":"-1.5"}"#,
        r#"{"real":"1e-7"}"#,
        r#"{"real":"1e+21"}"#,
        r#"{"real":"5e-324"}"#,
        r#"{"real":"NaN"}"#,
        r#"{"real":"+Inf"}"#,
        r#"{"real":"-Inf"}"#,
        r#""""#,
        "\"H\u{f6}he \u{1f600}\"",
        r#""\u0000\u001f\t\n\"\\/""#,
        r#"{"date":"2001-01-01T00:00:00Z"}"#,
        r#"{"date":"0000-01-01T00:00:00.5Z"}"#,
        r#"{"date":"9999-12-31T23:59:59.123456789Z"}"#,
        r#"{"data":""}"#,
        r#"{"data":"AAEC/w=="}"#,
        "[]",
        r#"[1,{"real":"1"},true,"1",null,[[]],{"data":"MQ=="}]"#,
        r#"{"dictionary":{}}"#,
        // these keys are in the order of their UTF-8, which isn't the one of UTF-16, nor what an object in JS has them in
        "{\"dictionary\":{\"\":0,\"10\":1,\"9\":2,\"__proto__\":3,\"b\":{\"dictionary\":{\"a\":[9007199254740993]}},\"int\":5,\"\u{e000}\":6,\"\u{ffff}\":7,\"\u{1f600}\":8}}",
    ] {
        add("expression_value", &view(&[&format!(r#"{{"constant_value":{{"constant_value":{value}}}}}"#)]));
    }
    let (one, key) = (r#"{"constant_value":{"constant_value":1}}"#, r#"{"key_path":{"key_path":"a.b c.@count"}}"#);
    let sides = |kind: &str| format!(r#"{{"{kind}":{{"left_expression":0,"right_expression":1}}}}"#);
    for nodes in [
        vec![key],
        vec![r#"{"variable":{"variable":"v"}}"#],
        vec![r#"{"any_key":{}}"#],
        vec![r#"{"function":{"function":"nothing","operand":null,"arguments":[]}}"#],
        vec![key, this, one, r#"{"function":{"function":"of:and:","operand":0,"arguments":[1,2]}}"#],
        vec![r#"{"aggregate":{"collection":[]}}"#],
        vec![one, key, r#"{"aggregate":{"collection":[0,1]}}"#],
        vec![key, one, &sides("union_set")],
        vec![key, one, &sides("intersect_set")],
        vec![key, one, &sides("minus_set")],
        vec![key, truth, r#"{"subquery":{"collection":0,"variable":"x","predicate":1}}"#],
        vec![truth, one, key, r#"{"conditional":{"predicate":0,"true_expression":1,"false_expression":2}}"#],
        vec![r#"{"unnamed":{"class_name":"NSKeyPathSpecifierExpression","expression_type":10,"text":"a.b"}}"#],
        vec![r#"{"unnamed":{"class_name":"NSSymbolicExpression","expression_type":11,"text":"FIRST"}}"#],
    ] {
        add("expression_value", &view(&nodes));
    }
    // what predicateFormat has for them
    for c in yaml("spec/foundation/nspredicate/built.yml")["cases"].as_sequence().expect("cases") {
        add("predicate_format", &with_view(&nested::flat(&spec_wire(&c["view"])), c, &["release"], ""));
    }
    let texts = [
        json!({"key_path": {"key_path": "a.in.Self.b c"}}),
        json!({"variable": {"variable": "not"}}),
        json!({"constant_value": {"constant_value": ["\"\\\n\u{1F600}", {"real": "0.1"}, {"real": "NaN"}, null, true, {"date": "2001-01-01T00:00:00Z"}, {"data": "AAECAwQFBgcICQ=="}, {"dictionary": {"a": 1, "b": 2}}]}}),
        json!({"conditional": {"predicate": {"constant": {"value": true}}, "true_expression": {"any_key": {}}, "false_expression": {"constant_value": {"constant_value": null}}}}),
        json!({"function": {"function": "onesComplement:", "operand": null, "arguments": [{"function": {"function": "add:to:", "operand": null, "arguments": [{"evaluated_object": {}}, {"any_key": {}}]}}]}}),
        json!({"function": {"function": "max:", "operand": null, "arguments": [{"constant_value": {"constant_value": "x".repeat(73)}}]}}),
    ];
    for text in &texts {
        let (text, _) = text_and_hash(&nested::flat(text).to_string()).expect("a view");
        for release in ["10.4.11", "10.5.8", "10.6.8", "27.3"] {
            add("predicate_format", &format!(r#"{{"view":{text},"release":"{release}"}}"#));
        }
    }
    for request in ["{}", r#"{"view":1}"#, r#"{"compiled":"{}"}"#, r#"{"view":{"nodes":[{"any_key":{}}],"root":0},"release":"9.9"}"#] {
        add("predicate_format", request);
    }
    // the words that are symbols and constants, the least integer, and what the view doesn't show of a text that is different
    for (format, arguments, release) in [
        ("first == 1 AND a.last.b == a.size[0]", json!([]), "27.3"),
        ("a.true == a[NO] AND a.nil == a[nil]", json!([]), "27.3"),
        ("a[#self] == a[SELF] AND #first == a.#true", json!([]), "27.3"),
        ("a.FIRST == b.YES", json!([]), "27.3"),
        ("a == -9223372036854775808", json!([]), "27.3"),
        ("a == -9223372036854775808", json!([]), "10.12.6"),
        ("a == 100000000000000000000 OR a == %@", json!([{"value": null}]), "27.3"),
        ("a == CAST('2001-01-02', 'NSDate')", json!([]), "27.3"),
    ] {
        let made = call_json("compile", &json!({"format": format, "arguments": arguments, "release": release}).to_string());
        let compiled = encoding(&made).unwrap_or_else(|| panic!("{format}: {made}"));
        let request = json!({ "compiled": compiled }).to_string();
        add("view", &request);
        add("predicate_format", &request);
        let view: J = serde_json::from_str(&call_json("view", &request)).expect("an answer is JSON");
        let (view, _) = text_and_hash(&view["view"].to_string()).expect("a view");
        add("compile_view", &format!(r#"{{"view":{view},"release":"{release}"}}"#));
    }
    add("expression", r#"{"format":"a + %@","arguments":[{"value":null}],"release":"27.3"}"#);
    // what every binding has to print as it is: quotes and backslashes, a character past the BMP, a reserved word as a key, a function on 10.5, which is over several lines, and a text with a warning
    for (format, arguments, release) in [
        ("a == \"q\\\"uo'te\\\\\" AND b == '\u{1F600}'", json!([]), "27.3"),
        ("%K == 1 AND %K.%K == 2", json!([{"keypath": "in"}, {"keypath": "a"}, {"keypath": "not"}]), "27.3"),
        ("sum:({1, 2}) == 3", json!([]), "10.5.8"),
        ("a == %@ AND b == 1", json!([{"value": null}]), "27.3"),
    ] {
        let request = json!({"format": format, "arguments": arguments, "release": release});
        let response = add_call(&mut f, "compile", &request.to_string(), &mut n);
        let compiled = encoding(&response).unwrap_or_else(|| panic!("{format}: {response}"));
        add_call(&mut f, "view", &json!({ "compiled": compiled }).to_string(), &mut n);
    }
    f.with_formats()
}

// with_view is a request that begins with a view, as the library writes it, and has the members of a case that are named, and what is after them.
fn with_view(view: &J, case: &Y, members: &[&str], after: &str) -> String {
    let view = view.to_string();
    let mut request = format!(r#"{{"view":{}"#, text_and_hash(&view).map_or(view, |(text, _)| text));
    for name in members {
        if let Some(field) = case.get(name) {
            request += &format!(r#","{name}":{}"#, spec_wire(field));
        }
    }
    request + after + "}"
}

/*
The fixtures include the deepest predicates the parser accepts, and an unoptimized build needs several times the stack an optimized one does to parse and evaluate them. A Windows main thread only has 1 MB, so the work runs on a thread with room to spare whatever the build profile or platform.
*/
fn main() -> ExitCode {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(run)
        .expect("spawn the fixture thread")
        .join()
        .unwrap_or(ExitCode::FAILURE)
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (command, check) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [command @ ("fixtures" | "codes" | "types" | "notices")] => (command, false),
        [command @ ("fixtures" | "codes" | "types" | "notices"), "--check"] => (command, true),
        ["questions"] => {
            print!("{}", questions::fixtures());
            return ExitCode::SUCCESS;
        }
        ["questions", "--timing"] => {
            print!("{}", questions::timing());
            return ExitCode::SUCCESS;
        }
        ["questions", made @ ("--random" | "--patterns" | "--built" | "--expressions" | "--texts" | "--sets"), n, "--seed", seed] if n.parse::<usize>().is_ok() && seed.parse::<u64>().is_ok() => {
            let make = match made {
                "--random" => questions::random,
                "--sets" => questions::sets,
                "--patterns" => questions::patterns,
                "--expressions" => questions::expressions,
                "--texts" => texts::texts,
                _ => built::built,
            };
            print!("{}", make(n.parse().unwrap(), seed.parse().unwrap()));
            return ExitCode::SUCCESS;
        }
        ["foundation", "--recorded", kind @ ("regex" | "strings")] => {
            print!("{}", if kind == "regex" { foundation::recorded_regex() } else { foundation::recorded_strings() });
            return ExitCode::SUCCESS;
        }
        ["foundation", kind @ ("--regex" | "--strings"), n, "--seed", seed] if n.parse::<usize>().is_ok() && seed.parse::<u64>().is_ok() => {
            let make = if kind == "--regex" { foundation::regex } else { foundation::strings };
            print!("{}", make(n.parse().unwrap(), seed.parse().unwrap()));
            return ExitCode::SUCCESS;
        }
        ["answers", release, ..] if args.len() > 2 => {
            for path in &args[2..] {
                answers(release, &std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}")));
            }
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("usage: spec-tool fixtures|codes|types|notices [--check], spec-tool questions [(--random | --patterns | --built | --expressions | --texts | --sets) N --seed S | --timing], spec-tool foundation ((--regex | --strings) N --seed S | --recorded (regex | strings)), or spec-tool answers RELEASE QUESTIONS.ndjson...");
            return ExitCode::from(2);
        }
    };
    if command == "codes" {
        return codes::run(check);
    }
    if command == "types" {
        return types::run(check);
    }
    if command == "notices" {
        return notices::run(check);
    }
    let files = [
        ("parse", parse_fixtures()),
        ("eval", eval_fixtures()),
        ("recordings", recording_fixtures()),
        ("examples", example_fixtures()),
        ("releases", release_fixtures()),
        ("compiled", compiled_fixtures()),
        ("view", view_fixtures()),
    ]
    .map(|(name, text)| (format!("spec/foundation/nspredicate/fixtures/{name}.ndjson"), text));
    let files: Vec<_> = files
        .into_iter()
        .chain([("spec/foundation/nspredicate/fixtures/node-equality.json".to_string(), equality_fixtures())])
        .collect();
    write_or_check("fixtures", &files, check)
}

// answers prints the library's answer as a release to each line of questions, as {"id","request","response"} with the response as an object.
fn answers(release: &str, questions: &str) {
    for line in questions.lines() {
        let question: J = serde_json::from_str(line).expect("a line of questions");
        let mut request: J = serde_json::from_str(question["request"].as_str().expect("a request")).expect("a request in JSON");
        request["release"] = json!(release);
        let response: J = serde_json::from_str(&evaluate_predicate_json(&request.to_string())).expect("a response in JSON");
        println!("{}", json!({"id": question["id"], "request": question["request"], "response": response}));
    }
}

// write_or_check writes the files a command generates, or with check says which of them are out of date.
fn write_or_check(command: &str, files: &[(String, String)], check: bool) -> ExitCode {
    let mut stale = false;
    for (rel, text) in files {
        let path = root().join(rel);
        if check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
                eprintln!("{rel} is out of date: run `cargo run -p spec-tool -- {command}`");
                stale = true;
            }
        } else {
            std::fs::create_dir_all(path.parent().expect("a file in a directory")).unwrap();
            std::fs::write(&path, text).unwrap();
            println!("{rel}: {} lines, {} bytes", text.lines().count(), text.len());
        }
    }
    if stale {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
